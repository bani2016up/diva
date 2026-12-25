//! One shared clock ring covers the longest technical delay. A sample can
//! belong to an earlier loop pass or to the input of an export being drained.
use super::{Frame, Window, metronome::Click};
use crate::{BLOCK, clock::Clock, dsp::DelayLine};

#[derive(Clone, Copy, Default)]
pub(super) struct Stamp {
    frame: u64,
    frames_per_bar: f64,
    pub wrap: bool,
}

pub(super) struct History {
    stamps: Box<[Stamp]>,
    cursor: usize,
    filled: usize,
    pub wrapping: bool,
    monitor: DelayLine<f32>,
}

impl History {
    pub fn new(latency: usize, longest_path: usize) -> Self {
        Self {
            stamps: vec![Stamp::default(); longest_path].into_boxed_slice(),
            cursor: 0,
            filled: 0,
            wrapping: false,
            monitor: DelayLine::new(latency),
        }
    }

    pub fn reset(&mut self) {
        self.filled = 0;
        self.wrapping = false;
        self.monitor.reset();
    }

    /// Only the Master path delays output, the monitoring click and render drain.
    pub fn latency(&self) -> usize {
        self.monitor.len()
    }

    pub fn has_delays(&self) -> bool {
        !self.stamps.is_empty()
    }

    pub fn preroll(&self, latency: usize) -> usize {
        latency.saturating_sub(self.filled)
    }

    /// Keep exact integer frames unless a tempo or meter edit changed the clock.
    /// Before the line fills, the earliest queued level is the gain ramp origin.
    pub fn position(&self, distance: usize, frames_per_bar: f64) -> Option<u64> {
        let stamp = self.prior(distance.min(self.filled))?;
        Some(if stamp.frames_per_bar == frames_per_bar {
            stamp.frame
        } else {
            (stamp.frame as f64 / stamp.frames_per_bar * frames_per_bar).round() as u64
        })
    }

    pub fn prior(&self, distance: usize) -> Option<Stamp> {
        if distance == 0 || distance > self.filled {
            return None;
        }
        let index = if distance > self.cursor {
            self.cursor + self.stamps.len() - distance
        } else {
            self.cursor - distance
        };
        Some(self.stamps[index])
    }

    pub fn finish(&mut self, input: Window, frames_per_bar: f64, len: usize) {
        if self.stamps.is_empty() {
            return;
        }
        for i in 0..len {
            self.stamps[self.cursor] = Stamp {
                frame: input.at(i),
                frames_per_bar,
                wrap: self.wrapping && i == 0,
            };
            self.cursor += 1;
            if self.cursor == self.stamps.len() {
                self.cursor = 0;
            }
        }
        self.filled = (self.filled + len).min(self.stamps.len());
        self.wrapping = false;
    }

    /// The monitoring click is aligned with the audible mix after metering.
    pub fn monitor(
        &mut self,
        click: Option<&Click>,
        clock: Clock,
        input: Window,
        out: &mut [Frame],
    ) {
        let Some(click) = click else {
            self.monitor.reset();
            return;
        };
        if self.latency() == 0 {
            click.mix(clock, input, out);
            return;
        }
        let mut ticks = [[0.; 2]; BLOCK];
        if input.moving {
            click.mix(clock, input, &mut ticks[..out.len()]);
        }
        for (frame, tick) in out.iter_mut().zip(ticks) {
            let value = self.monitor.delay(tick[0], self.latency());
            frame[0] += value;
            frame[1] += value;
        }
    }
}
