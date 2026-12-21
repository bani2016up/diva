//! The worker returns one completion to Rune. Only the UI thread touches Workspace.
use crate::Workspace;
use diva_domain::Project;
use rune::Tx;
use std::sync::{Arc, mpsc};
use std::thread;

type Finish = Box<dyn FnOnce(&mut Workspace, &mut Tx) + Send>;

pub(super) struct Worker {
    output: mpsc::Receiver<Finish>,
}

impl Workspace {
    pub(super) fn work<T: Send + 'static>(
        &mut self,
        run: impl FnOnce() -> T + Send + 'static,
        finish: impl FnOnce(&mut Workspace, T, &mut Tx) + Send + 'static,
    ) {
        if self.files.worker.is_some() {
            self.notice = Some("Wait for the current file operation to finish".into());
            return;
        }
        let (sender, output) = mpsc::channel::<Finish>();
        match thread::Builder::new()
            .name("Diva files".into())
            .spawn(move || {
                let result = run();
                let _ = sender.send(Box::new(move |s, tx| finish(s, result, tx)));
            }) {
            Ok(_) => self.files.worker = Some(Worker { output }),
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    pub(super) fn matches_base(&mut self, base: &Arc<Project>) -> bool {
        if Arc::ptr_eq(&self.session.snapshot(), base) {
            true
        } else {
            self.notice = Some("Project changed while loading. Kept the newer edits.".into());
            false
        }
    }

    pub(crate) fn poll_files(&mut self, tx: &mut Tx) -> bool {
        let Some(work) = &self.files.worker else {
            return false;
        };
        match work.output.try_recv() {
            Ok(finish) => {
                self.files.worker = None;
                tx.instant();
                finish(self, tx);
                true
            }
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_at(tx.clock() + 0.033);
                false
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.files.worker = None;
                self.notice = Some("The file worker stopped unexpectedly".into());
                true
            }
        }
    }
}
