use super::{DelayLine, EffectValues, Frame};
use diva_domain::Param;

/// Eight decorrelated paths with an orthogonal feedback matrix and high-frequency damping.
/// The requested decay is the time to lose 60 dB in the low-frequency feedback path.
pub(super) struct Processor {
    rate: f64,
    lines: [DelayLine<f32>; 8],
    diffuse: [DelayLine<f32>; 2],
    absorption: f32,
    damping: [f32; 8],
    decay: f64,
    feedback: [f32; 8],
}

impl Processor {
    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn new(rate: u32) -> Self {
        let line =
            |n: u32| DelayLine::new((f64::from(n) * f64::from(rate) / 48_000.).round() as usize);
        Self {
            rate: rate.into(),
            lines: [1493, 1601, 1747, 1867, 1999, 2131, 2339, 2549].map(line),
            diffuse: [173, 241].map(line),
            absorption: 1. - (-std::f32::consts::TAU * 5200. / rate as f32).exp(),
            damping: [0.; 8],
            decay: 0.,
            feedback: [0.; 8],
        }
    }

    pub fn reset(&mut self) {
        for line in self.lines.iter_mut().chain(&mut self.diffuse) {
            line.reset();
        }
        self.damping.fill(0.);
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let decay = controls.value(Param::Decay);
        let mix = controls.value(Param::ReverbMix);
        if self.decay != decay {
            self.decay = decay;
            for (feedback, line) in self.feedback.iter_mut().zip(&self.lines) {
                *feedback = 10f64.powf(-3. * line.len() as f64 / (self.rate * decay)) as f32;
            }
        }
        let mut diffused = input;
        for (x, line) in diffused.iter_mut().zip(&mut self.diffuse) {
            let delayed = line.tap(line.len());
            let y = delayed - 0.64 * (*x);
            line.push(*x + 0.64 * y);
            *x = y;
        }
        let mut wet = [0.; 2];
        let mut total = 0.;
        for (i, line) in self.lines.iter().enumerate() {
            let sample = line.tap(line.len());
            let v = self.damping[i] + self.absorption * (sample - self.damping[i]);
            self.damping[i] = if v.abs() < 1e-20 { 0. } else { v };
            total += self.damping[i];
            wet[i % 2] += if i % 4 < 2 {
                sample * 0.5
            } else {
                -sample * 0.5
            };
        }
        for (i, line) in self.lines.iter_mut().enumerate() {
            let reflection = self.damping[i] - 0.25 * total;
            line.push(diffused[i % 2] * 0.5 + reflection * self.feedback[i]);
        }
        super::mix(input, wet, (mix / 100.) as f32)
    }
}
