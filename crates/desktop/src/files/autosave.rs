//! Autosave runs independently of modal file operations. Only committed snapshots cross threads.
use super::{Workspace, worker::Progress};
use diva_storage::StorageError;
use rune::Tx;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, mpsc};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct AutosaveSettings {
    pub minutes: u16,
    pub keep: usize,
}

impl Default for AutosaveSettings {
    fn default() -> Self {
        Self {
            minutes: 5,
            keep: 100,
        }
    }
}

impl AutosaveSettings {
    pub(crate) fn normalized(self) -> Self {
        let defaults = Self::default();
        Self {
            minutes: if (1..=1440).contains(&self.minutes) {
                self.minutes
            } else {
                defaults.minutes
            },
            keep: if (1..=1000).contains(&self.keep) {
                self.keep
            } else {
                defaults.keep
            },
        }
    }
}

struct Pending {
    revision: u64,
    token: Arc<Progress>,
    reply: mpsc::Receiver<Result<(), StorageError>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

#[derive(Default)]
pub(crate) struct Autosave {
    pub(crate) settings: AutosaveSettings,
    due: Option<f64>,
    last_revision: Option<u64>,
    pending: Option<Pending>,
    warning: Option<String>,
}

impl Autosave {
    pub(crate) fn configure(&mut self, settings: AutosaveSettings) {
        self.settings = settings.normalized();
        self.due = None;
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            settings: self.settings,
            ..Self::default()
        };
    }

    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    fn poll(&mut self) -> Option<StorageError> {
        let job = self.pending.as_ref()?;
        let error = match job.reply.try_recv() {
            Ok(Ok(())) => {
                self.last_revision = Some(job.revision);
                None
            }
            Ok(Err(StorageError::Cancelled)) => None,
            Ok(Err(error)) => Some(error),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(StorageError::Invalid("The autosave worker stopped."))
            }
            Err(mpsc::TryRecvError::Empty) => return None,
        };
        self.pending = None;
        error
    }
}

impl Workspace {
    pub(super) fn check_autosave(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.files.project.root().is_none() {
            return false;
        }
        let state = &mut self.files.autosave;
        let was_busy = state.busy();
        let mut failure = state.poll();
        let recovered = was_busy
            && !state.busy()
            && failure.is_none()
            && state
                .warning
                .take()
                .is_some_and(|last| self.notice.as_ref() == Some(&last));
        if recovered {
            self.notice = None;
        }
        let interval = f64::from(state.settings.minutes) * 60.;
        let due = *state.due.get_or_insert(now + interval);
        if now >= due && !state.busy() {
            if self.files.worker.is_none() {
                state.due = Some(now + interval);
                let revision = self.session.revision();
                if self.session.is_dirty() && state.last_revision != Some(revision) {
                    let snapshot = self.session.snapshot();
                    let files = self.files.project.clone();
                    let keep = state.settings.keep;
                    let (send, reply) = mpsc::channel();
                    let token = Arc::new(Progress::default());
                    let progress = token.clone();
                    let worker = std::thread::Builder::new()
                        .name("Diva autosave".into())
                        .spawn(move || {
                            let result = files
                                .autosave(&snapshot, keep, || progress.cancelled())
                                .map(|_| ());
                            let _ = send.send(result);
                        });
                    match worker {
                        Ok(_) => {
                            state.pending = Some(Pending {
                                revision,
                                token,
                                reply,
                            })
                        }
                        Err(error) => failure = Some(StorageError::Io(error)),
                    }
                }
            } else {
                // A manual Save As may change the root. Reconsider the next revision on completion.
                state.due = Some(now + 0.1);
            }
        }
        tx.wake_at(if state.busy() {
            now + 0.05
        } else {
            state.due.unwrap_or(now + interval)
        });
        if let Some(reason) = failure {
            let warning = if matches!(reason, StorageError::Retention(_)) {
                format!("{reason} Check access to Autosave. Retrying next interval.")
            } else {
                format!(
                    "Autosave failed. {reason} Check free space and project access, or use Save As."
                )
            };
            state.warning = Some(warning.clone());
            self.notice = Some(warning);
            return true;
        }
        recovered
    }
}
