use super::{Frame, PatchPaths, Plan, Window};
use crate::{BLOCK, EngineError, frames_for_range};
use diva_domain::{Project, Time};

/// An isolated Master render. No output device, audition stream or editor clock.
pub struct Offline {
    plan: Plan,
    first: u64,
    main: u64,
    total: u64,
    produced: u64,
    peak: f32,
}

impl Offline {
    pub fn new(
        project: &Project,
        patches: &PatchPaths,
        rate: u32,
        start: Time,
        end: Time,
        tail_seconds: f64,
    ) -> Result<Self, EngineError> {
        Self::with_instruments(
            project,
            patches,
            &diva_vst3::Instruments::new(),
            rate,
            start,
            end,
            tail_seconds,
        )
    }

    /// Build a separate offline instance for each audible VST3 Instrument.
    /// Use the macOS main thread or a worker with a running main queue.
    pub fn with_instruments(
        project: &Project,
        patches: &PatchPaths,
        instruments: &diva_vst3::Instruments,
        rate: u32,
        start: Time,
        end: Time,
        tail_seconds: f64,
    ) -> Result<Self, EngineError> {
        let total = frames_for_range(project, rate, start, end, tail_seconds)?;
        let main = frames_for_range(project, rate, start, end, 0.)?;
        if total == 0 {
            return Err(EngineError::InvalidRange);
        }
        let plan = Plan::with_instruments(project, patches, instruments, rate, Some((start, end)))?;
        let first = plan.score.clock.at(start)?;
        first.checked_add(main).ok_or(EngineError::Timing)?;
        Ok(Self {
            plan,
            first,
            main,
            total,
            produced: 0,
            peak: 0.,
        })
    }

    pub fn frames(&self) -> u64 {
        self.total
    }
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Fill as many stereo frames as remain. Return zero at the exclusive end.
    pub fn read(&mut self, out: &mut [Frame]) -> Result<usize, EngineError> {
        let mut written = 0;
        while written < out.len() && self.produced < self.total {
            let (end, window) = if self.produced < self.main {
                (
                    self.main,
                    Window::running(self.first + self.produced, self.first),
                )
            } else {
                (
                    self.total,
                    Window::frozen(self.first + self.main.saturating_sub(1)),
                )
            };
            let count = (end - self.produced).min(BLOCK as u64) as usize;
            let count = count.min(out.len() - written);
            let block = &mut out[written..written + count];
            self.plan.process(window, block, &mut ())?;
            for sample in block.iter().flatten() {
                self.peak = self.peak.max(sample.abs());
            }
            written += count;
            self.produced += count as u64;
            if self.produced == self.main {
                self.plan.release();
            }
        }
        Ok(written)
    }
}
