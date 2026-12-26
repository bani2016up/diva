use super::{EffectValues, Frame, mix};
use diva_domain::Param;
use std::f64::consts::{PI, TAU};

const STAGE_COUNTS: [usize; 3] = [4, 8, 12];
const MAX_STAGES: usize = STAGE_COUNTS[STAGE_COUNTS.len() - 1];

/// A normalized lattice keeps each stage energy-preserving as its pole moves.
#[derive(Clone, Copy, Default)]
struct Cascade {
    history: [f32; MAX_STAGES],
    feedback: f32,
}

impl Cascade {
    fn process(
        &mut self,
        len: usize,
        input: f32,
        pole: f32,
        rotation: f32,
        feedback: f32,
    ) -> f32 {
        let mut sample = input + feedback * self.feedback;
        for state in &mut self.history[..len] {
            let next = rotation * sample - pole * *state;
            sample = pole * sample + rotation * *state;
            *state = next;
        }
        self.feedback = sample;
        sample
    }
}

fn sweep_frequency(center: f64, span: f64, position: f64) -> f64 {
    center.log2() + 0.5 * span * position
}

fn prewarp(rate: f64, octave: f64) -> f64 {
    (PI * octave.exp2().clamp(10., rate * 0.45) / rate).tan()
}

#[derive(Clone, Copy)]
struct Motion {
    octave: [f64; 2],
    feedback: f32,
    blend: f32,
    stages: [f32; STAGE_COUNTS.len()],
}

impl Motion {
    fn approach(self, next: Self, alpha: f64) -> Self {
        let smooth = |a, b| a + alpha as f32 * (b - a);
        Self {
            octave: std::array::from_fn(|i| self.octave[i] + alpha * (next.octave[i] - self.octave[i])),
            feedback: smooth(self.feedback, next.feedback),
            blend: smooth(self.blend, next.blend),
            stages: std::array::from_fn(|i| smooth(self.stages[i], next.stages[i])),
        }
    }
}

pub(super) struct Processor {
    rate: f64,
    phase: f64,
    alpha: f64,
    current: Option<Motion>,
    banks: [[Cascade; STAGE_COUNTS.len()]; 2],
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate);
        Self {
            rate,
            phase: 0.,
            alpha: -(-1. / (0.003 * rate)).exp_m1(),
            current: None,
            banks: Default::default(),
        }
    }

    pub const fn latency(_rate: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.phase = 0.;
        self.current = None;
        self.banks = Default::default();
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        let stages = controls.value(Param::PhaserStages) as usize;
        let center = controls.value(Param::PhaserCenter);
        let span = controls.value(Param::PhaserSpan);
        let position = if controls.value(Param::PhaserSweep) == 0. {
            let offset = controls.value(Param::PhaserStereo).to_radians();
            [self.phase.sin(), (self.phase + offset).sin()]
        } else {
            [controls.value(Param::PhaserPosition) / 50. - 1.; 2]
        };
        let next = Motion {
            octave: position.map(|x| sweep_frequency(center, span, x)),
            feedback: (controls.value(Param::PhaserFeedback) / 100.) as f32,
            blend: (controls.value(Param::PhaserBlend) / 100.) as f32,
            stages: std::array::from_fn(|i| f32::from(u8::from(i == stages))),
        };
        let motion = self.current.map_or(next, |old| old.approach(next, self.alpha));
        self.current = Some(motion);
        self.phase += TAU * controls.value(Param::PhaserRate) / self.rate;
        if self.phase >= TAU {
            self.phase -= TAU;
        }

        // Every stage count keeps its own feedback history. Crossfade outputs
        // outside those loops so a moving selector cannot amplify either loop.
        let wet = std::array::from_fn(|i| {
            let t = prewarp(self.rate, motion.octave[i]);
            let pole = ((t - 1.) / (t + 1.)) as f32;
            let rotation = (2. * t.sqrt() / (1. + t)) as f32;
            let x = input[i] * (1. - motion.feedback.abs());
            self.banks[i]
                .iter_mut()
                .zip(STAGE_COUNTS)
                .zip(motion.stages)
                .map(|((bank, count), weight)| {
                    weight * bank.process(count, x, pole, rotation, motion.feedback)
                })
                .sum()
        });
        mix(aligned, wet, motion.blend)
    }
}

/// Frozen linear magnitude response for the native editor. Position is a
/// normalized sweep coordinate from -1 to 1.
pub struct PhaserResponse {
    rate: f64,
    tangent: f64,
    stages: f64,
    feedback: f64,
    blend: f64,
}

impl PhaserResponse {
    pub fn new(rate: u32, position: f64, value: impl Fn(Param) -> f64) -> Self {
        let rate = f64::from(rate);
        let octave = sweep_frequency(value(Param::PhaserCenter), value(Param::PhaserSpan), position);
        Self {
            rate,
            tangent: prewarp(rate, octave),
            stages: STAGE_COUNTS[value(Param::PhaserStages) as usize] as f64,
            feedback: value(Param::PhaserFeedback) / 100.,
            blend: value(Param::PhaserBlend) / 100.,
        }
    }

    pub fn magnitude(&self, hz: f64) -> f64 {
        let omega = TAU * hz.min(0.5 * self.rate) / self.rate;
        let phase = -2. * self.stages * ((0.5 * omega).tan() / self.tangent).atan();
        let (wet_im, wet_re) = phase.sin_cos();
        // One explicit sample delay returns the previous wet sample to the input.
        let (loop_im, loop_re) = (phase - omega).sin_cos();
        let denominator = [1. - self.feedback * loop_re, -self.feedback * loop_im];
        let wet = self.blend * (1. - self.feedback.abs());
        let dry = 1. - self.blend;
        (dry * denominator[0] + wet * wet_re).hypot(dry * denominator[1] + wet * wet_im)
            / denominator[0].hypot(denominator[1])
    }
}
