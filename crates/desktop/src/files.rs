//! Native project lifecycle. Workers own all file access and sampler preparation.
#[cfg(test)]
mod tests;
mod worker;

use crate::Workspace;
use diva_domain::{Project, Time};
use diva_library::{Library, LibraryError};
use diva_storage::{DependencyReport, ProjectFiles};
use rune::{App, CloseResponse, Tx};
use worker::Worker;

#[derive(Default)]
pub(crate) struct Files {
    project: ProjectFiles,
    pub(crate) library: Option<Library>,
    pub(crate) dependencies: DependencyReport,
    worker: Option<Worker>,
}

pub(crate) fn file_app(app: App<Workspace>) -> App<Workspace> {
    app.on_close_request(close_request)
}

fn close_request(s: &mut Workspace, _: &mut Tx) -> CloseResponse {
    if s.files.worker.is_some() {
        s.notice = Some("Wait for the current file operation to finish".into());
        CloseResponse::Defer
    } else {
        CloseResponse::Close
    }
}

struct Loaded {
    files: ProjectFiles,
    project: Project,
    position: Time,
    dependencies: DependencyReport,
}

impl Loaded {
    fn new(files: ProjectFiles, project: Project, position: Time) -> Self {
        let dependencies = files.check(&project);
        Self {
            files,
            project,
            position,
            dependencies,
        }
    }

    fn demo(name: &str) -> Result<(Library, Loaded), LibraryError> {
        let library = Library::bundled()?;
        let mut files = ProjectFiles::scratch();
        let (project, position) = match name {
            "Night Drive" => (library.night_drive(&mut files)?, Time::new(17, 2)),
            "First Light" => (library.showcase(&mut files)?, Time::ZERO),
            "Blank canvas" => (Project::new("Untitled"), Time::ZERO),
            _ => return Err(LibraryError::Entry(name.to_owned())),
        };
        Ok((library, Self::new(files, project, position)))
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

    fn startup_interactive() -> Self {
        let mut s = Self::default();
        s.load_demo("Night Drive");
        s
    }

    fn load_demo(&mut self, name: &'static str) {
        let base = self.session.snapshot();
        self.work(
            move || Loaded::demo(name),
            move |s, result, _| {
                if s.matches_base(&base) {
                    s.finish_demo(result);
                }
            },
        );
    }

    fn finish_demo(&mut self, result: Result<(Library, Loaded), LibraryError>) {
        match result {
            Ok((library, loaded)) => {
                self.files.library = Some(library);
                self.install_project(loaded);
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    fn install_project(&mut self, loaded: Loaded) {
        self.files.project = loaded.files;
        self.files.dependencies = loaded.dependencies;
        self.replace_project(loaded.project, loaded.position);
    }
}
