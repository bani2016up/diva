//! Topology-preserving state-variable filter. The plot and the sample
//! processor use the same cutoff pre-warp, damping and output taps.

use super::{EffectValues, Frame, mix};
use diva_domain::Param;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Response {
    #[default]
    LowPass,
    HighPass,
    BandPass,
    Notch,
}

impl Response {
    fn from_index(index: u8) -> Self {
        match index {
            1 => Self::HighPass,
            2 => Self::BandPass,
            3 => Self::Notch,
            _ => Self::LowPass,
        }
    }

    fn tap(self, input: f64, low: f64, band: f64) -> f64 {
        match self {
            Self::LowPass => low,
            Self::HighPass => input - low - band,
            Self::BandPass => band,
            Self::Notch => input - band,
        }
    }
}

/// Frozen small-signal response of Auto Filter. Dry/Wet includes phase
/// cancellation. Drive has unity gain at zero signal level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoFilterResponse {
    shape: Response,
    steep: bool,
    cutoff: f64,
    resonance: f64,
    blend: f64,
}

impl AutoFilterResponse {
    pub fn from_controls(value: impl Fn(Param) -> f64) -> Self {
        Self {
            shape: Response::from_index(value(Param::AutoFilterResponse) as u8),
            steep: value(Param::AutoFilterSlope) == 1.,
            cutoff: value(Param::AutoFilterCutoff),
            resonance: value(Param::AutoFilterResonance),
            blend: value(Param::AutoFilterBlend),
        }
    }

    /// The upper bound accounts for lower-rate preview and audio streams.
    pub fn limit_cutoff(rate: u32, hz: f64) -> f64 {
        let spec = Param::AutoFilterCutoff.spec();
        hz.clamp(spec.min, spec.max).min(0.45 * f64::from(rate))
    }

    pub fn cutoff_hz(self) -> f64 {
        self.cutoff
    }

    fn damping(self) -> [f64; 2] {
        let q = FRAC_1_SQRT_2 + (8. - FRAC_1_SQRT_2) * (self.resonance / 100.).powi(2);
        [1. / q, 1. / FRAC_1_SQRT_2]
    }

    fn warp(rate: u32, hz: f64) -> f64 {
        (PI * hz / f64::from(rate)).tan()
    }

    pub fn magnitude_db(self, rate: u32, frequency: f64) -> f64 {
        let cutoff = Self::limit_cutoff(rate, self.cutoff);
        let hz = frequency.clamp(0., 0.5 * f64::from(rate));
        let ratio = Self::warp(rate, hz) / Self::warp(rate, cutoff);
        let [first, second] = self.damping();
        let response = |damping| {
            let square = ratio * ratio;
            let [a, b] = [1. - square, damping * ratio];
            let [x, y] = match self.shape {
                Response::LowPass => [1., 0.],
                Response::HighPass => [-square, 0.],
                Response::BandPass => [0., b],
                Response::Notch => [a, 0.],
            };
            let norm = a * a + b * b;
            [(x * a + y * b) / norm, (y * a - x * b) / norm]
        };
        let [a, b] = response(first);
        let [real, imag] = if self.steep {
            let [c, d] = response(second);
            [a * c - b * d, a * d + b * c]
        } else {
            [a, b]
        };
        let blend = self.blend / 100.;
        20. * (1. - blend + real * blend).hypot(imag * blend).log10()
    }

    // One coherent lock-free read. Cutoff is f32 and percentages keep two
    // decimal places, more precision than the response display can resolve.
    pub(crate) fn pack(self) -> u64 {
        u64::from((self.cutoff as f32).to_bits())
            | (((self.resonance * 100.).round() as u64) << 32)
            | (((self.blend * 100.).round() as u64) << 46)
            | ((self.shape as u64) << 60)
            | (u64::from(self.steep) << 62)
    }

    pub(crate) fn unpack(bits: u64) -> Option<Self> {
        (bits != 0).then(|| Self {
            cutoff: f64::from(f32::from_bits(bits as u32)),
            resonance: ((bits >> 32) & 0x3fff) as f64 / 100.,
            blend: ((bits >> 46) & 0x3fff) as f64 / 100.,
            shape: Response::from_index(((bits >> 60) & 3) as u8),
            steep: bits & (1 << 62) != 0,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Tuning {
    a1: f64,
    a2: f64,
    a3: f64,
    damping: f64,
}

impl Tuning {
    fn new(g: f64, damping: f64) -> Self {
        let a1 = 1. / (1. + g * (g + damping));
        let a2 = g * a1;
        Self {
            a1,
            a2,
            a3: g * a2,
            damping,
        }
    }

    fn step(self, state: &mut [f64; 2], input: f64, shape: Response) -> f64 {
        let [s1, s2] = *state;
        let residual = input - s2;
        let band = self.a1 * s1 + self.a2 * residual;
        let low = s2 + self.a2 * s1 + self.a3 * residual;
        *state = [2. * band - s1, 2. * low - s2].map(|x| {
            if x.abs() < 1e-24 { 0. } else { x }
        });
        shape.tap(input, low, self.damping * band)
    }
}

pub(super) struct Processor {
    rate: u32,
    slew: f64,
    state: [[[f64; 2]; 2]; 2],
    tuning: [Tuning; 2],
    response: Option<AutoFilterResponse>,
    drive: f64,
    saturation: f64,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            slew: -(-1. / (0.0007 * f64::from(rate))).exp_m1(),
            state: Default::default(),
            tuning: Default::default(),
            response: None,
            drive: 0.,
            saturation: 0.,
        }
    }

    pub fn latency(_rate: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.state = Default::default();
        self.response = None;
    }

    pub fn response(&self) -> Option<AutoFilterResponse> {
        self.response
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, keys: impl EffectValues) -> Frame {
        let mut response = AutoFilterResponse::from_controls(|key| keys.value(key));
        let cutoff = AutoFilterResponse::limit_cutoff(self.rate, response.cutoff);
        if let Some(previous) = self.response {
            let delta = cutoff - previous.cutoff;
            response.cutoff = if delta.abs() < 1e-6 {
                cutoff
            } else {
                previous.cutoff + self.slew * delta
            };
        } else {
            response.cutoff = cutoff;
        }
        if self.response.is_none_or(|previous| {
            response.cutoff != previous.cutoff || response.resonance != previous.resonance
        }) {
            let g = AutoFilterResponse::warp(self.rate, response.cutoff);
            self.tuning = response.damping().map(|damping| Tuning::new(g, damping));
        }
        self.response = Some(response);

        let drive = keys.value(Param::AutoFilterDrive);
        if drive != self.drive {
            self.drive = drive;
            self.saturation = (drive * std::f64::consts::LN_10 / 20.).exp_m1();
        }

        let wet = std::array::from_fn(|channel| {
            let x = f64::from(input[channel]);
            let driven = x / (1. + (self.saturation * x).powi(2)).sqrt();
            let [first, second] = &mut self.state[channel];
            let y = self.tuning[0].step(first, driven, response.shape);
            let z = self.tuning[1].step(second, y, response.shape);
            if response.steep { z as f32 } else { y as f32 }
        });
        mix(aligned, wet, (response.blend / 100.) as f32)
    }
}
