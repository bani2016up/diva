//! The worker returns one completion to Rune. Only the UI thread touches Workspace.
use crate::Workspace;
use diva_domain::Project;
use rune::Tx;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

type Finish = Box<dyn FnOnce(&mut Workspace, &mut Tx) + Send>;

pub(super) enum Task {
    Load,
    Save,
    Check,
    Scan,
    CollectInstrument,
    CollectRecording,
    CollectImpulse,
    Export,
}

#[derive(Default)]
pub(super) struct Progress {
    cancel: AtomicBool,
    fraction: AtomicU32,
}

impl Progress {
    pub fn update(&self, fraction: f32) -> bool {
        self.fraction.store(fraction.to_bits(), Ordering::Relaxed);
        !self.cancelled()
    }
    pub fn fraction(&self) -> f32 {
        f32::from_bits(self.fraction.load(Ordering::Relaxed))
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub(super) struct Worker {
    pub task: Task,
    pub progress: Arc<Progress>,
    output: mpsc::Receiver<Finish>,
}

impl Workspace {
    pub(super) fn work<T: Send + 'static>(
        &mut self,
        task: Task,
        run: impl FnOnce(&Progress) -> T + Send + 'static,
        finish: impl FnOnce(&mut Workspace, T, &mut Tx) + Send + 'static,
    ) {
        if self.files.worker.is_some() {
            self.notice = Some("Wait for the current file operation to finish".into());
            return;
        }
        let progress = Arc::new(Progress::default());
        let token = progress.clone();
        let (sender, output) = mpsc::channel::<Finish>();
        match thread::Builder::new()
            .name("Diva files".into())
            .spawn(move || {
                let result = run(&token);
                let _ = sender.send(Box::new(move |s, tx| finish(s, result, tx)));
            }) {
            Ok(_) => {
                self.files.worker = Some(Worker {
                    task,
                    progress,
                    output,
                })
            }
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
        let alert = self.check_autosave(tx.clock(), tx);
        let name = &self.session.project().name;
        let dirty = self.session.is_dirty();
        let changed = self
            .files
            .title
            .as_ref()
            .is_none_or(|(old, was)| old != name || dirty != *was);
        if changed {
            self.files.title = Some((name.clone(), dirty));
            tx.set_title(format!("{name} — Diva"));
            tx.set_document_edited(dirty);
        }
        let Some(work) = &self.files.worker else {
            return changed || alert;
        };
        match work.output.try_recv() {
            Ok(finish) => {
                self.files.worker = None;
                tx.instant();
                finish(self, tx);
                self.run_check();
                true
            }
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_at(tx.clock() + 0.033);
                if matches!(work.task, Task::Export) {
                    tx.instant();
                    return true;
                }
                changed || alert
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.files.worker = None;
                self.notice = Some("The file worker stopped unexpectedly".into());
                true
            }
        }
    }
}
