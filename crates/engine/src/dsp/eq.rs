use super::Frame;
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// Transposed direct form II. Each channel has independent state.
#[derive(Default)]
struct Biquad {
    coefficients: [f64; 5],
    memory: [[f64; 2]; 2],
}
impl Biquad {
    fn set(&mut self, b: [f64; 3], a: [f64; 3]) {
        self.coefficients = [
            b[0] / a[0],
            b[1] / a[0],
            b[2] / a[0],
            a[1] / a[0],
            a[2] / a[0],
        ];
    }
    fn process(&mut self, frame: Frame) -> Frame {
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

pub(super) struct Eq {
    rate: f64,
    cut: Biquad,
    shelf: Biquad,
    previous: [f64; 2],
}

impl Eq {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: rate.into(),
            cut: Biquad::default(),
            shelf: Biquad::default(),
            previous: [f64::NAN; 2],
        }
    }
    pub fn reset(&mut self) {
        self.cut.memory = [[0.; 2]; 2];
        self.shelf.memory = [[0.; 2]; 2];
    }

    pub fn process(&mut self, frame: Frame, [cut, db]: [f64; 2]) -> Frame {
        if self.previous[0] != cut {
            let (s, c) = (TAU * cut / self.rate).sin_cos();
            let alpha = s * FRAC_1_SQRT_2;
            let k = (1. + c) / 2.;
            self.cut
                .set([k, -2. * k, k], [1. + alpha, -2. * c, 1. - alpha]);
        }
        if self.previous[1] != db {
            let hz = (self.rate * 0.25).min(5_000.);
            let (s, c) = (TAU * hz / self.rate).sin_cos();
            let a = 10f64.powf(db / 40.);
            let t = 2. * a.sqrt() * s * FRAC_1_SQRT_2;
            let (u, v) = (a + 1., a - 1.);
            self.shelf.set(
                [
                    a * (u + v * c + t),
                    -2. * a * (v + u * c),
                    a * (u + v * c - t),
                ],
                [u - v * c + t, 2. * (v - u * c), u - v * c - t],
            );
        }
        self.previous = [cut, db];
        self.shelf.process(self.cut.process(frame))
    }
}
