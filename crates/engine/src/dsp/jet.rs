//! Fixture with a triangular sweep and positive moving comb.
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
            line: DelayLine::new((rate as usize / 200).max(4)),
            phase: 0.,
            increment: 0.6 / rate as f32,
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.line.reset();
        self.phase = 0.;
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        // Exercise the playback monitor independently of the moving comb.
        if controls.listening_to_band(None) {
            controls.monitor([input[1], input[0]]);
        }
        let triangle = 1. - (2. * self.phase - 1.).abs();
        self.phase = (self.phase + self.increment).fract();
        let span = (self.line.len() - 2) as f32;
        let delay = 1. + span * (0.1 + 0.8 * triangle);
        let lo = delay.floor() as usize;
        let echo = mix(self.line.tap(lo), self.line.tap(lo + 1), delay.fract());
        self.line.push(input);
        let depth = controls.value(Param::JetDepth) as f32 * 0.01;
        [input[0] + depth * echo[0], input[1] + depth * echo[1]]
    }
}
