//! Check a candidate before publishing a revision. The engine owns scheduling limits.
//! A preview, commit, file check and Play can all reuse one validated snapshot.

use crate::Workspace;
use diva_domain::Project;
use diva_engine::EngineError;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Preflight {
    checked: Option<Arc<Project>>,
    rate: u32,
    issue: Option<String>,
    #[cfg(test)]
    pub(super) runs: usize,
}

impl Preflight {
    fn check(&mut self, project: Arc<Project>, rate: u32) -> Option<String> {
        let reusable = self.rate == rate
            && self.checked.as_ref().is_some_and(|prior| {
                Arc::ptr_eq(prior, &project) || diva_engine::same_schedule(prior, &project)
            });
        if !reusable {
            self.issue = diva_engine::validate_schedule(&project, rate)
                .err()
                .map(|error| match error {
                    EngineError::Density { limit } => format!(
                        "Over {limit} MIDI events per block. Thin the pattern or lengthen the loop."
                    ),
                    error => error.to_string(),
                });
            self.rate = rate;
            #[cfg(test)]
            {
                self.runs += 1;
            }
        }
        self.checked = Some(project);
        self.issue.clone()
    }
}

impl Workspace {
    pub(crate) fn output_rate(&self) -> u32 {
        self.status
            .device
            .as_ref()
            .map(|d| d.rate)
            .filter(|r| *r != 0)
            .unwrap_or(48_000)
    }

    pub(crate) fn playback_rate(&self) -> Option<u32> {
        self.status.playing.then(|| self.output_rate())
    }

    pub fn schedule_error(&mut self, project: Arc<Project>) -> Option<String> {
        self.preflight.check(project, self.output_rate())
    }

    pub(super) fn active_snapshot(&self) -> Arc<Project> {
        self.preview
            .as_ref()
            .map(|p| p.snapshot())
            .unwrap_or_else(|| self.session.snapshot())
    }

    pub(super) fn active_schedule_error(&mut self) -> Option<String> {
        self.schedule_error(self.active_snapshot())
    }

    pub fn check_live_schedule(&mut self) -> bool {
        if let Some(error) = self.active_schedule_error() {
            self.notice = Some(error);
            return false;
        }
        true
    }
}
