use super::{EffectValues, Frame, amplitude, mix};
use diva_domain::Param;

pub(super) struct Processor;

impl Processor {
    pub fn new(_: u32) -> Self {
        Self
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {}

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let drive = controls.value(Param::Drive);
        let amount = controls.value(Param::SaturatorMix);
        let gain = amplitude(drive);
        mix(
            input,
            input.map(|v| (v * gain).tanh()),
            (amount / 100.) as f32,
        )
    }
}

#[cfg(test)]
mod tests;
