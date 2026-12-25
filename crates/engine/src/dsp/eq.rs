use super::{EffectValues, Frame, RenderRate};
mod filter;

use diva_domain::{EqShape, Id, Node, Param, Target};
use filter::{Design, Filter, Setting};
use std::f64::consts::{FRAC_1_SQRT_2, PI, SQRT_2, TAU};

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

#[derive(Clone, Copy)]
struct Tuning {
    rate: f64,
    reference_hz: f64,
    main_scale: f64,
    max_hz: f64,
}

impl Tuning {
    fn new(output: RenderRate) -> Self {
        let rate = f64::from(output.hz());
        let spec = Param::ShelfFrequency.spec();
        let reference_hz = spec.default.min(rate * 0.25);
        let (main_scale, max_hz) = match output {
            RenderRate::Preview => (1., rate * 0.25),
            RenderRate::Audio(_) => {
                // Preserve both 20 Hz and the old quarter-rate shelf tuning
                // at its 5 kHz default when running below 20 kHz.
                let scale = (reference_hz - spec.min) / (spec.default - spec.min);
                (scale, (rate - 1.) * 0.5)
            }
        };
        Self {
            rate,
            reference_hz,
            main_scale,
            max_hz,
        }
    }

    fn shelf_hz(self, hz: f64) -> f64 {
        let hz = if self.main_scale != 1. {
            const DEFAULT: f64 = Param::ShelfFrequency.spec().default;
            self.reference_hz + (hz - DEFAULT) * self.main_scale
        } else {
            hz
        };
        hz.min(self.max_hz)
    }

    fn band(self, value: impl Fn(Param) -> f64) -> Setting {
        Setting {
            shape: EqShape::from_value(value(Param::EqShape)).expect("validated EQ shape"),
            hz: value(Param::Frequency).min(self.max_hz),
            gain: value(Param::Gain),
            q: value(Param::EqQ),
            stages: value(Param::EqSlope) as usize + 1,
        }
    }
}

#[derive(Default)]
struct Band {
    filter: Filter,
    detector: Filter,
    legacy: Shelf,
    envelope: f64,
    movement: f64,
    active: bool,
    legacy_shape: bool,
    detecting: bool,
}

impl Band {
    fn process(
        &mut self,
        dry: Frame,
        input: Frame,
        controls: impl EffectValues,
        index: usize,
        eq: &Core,
    ) -> Frame {
        let value = |key| controls.band(index, key);
        if value(Param::Bypass) == 1. {
            if self.active {
                *self = Self::default();
            }
            return input;
        }
        self.active = true;
        let mut setting = eq.tuning.band(value);
        let range = if setting.shape.has_gain() {
            value(Param::EqRange)
        } else {
            0.
        };
        let listening = controls.listening_to_band(Some(index));
        if listening || range != 0. {
            let isolated = self.detector.process(
                dry,
                Setting {
                    gain: 0.,
                    ..setting
                },
                eq.tuning.rate,
                true,
            );
            if listening {
                controls.monitor(isolated);
            }
            if range != 0. {
                let peak = f64::from(isolated[0].abs().max(isolated[1].abs()));
                let coefficient = if peak >= self.envelope {
                    eq.attack
                } else {
                    eq.recovery
                };
                self.envelope += coefficient * (peak - self.envelope);
                let above =
                    20. * self.envelope.max(f64::MIN_POSITIVE).log10() - value(Param::EqThreshold);
                self.movement = range * (above / 12.).clamp(0., 1.);
                setting.gain += self.movement;
            } else {
                self.envelope = 0.;
                self.movement = 0.;
            }
            self.detecting = true;
        } else if self.detecting {
            self.detector = Filter::default();
            self.envelope = 0.;
            self.movement = 0.;
            self.detecting = false;
        }
        let legacy =
            setting.shape == EqShape::HighShelf && setting.q == FRAC_1_SQRT_2 && range == 0.;
        if legacy != self.legacy_shape {
            self.filter = Filter::default();
            self.legacy = Shelf::default();
            self.legacy_shape = legacy;
        }
        if legacy {
            self.legacy.process(
                input,
                eq.tuning.rate,
                eq.reference_warp,
                setting.hz,
                setting.gain,
            )
        } else {
            self.filter.process(input, setting, eq.tuning.rate, false)
        }
    }
}

/// Storage and stable-ID mapping prepared before a block-boundary score swap.
pub(crate) struct EqChange {
    previous_slots: Box<[Option<usize>]>,
    bands: Box<[Band]>,
}

impl EqChange {
    pub fn prepare(before: &Node, after: &Node) -> Option<Self> {
        if before
            .bands
            .iter()
            .map(|band| band.id)
            .eq(after.bands.iter().map(|band| band.id))
        {
            return None;
        }
        let slots: std::collections::BTreeMap<_, _> = before
            .bands
            .iter()
            .enumerate()
            .map(|(index, band)| (band.id, index))
            .collect();
        Some(Self {
            previous_slots: after
                .bands
                .iter()
                .map(|band| slots.get(&band.id).copied())
                .collect(),
            bands: std::iter::repeat_with(Band::default)
                .take(after.bands.len())
                .collect(),
        })
    }
}

pub(super) struct Eq {
    core: Core,
    bands: Box<[Band]>,
}

struct Core {
    tuning: Tuning,
    reference_warp: f64,
    cut: Biquad,
    shelf: Shelf,
    previous_cut: f64,
    attack: f64,
    recovery: f64,
}

impl Eq {
    pub fn new(output: RenderRate, bands: usize) -> Self {
        let tuning = Tuning::new(output);
        let speed = |seconds: f64| 1. - (-1. / (tuning.rate * seconds)).exp();
        Self {
            core: Core {
                tuning,
                reference_warp: shelf_tuning(tuning.rate, tuning.reference_hz).2,
                cut: Biquad::default(),
                shelf: Shelf::default(),
                previous_cut: f64::NAN,
                attack: speed(0.004),
                recovery: speed(0.140),
            },
            bands: std::iter::repeat_with(Band::default).take(bands).collect(),
        }
    }

    pub fn update(&mut self, change: &mut EqChange) {
        for (next, previous) in change.bands.iter_mut().zip(&change.previous_slots) {
            if let Some(previous) = previous {
                std::mem::swap(next, &mut self.bands[*previous]);
            }
        }
        std::mem::swap(&mut self.bands, &mut change.bands);
    }

    pub fn movement(&self, index: usize) -> f64 {
        self.bands[index].movement
    }

    pub fn reset(&mut self) {
        self.core.cut.memory = [[0.; 2]; 2];
        self.core.shelf.filter.memory = [[0.; 2]; 2];
        self.bands.fill_with(Band::default);
    }

    pub fn process(&mut self, frame: Frame, controls: impl EffectValues) -> Frame {
        let eq = &mut self.core;
        let cut = controls.value(Param::LowCut);
        let after_cut = if controls.value(Param::EqCutBypass) == 1. {
            eq.cut.memory = [[0.; 2]; 2];
            frame
        } else {
            if eq.previous_cut != cut {
                eq.previous_cut = cut;
                let (s, c) = (TAU * cut / eq.tuning.rate).sin_cos();
                let alpha = s * FRAC_1_SQRT_2;
                let k = (1. + c) / 2.;
                eq.cut
                    .set([k, -2. * k, k], [1. + alpha, -2. * c, 1. - alpha]);
            }
            eq.cut.process(frame)
        };
        let mut output = if controls.value(Param::EqShelfBypass) == 1. {
            eq.shelf.filter.memory = [[0.; 2]; 2];
            after_cut
        } else {
            eq.shelf.process(
                after_cut,
                eq.tuning.rate,
                eq.reference_warp,
                eq.tuning.shelf_hz(controls.value(Param::ShelfFrequency)),
                controls.value(Param::HighShelf),
            )
        };
        for (index, band) in self.bands.iter_mut().enumerate() {
            output = band.process(frame, output, controls, index, eq);
        }
        output
    }
}

/// Transfer for the current EQ controls, excluding the signal spectrum.
pub struct EqResponse {
    rate: f64,
    fixed: Vec<Design>,
    bands: Vec<(Id, Design)>,
}

impl EqResponse {
    /// `movement` is the latest detector gain change in dB for each band.
    pub fn new(
        node: &Node,
        rate: u32,
        value: impl Fn(Target) -> f64,
        movement: impl Fn(Id) -> f64,
    ) -> Self {
        let tuning = Tuning::new(RenderRate::Audio(rate));
        let key = |param| value(Target::Node(node.id, param));
        let mut response = Self {
            rate: tuning.rate,
            fixed: Vec::new(),
            bands: Vec::new(),
        };
        if key(Param::Bypass) == 1. {
            return response;
        }
        if key(Param::EqCutBypass) != 1. {
            response.fixed.push(
                Setting::fixed(EqShape::LowCut, key(Param::LowCut), 0.).response(tuning.rate),
            );
        }
        if key(Param::EqShelfBypass) != 1. {
            response.fixed.push(
                Setting::fixed(
                    EqShape::HighShelf,
                    tuning.shelf_hz(key(Param::ShelfFrequency)),
                    key(Param::HighShelf),
                )
                .response(tuning.rate),
            );
        }
        for band in &node.bands {
            let value = |param| value(Target::Band(node.id, band.id, param));
            if value(Param::Bypass) != 1. {
                let mut setting = tuning.band(value);
                if setting.shape.has_gain() && value(Param::EqRange) != 0. {
                    setting.gain += movement(band.id);
                }
                response
                    .bands
                    .push((band.id, setting.response(tuning.rate)));
            }
        }
        response
    }

    fn warp(&self, hz: f64) -> f64 {
        (PI * hz.clamp(0., (self.rate - 1.) * 0.5) / self.rate).tan()
    }

    pub fn gain_db(&self, hz: f64) -> f64 {
        let warp = self.warp(hz);
        let power = self
            .fixed
            .iter()
            .chain(self.bands.iter().map(|(_, design)| design))
            .map(|design| design.power(warp))
            .product::<f64>();
        10. * power.max(1e-30).log10()
    }

    pub fn band_gain_db(&self, band: Id, hz: f64) -> f64 {
        self.bands
            .iter()
            .find(|(id, _)| *id == band)
            .map_or(0., |(_, design)| {
                10. * design.power(self.warp(hz)).max(1e-30).log10()
            })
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
