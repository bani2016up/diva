use super::{EffectValues, Frame};
use diva_domain::Param;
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

#[derive(Default)]
struct Shelf {
    filter: Biquad,
    hz: f64,
    db: f64,
}

impl Shelf {
    fn process(&mut self, frame: Frame, rate: f64, hz: f64, db: f64) -> Frame {
        // Keep the original quarter-rate limit for the synthetic 8 kHz comparison.
        let hz = hz.min(rate * 0.25);
        if self.hz != hz || self.db != db {
            self.hz = hz;
            self.db = db;
            let (s, c) = (TAU * hz / rate).sin_cos();
            let a = 10f64.powf(db / 40.);
            let t = 2. * a.sqrt() * s * FRAC_1_SQRT_2;
            let (u, v) = (a + 1., a - 1.);
            self.filter.set(
                [
                    a * (u + v * c + t),
                    -2. * a * (v + u * c),
                    a * (u + v * c - t),
                ],
                [u - v * c + t, 2. * (v - u * c), u - v * c - t],
            );
        }
        self.filter.process(frame)
    }
}

pub(super) struct Eq {
    rate: f64,
    cut: Biquad,
    shelf: Shelf,
    bands: Box<[Shelf]>,
    previous_cut: f64,
}

impl Eq {
    pub fn new(rate: u32, bands: usize) -> Self {
        Self {
            rate: rate.into(),
            cut: Biquad::default(),
            shelf: Shelf::default(),
            bands: (0..bands).map(|_| Shelf::default()).collect(),
            previous_cut: f64::NAN,
        }
    }
    pub fn reset(&mut self) {
        self.cut.memory = [[0.; 2]; 2];
        self.shelf.filter.memory = [[0.; 2]; 2];
        for band in &mut self.bands {
            band.filter.memory = [[0.; 2]; 2];
        }
    }

    pub fn process(&mut self, frame: Frame, controls: impl EffectValues) -> Frame {
        let cut = controls.value(Param::LowCut);
        if self.previous_cut != cut {
            self.previous_cut = cut;
            let (s, c) = (TAU * cut / self.rate).sin_cos();
            let alpha = s * FRAC_1_SQRT_2;
            let k = (1. + c) / 2.;
            self.cut
                .set([k, -2. * k, k], [1. + alpha, -2. * c, 1. - alpha]);
        }
        let mut output = self.shelf.process(
            self.cut.process(frame),
            self.rate,
            controls.value(Param::ShelfFrequency),
            controls.value(Param::HighShelf),
        );
        for (i, band) in self.bands.iter_mut().enumerate() {
            output = band.process(
                output,
                self.rate,
                controls.band(i, Param::Frequency),
                controls.band(i, Param::Gain),
            );
        }
        output
    }
}
