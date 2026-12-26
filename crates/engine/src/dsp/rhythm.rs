use super::{EffectValues, Frame};
use diva_domain::Effect;
use std::f64::consts::TAU;

fn waveform(phase: f64, shape: f64, smoothness: f64) -> f64 {
    match shape {
        1. => {
            let distance = (phase - 0.25).abs();
            let triangle = 1. - 4. * distance.min(1. - distance);
            triangle + smoothness * ((phase * TAU).sin() - triangle)
        }
        2. if smoothness == 0. => {
            if phase < 0.5 {
                1.
            } else {
                -1.
            }
        }
        2. => {
            let edge = (TAU * 0.125 * smoothness).sin();
            let transition = ((phase * TAU).sin() / edge).clamp(-1., 1.);
            transition * (1.5 - 0.5 * transition * transition)
        }
        3. => {
            let ramp = if phase < 0.5 { phase } else { phase - 1. };
            let edge = 0.125 * smoothness;
            let peak = 0.5 - edge;
            if edge > 0. && ramp.abs() > peak {
                let t = (ramp.abs() - peak) / edge;
                ramp.signum() * (1. - 0.5 * t * t * (3. - t))
            } else {
                ramp / peak
            }
        }
        _ => (phase * TAU).sin(),
    }
}

/// Evaluate one cycle of the same left and right gain envelopes used in audio.
/// Phase is in turns, depth and smoothness are percentages.
pub fn rhythm_gains(effect: Effect, phase: f64, shape: f64, smoothness: f64, depth: f64) -> Frame {
    if depth == 0. {
        return [1.; 2];
    }
    let wave = waveform(phase.rem_euclid(1.), shape, smoothness / 100.).clamp(-1., 1.);
    let depth = depth / 100.;
    if effect == Effect::AutoPan {
        let turn = depth * wave;
        [(1. - turn).sqrt() as f32, (1. + turn).sqrt() as f32]
    } else {
        [(1. - depth * (1. - wave) * 0.5) as f32; 2]
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RhythmTiming {
    pub preroll: bool,
    pub loop_start: bool,
    pub playing: bool,
}

impl Default for RhythmTiming {
    fn default() -> Self {
        Self {
            preroll: false,
            loop_start: false,
            playing: true,
        }
    }
}

pub(super) struct Processor {
    period_scale: f64,
    phase: f64,
    rounding_error: f64,
    was_playing: bool,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        Self {
            period_scale: f64::from(rate).recip(),
            phase: 0.,
            rounding_error: 0.,
            was_playing: false,
        }
    }

    pub fn reset(&mut self) {
        self.reset_phase();
        self.was_playing = false;
    }

    fn reset_phase(&mut self) {
        self.phase = 0.;
        self.rounding_error = 0.;
    }

    pub fn process(&mut self, kind: Effect, input: Frame, controls: impl EffectValues) -> Frame {
        let keys = kind.rhythm_parameters().expect("rhythmic effect");
        let time = controls.rhythm_timing();
        if !time.preroll
            && (time.loop_start || (time.playing && !self.was_playing))
            && controls.value(keys.restart) == 0.
        {
            self.reset_phase();
        }
        let [left, right] = rhythm_gains(
            kind,
            self.phase + controls.value(keys.phase) / 360.,
            controls.value(keys.waveform),
            controls.value(keys.smoothness),
            controls.value(keys.depth),
        );
        if !time.preroll {
            // Integrate the resolved rate at each audio sample, including after
            // automated division changes. Carry rounding error across turns.
            let step = controls.value(keys.rate) * self.period_scale - self.rounding_error;
            let next = self.phase + step;
            self.rounding_error = (next - self.phase) - step;
            self.phase = next.fract();
            self.was_playing = time.playing;
        }
        [input[0] * left, input[1] * right]
    }
}
