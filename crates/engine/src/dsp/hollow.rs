//! Fixture with a sinusoidal sweep crossing a delayed dry path.
use super::{DelayLine, EffectValues, Frame, mix};
use diva_domain::Param;

pub(super) struct Processor {
    line: DelayLine<Frame>,
    phase: f32,
    increment: f32,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        Self {
            line: DelayLine::new((rate as usize / 300).max(24)),
            phase: 0.,
            increment: 0.8 / rate as f32,
        }
    }

    pub fn latency(_: u32) -> usize {
        11
    }

    pub fn reset(&mut self) {
        self.line.reset();
        self.phase = 0.;
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        let sweep = 0.5 + 0.5 * (self.phase * std::f32::consts::TAU).cos();
        self.phase = (self.phase + self.increment).fract();
        let delay = 1. + sweep * (self.line.len() - 2) as f32;
        let lo = delay.floor() as usize;
        let echo = mix(self.line.tap(lo), self.line.tap(lo + 1), delay.fract());
        self.line.push(input);
        let depth = controls.value(Param::HollowDepth) as f32 * 0.01;
        [aligned[0] - depth * echo[0], aligned[1] - depth * echo[1]]
    }
}
