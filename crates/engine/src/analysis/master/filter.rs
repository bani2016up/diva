//! Stereo K-weighting for loudness measurement.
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
