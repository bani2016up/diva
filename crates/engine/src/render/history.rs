//! One shared clock ring covers the longest technical delay. A sample can
//! belong to an earlier loop pass or to the input of an export being drained.
use super::{Frame, Score, Window, metronome::Click};
use crate::{BLOCK, clock::Clock, dsp::DelayLine};
use diva_domain::Time;

#[derive(Clone, Copy, Default)]
pub(super) struct Stamp {
    frame: u64,
    frames_per_bar: f64,
    pub wrap: bool,
    pub moving: bool,
}

pub(super) struct History {
    stamps: Box<[Stamp]>,
    attacks: Vec<Attacks>,
    cursor: usize,
    filled: usize,
    pub wrapping: bool,
    monitor: DelayLine<f32>,
}

// Exact attacks need only survive until the last single-origin branch
// consumes them. Time::ZERO also represents an unmodified frame because
// a bar-zero attack maps to frame zero at any tempo.
struct Attacks {
    source: usize,
    times: Box<[Time]>,
    cursor: usize,
}

impl History {
    pub fn new(latency: usize, longest_path: usize, origins: &[(usize, usize)]) -> Self {
        Self {
            stamps: vec![Stamp::default(); longest_path].into_boxed_slice(),
            attacks: origins
                .iter()
                .map(|&(source, len)| Attacks {
                    source,
                    times: vec![Time::ZERO; len].into_boxed_slice(),
                    cursor: 0,
                })
                .collect(),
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
    pub fn position(&self, distance: usize, origin: Option<usize>, clock: Clock) -> Option<u64> {
        let distance = distance.min(self.filled);
        let stamp = self.prior(distance)?;
        Some(if stamp.frames_per_bar == clock.frames_per_bar() {
            stamp.frame
        } else {
            if let Some(origin) = origin {
                let attacks = &self.attacks[origin];
                let len = attacks.times.len();
                let onset = attacks.times[(attacks.cursor + len - distance) % len];
                if onset != Time::ZERO
                    && let Ok(frame) = clock.at(onset)
                {
                    return Some(frame);
                }
            }
            (stamp.frame as f64 / stamp.frames_per_bar * clock.frames_per_bar()).round() as u64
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

    pub fn finish(&mut self, input: Window, score: &Score, len: usize) {
        if self.stamps.is_empty() {
            self.wrapping = false;
            return;
        }
        for line in &mut self.attacks {
            if line.times.is_empty() {
                continue;
            }
            let attacks = score.ops[line.source]
                .part
                .as_ref()
                .unwrap()
                .attacks
                .as_deref();
            for i in 0..len {
                line.times[line.cursor] = attacks.map_or(Time::ZERO, |a| a[i]);
                line.cursor += 1;
                if line.cursor == line.times.len() {
                    line.cursor = 0;
                }
            }
        }
        let frames_per_bar = score.clock.frames_per_bar();
        for i in 0..len {
            self.stamps[self.cursor] = Stamp {
                frame: input.at(i),
                frames_per_bar,
                wrap: self.wrapping && i == 0,
                moving: input.moving,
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
