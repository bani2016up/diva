//! A short monitoring click lives after the shared Master renderer.
use super::Window;
use crate::{clock::Clock, dsp::Frame};
use diva_domain::{Project, Rhythm, Time};

pub(super) struct Click {
    count: i64,
    tick: Vec<f32>,
    accent: Vec<f32>,
}

impl Click {
    pub fn new(project: &Project, rate: u32) -> Self {
        let meter = project.meter;
        let subdivision = match project.metronome.rhythm {
            Rhythm::Auto => meter.denominator,
            Rhythm::Eighths => 8,
            Rhythm::Sixteenths => 16,
        };
        let count = i64::from(meter.beats) * i64::from(subdivision / meter.denominator);
        let pulse = |frequency: f32, gain: f32| {
            (0..rate / 60)
                .map(|i| {
                    let t = i as f32 / rate as f32;
                    let wave = (std::f32::consts::TAU * frequency * t).sin();
                    gain * wave * (-435. * t).exp()
                })
                .collect()
        };
        Self {
            count,
            tick: pulse(1060., 0.055),
            accent: pulse(1570., 0.082),
        }
    }

    pub fn mix(&self, clock: Clock, window: Window, out: &mut [Frame]) {
        // Find nearby pulses, then round each absolute musical boundary once.
        // At the fastest tempo a sixteenth still exceeds the click and one block.
        let pulse = (clock.bars(window.start) * self.count as f64) as i64;
        for index in pulse.saturating_sub(1).max(0)..=pulse.saturating_add(1) {
            let Ok(start) = clock.at(Time::new(index, self.count)) else {
                continue;
            };
            if start < window.since || start >= window.start + out.len() as u64 {
                continue;
            }
            let sound = if index % self.count == 0 {
                &self.accent
            } else {
                &self.tick
            };
            let skip = window.start.saturating_sub(start) as usize;
            if skip >= sound.len() {
                continue;
            }
            let offset = start.saturating_sub(window.start) as usize;
            for (frame, sample) in out[offset..].iter_mut().zip(&sound[skip..]) {
                frame[0] += sample;
                frame[1] += sample;
            }
        }
    }
}
