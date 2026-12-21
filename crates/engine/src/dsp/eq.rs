use super::{EffectValues, Frame, RenderRate};
use diva_domain::Param;
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2, TAU};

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

// The bilinear transform uses k = tan(pi * hz / rate). Reuse sin and cos
// from the existing shelf coefficients.
fn shelf_tuning(rate: f64, hz: f64) -> (f64, f64, f64) {
    let (s, c) = (TAU * hz / rate).sin_cos();
    (s, c, s / (1. + c))
}

#[derive(Default)]
struct Shelf {
    filter: Biquad,
    hz: f64,
    db: f64,
    warp: f64,
    scale: f64,
}

impl Shelf {
    // At a fixed gain, the two frequency-independent state coordinates are
    // D(k) * (z0 - z1) and D(k) * (z0 + z1) / k for the normalized denominator D.
    // Carry them across tuning changes instead of stretching a fast transient
    // over the new, potentially much longer, filter period.
    fn retune(&mut self, warp: f64, scale: f64) {
        if self.warp != 0. && (self.warp != warp || self.scale != scale) {
            let ratio = warp / self.warp;
            let factor = 0.5 * self.scale / scale;
            for state in &mut self.filter.memory {
                let [z0, z1] = *state;
                let difference = factor * (z0 - z1);
                let sum = factor * ratio * (z0 + z1);
                *state = [sum + difference, sum - difference];
            }
        }
        self.warp = warp;
        self.scale = scale;
    }

    fn process(&mut self, frame: Frame, rate: f64, reference_warp: f64, hz: f64, db: f64) -> Frame {
        if self.hz != hz || self.db != db {
            self.hz = hz;
            self.db = db;
            let (s, c, warp) = shelf_tuning(rate, hz);
            let a = 10f64.powf(db / 40.);
            let root = a.sqrt();
            let t = 2. * root * s * FRAC_1_SQRT_2;
            let denominator = |k| 1. + k * (SQRT_2 * root + a * k);
            // Normalize to the original 5 kHz tuning at each gain. Its scale
            // stays exactly one, preserving existing gain automation.
            self.retune(warp, denominator(warp) / denominator(reference_warp));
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
    reference_warp: f64,
    main_scale: f64,
    max_hz: f64,
    cut: Biquad,
    // The main shelf always occupies the first slot, followed by the ordered bands.
    shelves: Box<[Shelf]>,
    previous_cut: f64,
}

impl Eq {
    pub fn new(output: RenderRate, bands: usize) -> Self {
        let rate = f64::from(output.hz());
        let spec = Param::ShelfFrequency.spec();
        let reference_hz = spec.default.min(rate * 0.25);
        let (main_scale, max_hz) = match output {
            RenderRate::Preview => (1., rate * 0.25),
            RenderRate::Audio(_) => {
                // Below 20 kHz, preserve both 20 Hz and the old main shelf's
                // quarter-rate tuning at its 5 kHz default. Use one continuous
                // mapping for the dial and its curve. Extra bands use actual Hz.
                let scale = (reference_hz - spec.min) / (spec.default - spec.min);
                // Keep the bilinear transform away from its pole at Nyquist.
                (scale, (rate - 1.) * 0.5)
            }
        };
        Self {
            rate,
            reference_warp: shelf_tuning(rate, reference_hz).2,
            main_scale,
            max_hz,
            cut: Biquad::default(),
            shelves: (0..=bands).map(|_| Shelf::default()).collect(),
            previous_cut: f64::NAN,
        }
    }
    pub fn reset(&mut self) {
        self.cut.memory = [[0.; 2]; 2];
        for shelf in &mut self.shelves {
            shelf.filter.memory = [[0.; 2]; 2];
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
        let mut hz = controls.value(Param::ShelfFrequency);
        if self.main_scale != 1. {
            const DEFAULT: f64 = Param::ShelfFrequency.spec().default;
            hz = self.rate * 0.25 + (hz - DEFAULT) * self.main_scale;
        }
        let mut output = self.shelves[0].process(
            self.cut.process(frame),
            self.rate,
            self.reference_warp,
            hz.min(self.max_hz),
            controls.value(Param::HighShelf),
        );
        for (i, band) in self.shelves[1..].iter_mut().enumerate() {
            output = band.process(
                output,
                self.rate,
                self.reference_warp,
                controls.band(i, Param::Frequency).min(self.max_hz),
                controls.band(i, Param::Gain),
            );
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retuning_a_settled_shelf_preserves_the_dc_level_in_both_channels() {
        let reference_warp = shelf_tuning(48_000., 5000.).2;
        for gain in [-9., 9.] {
            let mut shelf = Shelf::default();
            let input = [0.25, -0.75];
            for _ in 0..512 {
                shelf.process(input, 48_000., reference_warp, 5000., gain);
            }
            for hz in [20., 10000., 1000., 20., 5000.] {
                assert_eq!(
                    shelf.process(input, 48_000., reference_warp, hz, gain),
                    input
                );
            }
        }
    }
}
