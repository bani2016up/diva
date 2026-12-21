//! Prepare a collected patch before the one global editing command becomes visible.
use super::{Dialog, Files, Task, Workspace};
use diva_domain::{Command, Id, Project, Session};
use diva_storage::{DependencyReport, ProjectFiles, StorageError};
use rune::{FileDialogOptions, Tx};
use std::path::PathBuf;
use std::sync::Arc;

fn bindings(p: &Project) -> impl Iterator<Item = (Id, Id)> + '_ {
    p.nodes
        .iter()
        .filter_map(|n| Some((n.id, n.patch.as_ref()?.id)))
}

fn same_bindings(before: &Project, after: &Project) -> bool {
    before.requirements == after.requirements && bindings(before).eq(bindings(after))
}

impl Files {
    pub(crate) fn ready(&self) -> bool {
        self.pending_check.is_none()
            && !self
                .worker
                .as_ref()
                .is_some_and(|w| matches!(w.task, Task::Check))
            && self.dependencies.is_ready()
    }

    fn current(&self, project: &Project) -> bool {
        self.verified.as_ref().map_or_else(
            || project.requirements.is_empty() && bindings(project).next().is_none(),
            |known| same_bindings(known, project),
        )
    }
}

impl Workspace {
    pub(crate) fn file_changed(&mut self) {
        if self.files.current(self.session.project()) {
            self.refresh_audio();
        } else {
            self.check_dependencies(false);
        }
    }

    pub(super) fn check_dependencies(&mut self, explicit: bool) {
        self.files.pending_check = Some(explicit || self.files.pending_check == Some(true));
        self.refresh_audio();
        self.run_check();
    }

    pub(super) fn run_check(&mut self) {
        if self.files.worker.is_some() {
            return;
        }
        let Some(explicit) = self.files.pending_check.take() else {
            return;
        };
        let project = self.session.snapshot();
        let base = Arc::clone(&project);
        let files = self.files.project.clone();
        self.work(
            Task::Check,
            move |_| files.check(&project),
            move |s, report, _| {
                s.verified(base, report, explicit);
            },
        );
    }

    pub(super) fn verified(
        &mut self,
        snapshot: Arc<Project>,
        report: DependencyReport,
        explicit: bool,
    ) {
        if !same_bindings(&snapshot, self.session.project()) {
            self.check_dependencies(explicit);
            return;
        }
        self.files.verified = Some(snapshot);
        self.files.dependencies = report;
        self.files.pending_check = None;
        if !self.files.dependencies.is_ready() {
            self.files.dialog = Some(Dialog::Dependencies(None));
        } else if explicit {
            self.files.dialog = None;
            self.notice = Some("All project resources are available".into());
        }
        self.refresh_audio();
    }

    pub(crate) fn assign_sound(&mut self, id: Id, sound_id: &str) {
        let Some(sound) = self
            .files
            .library
            .as_ref()
            .and_then(|lib| lib.sound(sound_id))
        else {
            self.notice = Some("That sound is unavailable in the local library".into());
            return;
        };
        self.prepare_patch(
            id,
            sound.sfz.clone(),
            sound.name.clone(),
            Some(sound.version.clone()),
        );
    }

    pub(crate) fn import_sfz(&mut self, id: Id, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Import SFZ".into(),
            message: Some(
                "Diva will collect the definition, includes and samples for this project.".into(),
            ),
            confirm_label: Some("Import".into()),
            ..Default::default()
        }
        .filter("SFZ instrument", &["sfz"]);
        tx.open_file(
            options,
            move |s: &mut Workspace, result, _: &mut Tx| match result {
                Ok(Some(path)) => {
                    let name = path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    s.prepare_patch(id, path, name, None);
                }
                Ok(None) => (),
                Err(error) => s.notice = Some(error.to_string()),
            },
        );
    }

    fn prepare_patch(&mut self, id: Id, path: PathBuf, bank: String, version: Option<String>) {
        let files = self.files.project.clone();
        let base = self.session.snapshot();
        let before = Arc::clone(&base);
        self.notice = None;
        self.work(
            Task::Collect,
            move |_| Candidate::prepare(files, &before, id, path, bank, version),
            move |s, result, _| match result {
                Ok(next) if s.matches_base(&base) => {
                    let previous = std::mem::replace(&mut s.files.project, next.files);
                    let old_report = std::mem::replace(&mut s.files.dependencies, next.report);
                    let old_bindings = s.files.verified.replace(next.project);
                    if !s.apply(next.command) {
                        s.files.project = previous;
                        s.files.dependencies = old_report;
                        s.files.verified = old_bindings;
                    } else if !s.files.ready() {
                        s.files.dialog = Some(Dialog::Dependencies(None));
                    }
                }
                Ok(_) => (),
                Err(error) => s.notice = Some(format!("Import failed. {error}")),
            },
        );
    }
}

/// The provisional session validates the complete snapshot without touching the live Undo stack.
struct Candidate {
    files: ProjectFiles,
    command: Command,
    project: Arc<Project>,
    report: DependencyReport,
}

impl Candidate {
    fn prepare(
        mut files: ProjectFiles,
        project: &Project,
        id: Id,
        path: PathBuf,
        bank: String,
        version: Option<String>,
    ) -> Result<Self, StorageError> {
        let (mut patch, assets) =
            files.collect(&path, &bank, version.as_deref().unwrap_or("Local"))?;
        if version.is_none() {
            patch.version = format!("SHA-256 {}", &assets[0].checksum[..12]);
        }
        let command = Command::SetPatch(id, patch, assets);
        let draft = Session::new(project.clone())?
            .prepare(command.clone())?
            .snapshot();
        let report = files.check(&draft);
        if let Some(issue) = report
            .issues
            .iter()
            .find(|i| i.asset.is_some() && i.nodes.contains(&id))
        {
            return Err(StorageError::Asset(path, issue.reason.clone()));
        }
        Ok(Self {
            files,
            command,
            project: draft,
            report,
        })
    }
}
