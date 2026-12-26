use super::{Change, Folder, Task, Workspace};
use crate::{layout::Layout, ui::*};
use rune::{Color, El, TextStyle, Tx, el};
use std::path::PathBuf;

pub(super) enum Dialog {
    Unsaved(Change),
    Dependencies(Option<String>),
    VstReplacement(Box<super::vst_recovery::Replacement>),
    Export(Box<super::export::Wave>),
    Folder(PathBuf, Folder),
}

pub(super) fn panel(layout: Layout, key: &str, title: &str, width: f32, height: f32) -> El {
    el().key(key.to_owned())
        .label(title.to_owned())
        .role("dialog")
        .absolute((layout.width - width) / 2., (layout.height - height) / 2.)
        .size(width, height)
        .radius(6.)
        .fill(rgb(BAR))
        .border(1., rgb(0x505158))
        .shadow(8., 22., Color::BLACK.alpha(0.55))
        .modal_tx(true, Workspace::cancel_file)
        .on_escape(Workspace::cancel_file)
        .child(
            label(title)
                .font(TextStyle::new(15., 650.))
                .absolute(16., 13.)
                .w(width - 32.),
        )
}

pub(super) fn action(key: &str, title: &str, x: f32, y: f32, primary: bool) -> El {
    button(key, title)
        .absolute(x, y)
        .size(98., 30.)
        .fill(rgb(if primary { ACCENT } else { RAISED }))
        .child(label(title).color(rgb(if primary { WELL } else { TEXT })))
}

pub(super) fn cancel(x: f32, y: f32) -> El {
    action("file-cancel", "Cancel", x, y, false).on_press(Workspace::cancel_file)
}

pub(super) fn with_error(panel: El, error: Option<&str>, width: f32, y: f32) -> El {
    let Some(message) = error else {
        return panel;
    };
    panel.child(
        label(message)
            .key("file-error")
            .role("alert")
            .label(message.to_owned())
            .absolute(16., y)
            .w(width)
            .color(rgb(ACCENT))
            .help(message.to_owned()),
    )
}

impl Workspace {
    pub(crate) fn file_overlay(&self, layout: Layout) -> Option<El> {
        if let Some(worker) = &self.files.worker {
            let saving = matches!(worker.task, Task::Save);
            let title = match worker.task {
                Task::Export => {
                    return Some(super::export::progress_panel(
                        layout,
                        worker.progress.fraction(),
                    ));
                }
                Task::Load => "Opening project…",
                Task::Save => "Saving project…",
                Task::CollectInstrument => "Preparing instrument…",
                Task::CollectRecording => "Preparing recording…",
                Task::CollectImpulse => "Preparing impulse response…",
                Task::Scan => "Scanning VST3 plugins…",
                Task::Check => "Checking project resources…",
            };
            let view = panel(
                layout,
                "file-working",
                title,
                348.,
                if saving { 96. } else { 52. },
            );
            return Some(if saving {
                view.child(cancel(234., 50.))
            } else {
                view
            });
        }
        let panel = match self.files.dialog.as_ref()? {
            Dialog::Dependencies(error) => self.dependency_panel(layout, error.as_deref()),
            Dialog::VstReplacement(replacement) => self.vst_replacement_panel(layout, replacement),
            Dialog::Export(editor) => editor.view(layout, self.session.project()),
            Dialog::Unsaved(_) => {
                let title = format!("Save changes to “{}”?", self.session.project().name);
                panel(layout, "file-unsaved", &title, 432., 148.)
                    .child(
                        label("Unsaved changes will be lost if you discard them.")
                            .absolute(16., 53.)
                            .color(rgb(MUTED)),
                    )
                    .child(
                        action("file-discard", "Discard", 16., 102., false).on_press(Self::discard),
                    )
                    .child(cancel(212., 102.))
                    .child(
                        action("file-save", "Save", 318., 102., true).on_press(Self::confirm_file),
                    )
            }
            Dialog::Folder(parent, purpose) => {
                let title = match purpose {
                    Folder::New => "New project",
                    Folder::Save(_) => "Save project as",
                };
                let location = format!("Parent folder  {}", parent.display());
                panel(layout, "file-folder", title, 456., 180.)
                    .child(
                        label(&location)
                            .absolute(16., 44.)
                            .w(424.)
                            .color(rgb(MUTED))
                            .help(location),
                    )
                    .child(
                        field_view(&self.input, TextStyle::new(14., 500.))
                            .key("file-name")
                            .label("Project folder name")
                            .absolute(16., 72.)
                            .size(424., 34.)
                            .px(8.)
                            .autofocus()
                            .on_edit(|s: &mut Workspace| &mut s.input)
                            .on_submit(Self::confirm_file),
                    )
                    .child(cancel(236., 134.))
                    .child(
                        action(
                            "file-confirm",
                            if matches!(purpose, Folder::New) {
                                "Create"
                            } else {
                                "Save"
                            },
                            342.,
                            134.,
                            true,
                        )
                        .on_press(Self::confirm_file),
                    )
            }
        };
        Some(panel)
    }

    pub(super) fn cancel_file(&mut self, tx: &mut Tx) {
        if let Some(worker) = &self.files.worker {
            if matches!(worker.task, Task::Save | Task::Export) {
                worker.progress.cancel();
            }
            return;
        }
        match self.files.dialog.take() {
            Some(Dialog::VstReplacement(_)) => self.return_to_dependencies(),
            Some(
                Dialog::Unsaved(Change::Quit) | Dialog::Folder(_, Folder::Save(Some(Change::Quit))),
            ) => tx.cancel_quit(),
            _ => (),
        }
        tx.blur();
        tx.instant();
    }

    fn discard(&mut self, tx: &mut Tx) {
        if let Some(Dialog::Unsaved(next)) = self.files.dialog.take() {
            self.replace_document(next, tx);
        }
    }

    fn confirm_file(&mut self, tx: &mut Tx) {
        tx.instant();
        tx.blur();
        match self.files.dialog.take() {
            Some(Dialog::Unsaved(next)) => self.save_project(Some(next), tx),
            Some(Dialog::Folder(parent, purpose)) => {
                let name = self.input.text.trim().to_owned();
                match purpose {
                    Folder::New => self.change(Change::New(parent, name), tx),
                    Folder::Save(next) => self.save_snapshot(Some((parent, name)), next),
                }
            }
            None
            | Some(Dialog::Dependencies(_) | Dialog::VstReplacement(_) | Dialog::Export(_)) => (),
        }
    }
}
