use super::{EffectValues, Frame, amplitude, mix};
use diva_domain::Param;
use std::f64::consts::PI;

#[derive(Default)]
struct LowPass {
    cutoff: f64,
    coefficient: f64,
    state: [f64; 2],
}

impl LowPass {
    fn process(&mut self, input: Frame, cutoff: f64, rate: f64) -> Frame {
        if cutoff == 0. {
            self.state = [0.; 2];
            return input;
        }
        if cutoff != self.cutoff {
            self.cutoff = cutoff;
            // Choose the one-pole coefficient for a digital −3 dB cutoff.
            let x = 2. * (PI * (cutoff / rate).min(0.5)).sin().powi(2);
            self.coefficient = (x * (x + 2.)).sqrt() - x;
        }
        for (state, sample) in self.state.iter_mut().zip(input) {
            *state += self.coefficient * (f64::from(sample) - *state);
        }
        self.state.map(|sample| sample as f32)
    }
}

struct HoldClock {
    active: bool,
    phase: f64,
    rounding_error: f64,
    period_offset: f64,
    random: u32,
    held: Frame,
}

impl Default for HoldClock {
    fn default() -> Self {
        Self {
            active: false,
            phase: 0.,
            rounding_error: 0.,
            period_offset: 0.,
            random: 0x68bc_21eb,
            held: [0.; 2],
        }
    }
}

impl HoldClock {
    fn next_offset(&mut self) -> f64 {
        // A fixed nonzero seed makes each transport reset repeatable.
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        2. * f64::from(self.random) / f64::from(u32::MAX) - 1.
    }

    fn process(&mut self, input: Frame, frequency: f64, rate: f64, jitter: f64) -> Frame {
        if !self.active {
            self.phase = 0.;
            self.rounding_error = 0.;
            self.active = true;
        } else {
            // Each frame advances by frequency/rate turns. Accumulate in Hz
            // units to keep whole-Hz clocks exact, even over long intervals.
            let step = frequency - self.rounding_error;
            let phase = self.phase + step;
            self.rounding_error = (phase - self.phase) - step;
            self.phase = phase;
            let period = rate * (1. + self.period_offset * jitter).max(frequency / rate);
            if self.phase + 4. * f64::EPSILON * rate < period {
                return self.held;
            }
            // Carry the fractional frame forward instead of rounding every period.
            self.phase = (self.phase - period).max(0.);
        }
        self.held = input;
        self.period_offset = if jitter == 0. { 0. } else { self.next_offset() };
        input
    }
}

pub(super) struct Processor {
    rate: f64,
    clock: HoldClock,
    pre: LowPass,
    post: LowPass,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: f64::from(rate),
            clock: HoldClock::default(),
            pre: LowPass::default(),
            post: LowPass::default(),
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.clock = HoldClock::default();
        self.pre.state = [0.; 2];
        self.post.state = [0.; 2];
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        let drive = amplitude(controls.value(Param::CrusherDrive));
        let driven = input.map(|sample| sample * drive);
        let mut wet = self
            .pre
            .process(driven, controls.value(Param::CrusherPreFilter), self.rate);
        let frequency = controls.value(Param::CrusherRate);
        if controls.value(Param::CrusherHold) == 1. && frequency < self.rate {
            let jitter = controls.value(Param::CrusherJitter) / 100.;
            wet = self.clock.process(wet, frequency, self.rate, jitter);
        } else {
            self.clock.active = false;
        }
        let depth = controls.value(Param::CrusherDepth) as u32;
        if depth != 0 {
            let scale = (1_u32 << (depth - 1)) as f32;
            wet = wet.map(|sample| (sample * scale).round().clamp(-scale, scale - 1.) / scale);
        }
        wet = self
            .post
            .process(wet, controls.value(Param::CrusherPostFilter), self.rate);
        let trim = amplitude(controls.value(Param::CrusherTrim));
        wet = wet.map(|sample| sample * trim);
        match controls.value(Param::CrusherMix) {
            0. => aligned,
            100. => wet,
            amount => mix(aligned, wet, (amount / 100.) as f32),
        }
    }
}
