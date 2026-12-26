//! Native project lifecycle. Workers own all file access and sampler preparation.
mod autosave;
pub(crate) use autosave::AutosaveSettings;
mod dialogs;
mod export;
mod issues;
mod lifecycle;
mod menu;
mod recovery;
mod resources;
#[cfg(test)]
mod tests;
mod vst;
mod vst_recovery;
mod worker;

use crate::{Workspace, library::Registry};
use dialogs::Dialog;
use diva_domain::{Project, Time};
use diva_library::{Library, LibraryError};
use diva_storage::{DependencyReport, ProjectFiles};
use lifecycle::{Change, Folder, close_request, quit_request};
pub(crate) use menu::file_items;
pub(crate) use resources::PatchTarget;
use rune::App;
use worker::{Task, Worker};

#[derive(Default)]
pub(crate) struct Files {
    project: ProjectFiles,
    recovery: recovery::Tracker,
    pub(crate) autosave: autosave::Autosave,
    pub(crate) registry: Registry,
    pub(crate) dependencies: DependencyReport,
    worker: Option<Worker>,
    dialog: Option<Dialog>,
    title: Option<(String, bool)>,
    verified: Option<std::sync::Arc<Project>>,
    pending_check: Option<bool>,
}

impl Files {
    pub(crate) fn active_modal(&self) -> bool {
        self.worker.is_some() || self.dialog.is_some()
    }
}

pub(crate) fn file_app(app: App<Workspace>) -> App<Workspace> {
    app.on_close_request(close_request)
        .on_quit_request(quit_request)
}

struct Loaded {
    files: ProjectFiles,
    project: Project,
    position: Time,
    dependencies: DependencyReport,
    recovered: Option<recovery::Restore>,
}

impl Loaded {
    fn new(files: ProjectFiles, project: Project, position: Time) -> Self {
        let dependencies = files.check(&project);
        Self {
            files,
            project,
            position,
            dependencies,
            recovered: None,
        }
    }

    fn demo(name: &str) -> Result<(Registry, Loaded), LibraryError> {
        let library = Library::bundled()?;
        let mut files = ProjectFiles::scratch();
        let (project, position) = match name {
            "Night Drive" => (library.night_drive(&mut files)?, Time::new(17, 2)),
            "First Light" => (library.showcase(&mut files)?, Time::ZERO),
            "Blank canvas" => (Project::new("Untitled"), Time::ZERO),
            _ => return Err(LibraryError::Entry(name.to_owned())),
        };
        Ok((library.into(), Self::new(files, project, position)))
    }
}

impl Workspace {
    pub(crate) fn startup() -> Self {
        if rune::is_headless() {
            Self::demo("Night Drive")
        } else {
            Self::startup_interactive()
        }
    }

    pub(crate) fn demo(name: &str) -> Self {
        let mut s = Self::default();
        s.finish_demo(Loaded::demo(name));
        s
    }

    #[cfg(test)]
    pub(crate) fn with_project_files(project: Project, files: ProjectFiles) -> Self {
        let mut workspace = Self::default();
        workspace.install_project(Loaded::new(files, project, Time::ZERO));
        workspace
    }

    fn startup_interactive() -> Self {
        let directory = if cfg!(test) {
            None
        } else {
            std::env::home_dir().map(|home| home.join("Library/Application Support/Diva/Recovery"))
        };
        Self::startup_with_recovery(directory)
    }

    fn load_demo(&mut self, name: &'static str) {
        let base = self.session.snapshot();
        self.work(
            Task::Load,
            move |_| Loaded::demo(name),
            move |s, result, _| {
                if s.matches_base(&base) {
                    s.finish_demo(result);
                }
            },
        );
    }

    fn finish_demo(&mut self, result: Result<(Registry, Loaded), LibraryError>) {
        match result {
            Ok((mut registry, mut loaded)) => {
                let scan = self.files.project.vst_scan().clone();
                registry.set_vst_plugins(&scan);
                loaded.files.set_vst_scan(scan);
                self.files.registry = registry;
                self.install_project(loaded);
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    fn install_project(&mut self, mut loaded: Loaded) {
        loaded
            .dependencies
            .verify_instruments(&loaded.project, self.instrument_rate());
        if !self.end_document() {
            return;
        }
        self.files.autosave.opened();
        self.files.project = loaded.files;
        self.files.dependencies = loaded.dependencies;
        self.files.pending_check = None;
        self.files.dialog = (!self.files.ready()).then_some(Dialog::Dependencies(None));
        self.replace_project(loaded.project, loaded.position);
        self.files
            .project
            .align_opened_content(self.session.snapshot());
        if self.files.project.opened_snapshot() {
            self.session.mark_recovered();
            self.files.autosave.loaded_snapshot(self.session.revision());
        }
        self.files.verified = Some(self.session.snapshot());
        if let Some(restore) = loaded.recovered {
            self.restore_session(restore);
        } else {
            self.track_document();
        }
    }
}
