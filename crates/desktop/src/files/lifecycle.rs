//! Protect the active revision until the incoming project or outgoing save is complete.
use super::{Dialog, Loaded, Task, Workspace};
use crate::ui;
use diva_domain::Time;
use diva_storage::{ProjectFiles, StorageError};
use rune::{CloseResponse, FileDialogOptions, QuitResponse, Tx};
use std::path::PathBuf;

pub(super) enum Change {
    New(PathBuf, String),
    Open(PathBuf),
    Demo(&'static str),
    Close,
    Quit,
}

pub(super) enum Folder {
    New,
    Save(Option<Change>),
}

pub(super) fn close_request(s: &mut Workspace, tx: &mut Tx) -> CloseResponse {
    if s.guard(Change::Close, tx) || !s.end_document() {
        CloseResponse::Defer
    } else {
        CloseResponse::Close
    }
}

pub(super) fn quit_request(s: &mut Workspace, tx: &mut Tx) -> QuitResponse {
    if s.guard(Change::Quit, tx) {
        QuitResponse::Defer
    } else if s.end_document() {
        QuitResponse::Quit
    } else {
        tx.cancel_quit();
        QuitResponse::Defer
    }
}

impl Workspace {
    fn guard(&mut self, next: Change, tx: &mut Tx) -> bool {
        self.poll_vst_editors(true);
        if self.files.active_modal() || self.output.active_modal() || self.note_preview_open() {
            if matches!(next, Change::Quit) {
                tx.cancel_quit();
            }
            self.notice = Some("Close the current dialog first".into());
            return true;
        }
        if !self.session.is_dirty() {
            return false;
        }
        self.menu = None;
        self.browser = None;
        self.prompt = None;
        tx.blur();
        tx.instant();
        self.files.dialog = Some(Dialog::Unsaved(next));
        true
    }

    pub(super) fn change(&mut self, next: Change, tx: &mut Tx) {
        self.poll_vst_editors(true);
        if self.session.is_dirty() {
            self.guard(next, tx);
        } else {
            self.replace_document(next, tx);
        }
    }

    pub(super) fn replace_document(&mut self, next: Change, tx: &mut Tx) {
        match next {
            Change::Close => {
                if self.end_document() {
                    tx.close_window()
                }
            }
            Change::Quit => {
                if self.end_document() {
                    tx.quit()
                } else {
                    tx.cancel_quit()
                }
            }
            Change::Demo(name) => self.load_demo(name),
            Change::New(..) | Change::Open(..) => {
                let base = self.session.snapshot();
                let scan = self.files.project.vst_scan().clone();
                let directory = self.files.recovery.directory.clone();
                self.work(
                    Task::Load,
                    move |_| {
                        let (mut files, project) = match next {
                            Change::New(parent, name) => ProjectFiles::create(&parent, &name),
                            Change::Open(path) => {
                                if let Some(directory) = directory
                                    && let Ok(Some(recovered)) =
                                        diva_storage::Recovery::resume_at(&directory, &path)
                                {
                                    return Ok(Loaded::recovered(recovered, scan));
                                }
                                ProjectFiles::open(&path)
                            }
                            _ => unreachable!(),
                        }?;
                        files.set_vst_scan(scan);
                        Ok::<_, StorageError>(Loaded::new(files, project, Time::ZERO))
                    },
                    move |s, result, _| match result {
                        Ok(loaded) if s.matches_base(&base) => s.install_project(loaded),
                        Ok(_) => (),
                        Err(error) => s.notice = Some(error.to_string()),
                    },
                );
            }
        }
    }

    pub(super) fn open_project(&self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Open a Diva project".into(),
            message: Some("Choose the project folder or project.diva.json.".into()),
            allow_directories: true,
            ..Default::default()
        }
        .filter("Diva project", &["json"]);
        tx.open_file(
            options,
            |s: &mut Workspace, choice, tx: &mut Tx| match choice {
                Ok(Some(path)) => s.change(Change::Open(path), tx),
                Ok(None) => (),
                Err(e) => s.notice = Some(e.to_string()),
            },
        );
    }

    pub(super) fn choose_parent(&self, purpose: Folder, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Choose the parent folder".into(),
            message: Some("Diva will create a new project folder inside this folder.".into()),
            confirm_label: Some("Choose".into()),
            directory: self
                .files
                .project
                .root()
                .and_then(|p| p.parent().map(|p| p.to_owned())),
            ..Default::default()
        };
        tx.open_folder(
            options,
            move |s: &mut Workspace, choice, tx: &mut Tx| match choice {
                Ok(Some(parent)) => {
                    let name = match purpose {
                        Folder::New => "Untitled",
                        Folder::Save(_) => &s.session.project().name,
                    };
                    s.input = ui::field(name);
                    s.input.set_selection(0, s.input.text.len());
                    s.files.dialog = Some(Dialog::Folder(parent, purpose));
                    tx.instant();
                    tx.focus("file-name", false);
                }
                other => {
                    if let Err(e) = other {
                        s.notice = Some(e.to_string());
                    }
                    if matches!(purpose, Folder::Save(Some(Change::Quit))) {
                        tx.cancel_quit();
                    }
                }
            },
        );
    }

    pub(super) fn save_project(&mut self, next: Option<Change>, tx: &mut Tx) {
        if self.files.project.needs_save_as() || self.files.recovery.needs_save_as() {
            self.choose_parent(Folder::Save(next), tx);
        } else {
            self.save_snapshot(None, next);
        }
    }

    pub(super) fn save_snapshot(
        &mut self,
        target: Option<(PathBuf, String)>,
        next: Option<Change>,
    ) {
        self.poll_vst_editors(true);
        self.files.autosave.cancel();
        let mut files = self.files.project.clone();
        let snapshot = self.session.snapshot();
        let revision = self.session.revision();
        let destination = target.as_ref().and(self.files.recovery.directory.clone());
        self.work(
            Task::Save,
            move |progress| {
                let cancelled = || progress.cancelled();
                if let Some((parent, name)) = target {
                    files.save_as_cancellable(&snapshot, &parent, &name, cancelled)?;
                } else {
                    files.save_cancellable(&snapshot, cancelled)?;
                }
                let dependencies = files.check(&snapshot);
                let tracker =
                    destination.map(|dir| diva_storage::Recovery::start(&dir, &files, snapshot.id));
                Ok::<_, StorageError>((files, snapshot, dependencies, tracker))
            },
            move |s, result, tx| {
                let quitting = matches!(next, Some(Change::Quit));
                match result {
                    Ok((files, snapshot, dependencies, tracker)) => {
                        let mut warning = None;
                        if let Some(active) = tracker {
                            if let Err(error) = s.files.recovery.retire() {
                                // The copy is complete, but keep the current document and
                                // its lease together until the prior marker can be retired.
                                if let Ok(token) = active {
                                    let _ = token.finish();
                                }
                                s.notice = Some(format!(
                                    "Saved a copy. The current recovery session is still open. {error}"
                                ));
                                if quitting {
                                    tx.cancel_quit();
                                }
                                return;
                            }
                            match active {
                                Ok(token) => s.files.recovery.active = Some(token),
                                Err(error) => {
                                    warning = Some(format!("Saved. Recovery unavailable. {error}"))
                                }
                            }
                        }
                        if s.files.project.root() == files.root() {
                            s.files.autosave.manual_save();
                        } else {
                            s.files.autosave.reset();
                        }
                        s.files.project = files;
                        s.verified(snapshot, dependencies, false);
                        s.session.mark_saved(revision);
                        if s.session.is_dirty() {
                            if quitting {
                                tx.cancel_quit();
                            }
                            s.notice = Some(
                                "Saved the earlier revision. Newer edits are still unsaved.".into(),
                            );
                        } else if let Some(next) = next {
                            s.replace_document(next, tx);
                        } else {
                            s.notice = warning
                                .or_else(|| Some(format!("Saved {}", s.session.project().name)));
                        }
                    }
                    Err(error) => {
                        if quitting {
                            tx.cancel_quit();
                        }
                        s.notice = Some(match error {
                            StorageError::Cancelled => "Save cancelled".into(),
                            _ => format!("Save failed. {error}"),
                        });
                    }
                }
            },
        );
    }
}
