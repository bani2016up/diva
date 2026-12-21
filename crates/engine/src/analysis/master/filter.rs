//! Stereo K-weighting and four-phase intersample reconstruction.
use crate::dsp::Frame;
use std::f64::consts::PI;

pub(super) struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}

impl Filter {
    // De Man parameterization of the ITU response. Both sections are
    // calculated at device setup, including for non-48 kHz devices.
    pub fn weighting(rate: u32) -> [Self; 2] {
        let design = |f: f64, q: f64, shelf: bool| {
            let k = (PI * f / f64::from(rate)).tan();
            let c = k * k;
            let d = k / q;
            let norm = 1. / (1. + d + c);
            let a = [2. * (c - 1.) * norm, (1. - d + c) * norm];
            let b = if shelf {
                let h = 10f64.powf(3.999843853973347 / 20.);
                let m = h.powf(0.4996667741545416) * d;
                [h + c + m, 2. * (c - h), h + c - m].map(|x| x * norm)
            } else {
                [1., -2., 1.]
            };
            Self {
                b,
                a,
                z: [[0.; 2]; 2],
            }
        };
        [
            design(1681.974450955533, 0.7071752369554196, true),
            design(38.13547087602444, 0.5003270373238773, false),
        ]
    }
    pub fn clear(&mut self) {
        self.z = [[0.; 2]; 2];
    }
    #[inline]
    pub fn apply(&mut self, channel: usize, x: f64) -> f64 {
        let state = &mut self.z[channel];
        let y = self.b[0] * x + state[0];
        state[0] = self.b[1] * x - self.a[0] * y + state[1];
        state[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

// ITU-R BS.1770-5 Annex 2, exact integer coefficients in units of 1/8192.
// Floating-point headroom makes the fixed-point attenuation unnecessary.
const PHASES: [[i16; 4]; 12] = [
    [14, -239, -155, -68],
    [90, 240, 271, 122],
    [-161, -424, -477, -218],
    [272, 730, 832, 390],
    [-487, -1364, -1641, -838],
    [1125, 3810, 6388, 7964],
    [7964, 6388, 3810, 1125],
    [-838, -1641, -1364, -487],
    [390, 832, 730, 272],
    [-218, -477, -424, -161],
    [122, 271, 240, 90],
    [-68, -155, -239, 14],
];

#[derive(Default, Clone, Copy)]
pub(super) struct Interpolator {
    history: [Frame; 12],
    pub peak: [f64; 2],
}
impl Interpolator {
    pub fn push(&mut self, frame: Frame) {
        self.history.copy_within(0..11, 1);
        self.history[0] = frame;
        for (i, sample) in frame.into_iter().enumerate() {
            let mut phases = [0.; 4];
            for (s, coefficients) in self.history.iter().zip(PHASES) {
                for (y, c) in phases.iter_mut().zip(coefficients) {
                    *y += f64::from(s[i]) * f64::from(c);
                }
            }
            let value = phases.into_iter().map(f64::abs).fold(0., f64::max) / 8192.;
            self.peak[i] = self.peak[i].max(value).max(f64::from(sample.abs()));
        }
    }
    pub fn finish(mut self) -> [f64; 2] {
        for _ in 1..self.history.len() {
            self.push([0.; 2]);
        }
        self.peak
    }
}
