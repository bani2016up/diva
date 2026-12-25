//! Attach a recovery lease only after an open succeeds. Startup reads and
//! validates interrupted documents on the same worker as an explicit Open.
use super::{Library, Loaded, Registry, Task, Time, Workspace};
use diva_storage::{Recovered, Recovery, StorageError};
use diva_vst3::Scan;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Tracker {
    pub(super) directory: Option<PathBuf>,
    pub(super) active: Option<Recovery>,
}

impl Tracker {
    pub(super) fn retire(&mut self) -> Result<(), StorageError> {
        if let Some(session) = &self.active {
            session.try_finish()?;
            self.active = None;
        }
        Ok(())
    }

    pub(super) fn needs_save_as(&self) -> bool {
        self.directory.is_some() && self.active.as_ref().is_none_or(Recovery::needs_save_as)
    }
}

pub(super) struct Restore {
    session: Recovery,
    notice: String,
}

impl Loaded {
    pub(super) fn recovered(recovered: Recovered, scan: Arc<Scan>) -> Self {
        let Recovered {
            session,
            project,
            mut files,
            timestamp_ms,
            autosave,
            fallback,
        } = recovered;
        let source = if autosave { "autosave" } else { "manual save" };
        let notice = format!(
            "Recovered {source}{} · {} · {}",
            if fallback { " (fallback)" } else { "" },
            when(timestamp_ms),
            project.name
        );
        files.set_vst_scan(scan);
        let mut loaded = Self::new(files, project, Time::ZERO);
        loaded.recovered = Some(Restore { session, notice });
        loaded
    }
}

impl Workspace {
    pub(super) fn restore_session(&mut self, restore: Restore) {
        self.files.recovery.active = Some(restore.session);
        self.notice = Some(restore.notice);
    }
    pub(super) fn startup_with_recovery(directory: Option<PathBuf>) -> Self {
        let mut s = Self::default();
        let Some(dir) = directory else {
            s.load_demo("Night Drive");
            return s;
        };
        s.files.recovery.directory = Some(dir.clone());
        let base = s.session.snapshot();
        let scan = Arc::clone(s.files.project.vst_scan());
        s.work(
            Task::Load,
            move |_| {
                let result = Recovery::resume(&dir);
                if let Ok(Some(recovered)) = result {
                    let registry = Library::bundled().map(Registry::from).unwrap_or_default();
                    return (Ok((registry, Loaded::recovered(recovered, scan))), None);
                }
                let message = result.err().map(|error| {
                    format!("Recovery pending. {error} Reconnect the volume or open a saved copy.")
                });
                (Loaded::demo("Night Drive"), message)
            },
            move |s, (result, notice), _| {
                if !s.matches_base(&base) {
                    return;
                }
                s.finish_demo(result);
                if let Some(message) = notice {
                    s.notice = Some(message);
                }
            },
        );
        s
    }

    pub(super) fn track_document(&mut self) {
        let Some(directory) = self.files.recovery.directory.clone() else {
            return;
        };
        let files = self.files.project.clone();
        let id = self.session.project().id;
        self.work(
            Task::Load,
            move |_| Recovery::start(&directory, &files, id),
            |s, result, _| match result {
                Ok(session) => {
                    if session.history_unavailable_at_open() {
                        s.notice = Some("Autosave history unavailable. Manual Save still works. Retrying next interval.".into());
                    }
                    s.files.recovery.active = Some(session)
                },
                Err(error) => {
                    s.notice = Some(format!(
                        "Recovery unavailable. {error} Use Save As to protect new edits."
                    ))
                }
            },
        );
    }

    pub(super) fn end_document(&mut self) -> bool {
        if let Err(error) = self.files.recovery.retire() {
            self.notice = Some(format!(
                "Could not retire the recovery session. {error} Retry after restoring access."
            ));
            return false;
        }
        self.files.autosave.cancel();
        true
    }
}

// UTC, independent of user locale or machine time zone. Full 400-year
// Gregorian cycles repeat exactly, including the leap-century exception.
pub(super) fn when(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    let days = seconds / 86400;
    let mut year = 1970 + days / 146097 * 400;
    let mut left = days % 146097;
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    loop {
        let n = 365 + u64::from(leap(year));
        if left < n {
            break;
        }
        left -= n;
        year += 1;
    }
    let mut month = 1;
    for n in [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if left < n {
            break;
        }
        left -= n;
        month += 1;
    }
    format!(
        "{year:04}-{month:02}-{:02} {:02}:{:02}:{:02} UTC",
        left + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}
