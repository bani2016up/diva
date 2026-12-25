use super::{EffectValues, Frame, amplitude};
use diva_domain::Param;

pub(super) struct Processor {
    envelope: f32,
    attack: f32,
    release: f32,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let time_constant = |seconds: f32| 1. - (-1. / (rate as f32 * seconds)).exp();
        Self {
            envelope: 0.,
            attack: time_constant(0.002),
            release: time_constant(0.080),
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.envelope = 0.;
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let db = controls.value(Param::Threshold);
        let ratio = controls.value(Param::Ratio);
        let peak = input[0].abs().max(input[1].abs());
        let coefficient = if peak > self.envelope {
            self.attack
        } else {
            self.release
        };
        self.envelope += coefficient * (peak - self.envelope);
        let threshold = amplitude(db);
        if self.envelope <= threshold {
            return input;
        }
        let gain = (self.envelope / threshold).powf(1. / ratio as f32 - 1.);
        input.map(|v| v * gain)
    }
}
