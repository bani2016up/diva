use super::{Frame, PatchPaths, Plan, Window};
use crate::{BLOCK, EngineError, frames_for_range};
use diva_domain::{Project, Time};

/// An isolated Master render. No output device, audition stream or editor clock.
pub struct Offline {
    plan: Plan,
    first: u64,
    main: u64,
    latency: u64,
    render_end: u64,
    produced: u64,
    peak: f32,
    block: [Frame; BLOCK],
    pending: std::ops::Range<usize>,
    input_remaining: usize,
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
        let latency = plan.history.latency() as u64;
        let render_end = total.checked_add(latency).ok_or(EngineError::Timing)?;
        Ok(Self {
            plan,
            first,
            main,
            latency,
            render_end,
            produced: 0,
            peak: 0.,
            block: [[0.; 2]; BLOCK],
            pending: 0..0,
            input_remaining: 0,
        })
    }

    pub fn frames(&self) -> u64 {
        self.render_end - self.latency
    }
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Fill as many stereo frames as remain. Return zero at the exclusive end.
    pub fn read(&mut self, out: &mut [Frame]) -> Result<usize, EngineError> {
        let mut written = 0;
        while written < out.len() {
            if self.pending.is_empty() {
                if self.produced == self.render_end {
                    break;
                }
                let (end, window) = if self.produced < self.main {
                    (
                        self.main,
                        Window::running(self.first + self.produced, self.first),
                    )
                } else {
                    (
                        self.render_end,
                        Window::frozen(self.first + self.main.saturating_sub(1)),
                    )
                };
                // Compensate at the output so the instrument keeps its original
                // input boundaries. Carry a partial request across output reads.
                if self.input_remaining == 0 {
                    self.input_remaining = out.len();
                }
                let count = (end - self.produced).min(BLOCK as u64) as usize;
                let count = count.min(self.input_remaining);
                self.input_remaining -= count;
                self.plan.process(
                    window.ending_in(self.render_end - self.produced),
                    &mut self.block[..count],
                    &mut (),
                )?;
                let discard = self.latency.saturating_sub(self.produced).min(count as u64) as usize;
                self.pending = discard..count;
                self.produced += count as u64;
                if self.produced == self.main {
                    self.plan.release();
                }
            }
            let count = self.pending.len().min(out.len() - written);
            let block = &self.block[self.pending.start..self.pending.start + count];
            out[written..written + count].copy_from_slice(block);
            for sample in block.iter().flatten() {
                self.peak = self.peak.max(sample.abs());
            }
            written += count;
            self.pending.start += count;
        }
        Ok(written)
    }
}
