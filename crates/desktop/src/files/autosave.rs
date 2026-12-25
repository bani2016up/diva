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
    // Cleanup alone doesn't publish the currently open document.
    revision: Option<u64>,
    keep: usize,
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
    cleanup_due: bool,
    pending: Option<Pending>,
    warning: Option<String>,
}

impl Autosave {
    pub(crate) fn configure(&mut self, settings: AutosaveSettings) {
        let settings = settings.normalized();
        if settings.keep != self.settings.keep {
            self.cleanup_due = true;
        }
        self.settings = settings;
        self.due = None;
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            settings: self.settings,
            ..Self::default()
        };
    }

    pub(super) fn opened(&mut self) {
        self.reset();
        // Keep may have changed just before Close or in another project.
        // Perform one retention pass without requiring a new song edit.
        self.cleanup_due = true;
    }

    pub(super) fn loaded_snapshot(&mut self, revision: u64) {
        // Keep the opened historical document available until an edit is
        // published or the user explicitly changes Keep in this session.
        self.cleanup_due = false;
        self.last_revision = Some(revision);
    }

    pub(super) fn manual_save(&mut self) {
        // Save changes the newest revision on disk. A pending cleanup
        // belongs to this folder and must survive an in-place publication.
        self.last_revision = None;
        if !self.cleanup_due && !self.busy() {
            self.reset();
        }
    }

    pub(super) fn cancel(&mut self) {
        if let Some(job) = &self.pending {
            // The snapshot may already have reached disk. Keep its reply
            // channel until poll observes the outcome of retention.
            job.token.cancel();
            if job.revision.is_some() {
                self.last_revision = None;
            }
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    fn poll(&mut self) -> Option<StorageError> {
        let job = self.pending.as_ref()?;
        let error = match job.reply.try_recv() {
            Ok(Ok(())) => {
                if job.revision.is_some() && !job.token.cancelled() {
                    self.last_revision = job.revision;
                }
                self.cleanup_due = job.keep != self.settings.keep;
                None
            }
            Ok(Err(StorageError::Cancelled)) => None,
            Ok(Err(StorageError::Retention(reason)))
                if job.token.cancelled() && reason.kind() == std::io::ErrorKind::Interrupted =>
            {
                self.cleanup_due = true;
                None
            }
            Ok(Err(error)) => Some(error),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(StorageError::Invalid("The autosave worker stopped."))
            }
            Err(mpsc::TryRecvError::Empty) => return None,
        };
        if let Some(reason) = &error {
            // Publication happens before rotation. Even after an Undo the
            // newest disk copy may no longer be the last acknowledged edit.
            if job.revision.is_some() {
                self.last_revision = None;
            }
            self.cleanup_due |= matches!(reason, StorageError::Retention(_));
        }
        self.pending = None;
        error
    }
}

impl Workspace {
    pub(super) fn check_autosave(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.files.recovery.directory.is_some() {
            if self.files.recovery.active.is_none() {
                return false;
            }
        } else if self.files.project.root().is_none() {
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
                let changed = self.session.is_dirty() && state.last_revision != Some(revision);
                if changed || state.cleanup_due {
                    let snapshot = changed.then(|| self.session.snapshot());
                    let files = match &self.files.recovery.active {
                        Some(session) => session.autosave_files(&self.files.project),
                        None => Ok(self.files.project.clone()),
                    };
                    let keep = state.settings.keep;
                    let cleanup_due = state.cleanup_due;
                    let (send, reply) = mpsc::channel();
                    let token = Arc::new(Progress::default());
                    let progress = token.clone();
                    let worker = std::thread::Builder::new()
                        .name("Diva autosave".into())
                        .spawn(move || {
                            let result = files.and_then(|files| {
                                if let Some(snapshot) = snapshot {
                                    files
                                        .autosave(&snapshot, keep, || progress.cancelled())
                                        .and_then(|saved| {
                                            if saved.is_none()
                                                && cleanup_due
                                                && files.opened_snapshot()
                                            {
                                                files.retry_retention_cancellable(keep, || {
                                                    progress.cancelled()
                                                })
                                            } else {
                                                Ok(())
                                            }
                                        })
                                } else if progress.cancelled() {
                                    Err(StorageError::Cancelled)
                                } else {
                                    files.retry_retention_cancellable(keep, || progress.cancelled())
                                }
                            });
                            let _ = send.send(result);
                        });
                    match worker {
                        Ok(_) => {
                            state.pending = Some(Pending {
                                revision: changed.then_some(revision),
                                keep,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn autosave_does_not_skip_the_undo_revision_after_publishing_before_a_cleanup_failure() {
        let mut state = Autosave {
            last_revision: Some(1),
            ..Default::default()
        };
        let (send, reply) = mpsc::channel();
        state.pending = Some(Pending {
            revision: Some(2),
            keep: state.settings.keep,
            token: Arc::new(Progress::default()),
            reply,
        });
        send.send(Err(StorageError::Retention(
            std::io::ErrorKind::PermissionDenied.into(),
        )))
        .unwrap();
        assert!(matches!(state.poll(), Some(StorageError::Retention(_))));
        // The user undoes to revision 1. The newest disk copy is now revision 2.
        assert_ne!(state.last_revision, Some(1));
        assert!(state.cleanup_due);
    }

    #[test]
    fn autosave_cancelled_cleanup_retries_without_promoting_the_loaded_revision() {
        let mut state = Autosave {
            last_revision: Some(11),
            cleanup_due: true,
            ..Default::default()
        };
        let (send, reply) = mpsc::channel();
        state.pending = Some(Pending {
            revision: None,
            keep: state.settings.keep,
            token: Arc::new(Progress::default()),
            reply,
        });
        state.cancel();
        send.send(Err(StorageError::Retention(
            std::io::ErrorKind::Interrupted.into(),
        )))
        .unwrap();
        assert!(state.poll().is_none());
        assert_eq!(state.last_revision, Some(11));
        assert!(state.cleanup_due);
    }

    #[test]
    fn autosave_does_not_cache_the_previous_policy_if_settings_change_during_publication() {
        let mut state = Autosave::default();
        let (send, reply) = mpsc::channel();
        state.pending = Some(Pending {
            revision: Some(2),
            keep: state.settings.keep,
            token: Arc::new(Progress::default()),
            reply,
        });
        state.configure(AutosaveSettings {
            minutes: 5,
            keep: 1,
        });
        send.send(Ok(())).unwrap();
        assert!(state.poll().is_none());
        assert_eq!(state.last_revision, Some(2));
        assert!(
            state.cleanup_due,
            "retry the new limit without republishing"
        );
    }
}

#[cfg(test)]
#[test]
fn autosave_manual_save_in_the_same_folder_preserves_pending_rotation() {
    for ready in [true, false] {
        save_during_rotation_failure(ready);
    }
}
#[cfg(test)]
fn save_during_rotation_failure(ready: bool) {
    use crate::tests::run_workspace;
    use diva_domain::{Command, Time};
    use diva_storage::ProjectFiles;
    let dir = tempfile::tempdir().unwrap();
    let (files, p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    let mut rt = run_workspace();
    rt.update(|s, _| {
        s.install_project(super::Loaded::new(files, p, Time::ZERO));
        assert!(s.apply(Command::RenameProject("Take".into())));
        if ready {
            s.files.autosave.cleanup_due = true;
        } else {
            let (send, reply) = mpsc::channel();
            s.files.autosave.pending = Some(Pending {
                revision: Some(s.session.revision()),
                keep: s.files.autosave.settings.keep,
                token: Arc::new(Progress::default()),
                reply,
            });
            send.send(Err(StorageError::Retention(
                std::io::ErrorKind::PermissionDenied.into(),
            )))
            .unwrap();
        }
        s.save_snapshot(None, None);
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while rt.state.files.worker.is_some() {
        assert!(std::time::Instant::now() < until);
        std::thread::sleep(std::time::Duration::from_millis(4));
        rt.update(|s, tx| {
            s.poll_files(tx);
        });
    }
    assert!(!rt.state.session.is_dirty());
    assert!(rt.state.files.autosave.cleanup_due);
}
