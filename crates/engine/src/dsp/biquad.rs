use super::Frame;
use std::f64::consts::TAU;

/// Transposed direct form II. Each channel has independent state.
#[derive(Default)]
pub(super) struct Biquad {
    coefficients: [f64; 5],
    pub(super) memory: [[f64; 2]; 2],
}
impl Biquad {
    pub(super) fn set(&mut self, b: [f64; 3], a: [f64; 3]) {
        self.coefficients = [
            b[0] / a[0],
            b[1] / a[0],
            b[2] / a[0],
            a[1] / a[0],
            a[2] / a[0],
        ];
    }
    pub(super) fn process(&mut self, frame: Frame) -> Frame {
        let [b0, b1, b2, a1, a2] = self.coefficients;
        let mut out = [0.; 2];
        for i in 0..2 {
            let input = f64::from(frame[i]);
            let state = &mut self.memory[i];
            let value = b0 * input + state[0];
            state[0] = b1 * input - a1 * value + state[1];
            state[1] = b2 * input - a2 * value;
            out[i] = value as f32;
        }
        out
    }
}

impl Biquad {
    fn tuned(rate: f64, hz: f64, q: f64, numerator: impl FnOnce(f64, f64) -> [f64; 3]) -> Self {
        let (sin, cos) = (TAU * hz.min(0.45 * rate) / rate).sin_cos();
        let alpha = sin / (2. * q);
        let mut filter = Self::default();
        filter.set(numerator(cos, alpha), [1. + alpha, -2. * cos, 1. - alpha]);
        filter
    }

    pub(super) fn low_pass(rate: f64, hz: f64, q: f64) -> Self {
        Self::tuned(rate, hz, q, |cos, _| {
            let b0 = (1. - cos) * 0.5;
            [b0, 2. * b0, b0]
        })
    }

    pub(super) fn high_pass(rate: f64, hz: f64, q: f64) -> Self {
        Self::tuned(rate, hz, q, |cos, _| {
            let b0 = (1. + cos) * 0.5;
            [b0, -2. * b0, b0]
        })
    }

    pub(super) fn band_pass(rate: f64, hz: f64, q: f64) -> Self {
        Self::tuned(rate, hz, q, |_, alpha| [alpha, 0., -alpha])
    }

    pub(super) fn reset(&mut self) {
        self.memory = [[0.; 2]; 2];
    }
}
