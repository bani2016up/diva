use super::{EffectValues, Frame, balance};
use crate::Layout;
use diva_domain::Param::{
    UtilityBalance, UtilityBassMono, UtilityChannel, UtilityCrossover, UtilityDc, UtilityGain,
    UtilityInvertLeft, UtilityInvertRight, UtilityMidSide, UtilityMode, UtilityMono, UtilityMute,
    UtilityWidth,
};
use std::f64::consts::{PI, SQRT_2};

/// One Butterworth section in topology-preserving state-variable form. Its
/// integrator state stays meaningful when the frequency changes every sample.
#[derive(Default)]
struct Section {
    first: f64,
    second: f64,
}

#[derive(Clone, Copy)]
struct CrossoverCoefficients {
    g: f64,
    a: f64,
}

impl CrossoverCoefficients {
    fn new(rate: f64, hz: f64) -> Self {
        let g = (PI * hz.min(0.45 * rate) / rate).tan();
        Self { g, a: (1. + g * (g + SQRT_2)).recip() }
    }
}

impl Section {
    fn bands(&mut self, input: f64, c: CrossoverCoefficients) -> (f64, f64) {
        let band = c.a * (self.first + c.g * (input - self.second));
        let low = self.second + c.g * band;
        self.first = 2. * band - self.first;
        self.second = 2. * low - self.second;
        (low, input - SQRT_2 * band - low)
    }
}

/// A pair of fourth-order Linkwitz–Riley bands. Their sum has flat magnitude.
/// Only the low band is summed to mono. Both channels keep the matched phase.
#[derive(Default)]
struct Crossover {
    first: Section,
    low: Section,
    high: Section,
}

impl Crossover {
    fn bands(&mut self, input: f32, c: CrossoverCoefficients) -> (f64, f64) {
        let (low, high) = self.first.bands(f64::from(input), c);
        (self.low.bands(low, c).0, self.high.bands(high, c).1)
    }
}

pub(super) struct Processor {
    rate: f64,
    cutoff: f64,
    coefficients: CrossoverCoefficients,
    bass: [Crossover; 2],
    bass_on: bool,
    dc_coeff: f64,
    dc: [f64; 2],
    dc_on: bool,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate);
        let cutoff = UtilityCrossover.spec().default;
        Self {
            rate,
            cutoff,
            coefficients: CrossoverCoefficients::new(rate, cutoff),
            bass: Default::default(),
            bass_on: false,
            dc_coeff: 1. - (-2. * PI * 5. / rate).exp(),
            dc: [0.; 2],
            dc_on: false,
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.bass = Default::default();
        self.bass_on = false;
        self.dc = [0.; 2];
        self.dc_on = false;
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let value = |key| controls.value(key);
        let routed = [
            if value(UtilityInvertLeft) == 1. { -input[0] } else { input[0] },
            if value(UtilityInvertRight) == 1. { -input[1] } else { input[1] },
        ];
        let channel = value(UtilityChannel) as usize;
        let stereo = channel == 0 || channel == 3;
        let mut frame = match channel {
            1 => [routed[0]; 2],
            2 => [routed[1]; 2],
            3 => [routed[1], routed[0]],
            _ => routed,
        };
        if stereo {
            frame = image(frame, controls);
        }

        let mut audition = None;
        let bass_on = stereo && value(UtilityBassMono) == 1.;
        if self.bass_on != bass_on {
            self.bass = Default::default();
            self.bass_on = bass_on;
        }
        if bass_on {
            let cutoff = value(UtilityCrossover);
            if cutoff != self.cutoff {
                self.cutoff = cutoff;
                self.coefficients = CrossoverCoefficients::new(self.rate, cutoff);
            }
            let [left, right] = &mut self.bass;
            let (lo_l, hi_l) = left.bands(frame[0], self.coefficients);
            let (lo_r, hi_r) = right.bands(frame[1], self.coefficients);
            let center = 0.5 * (lo_l + lo_r);
            frame = [(hi_l + center) as f32, (hi_r + center) as f32];
            if controls.listening_to_band(None) {
                audition = Some([center as f32; 2]);
            }
        }

        let dc_on = value(UtilityDc) == 1.;
        if self.dc_on != dc_on {
            self.dc = [0.; 2];
            self.dc_on = dc_on;
        }
        if dc_on {
            for (sample, mean) in frame.iter_mut().zip(&mut self.dc) {
                let residual = f64::from(*sample) - *mean;
                *mean += self.dc_coeff * residual;
                *sample = residual as f32;
            }
        }

        let gain = controls.gain(UtilityGain);
        let muted = value(UtilityMute) == 1.;
        let pan = value(UtilityBalance);
        let output = |input: Frame| {
            if muted || gain == 0. {
                return [0.; 2];
            }
            let balanced = match pan {
                -100. => [input[0], 0.],
                100. => [0., input[1]],
                _ => balance(input, Layout::Stereo, pan),
            };
            balanced.map(|v| v * gain)
        };
        if let Some(low) = audition {
            controls.monitor(output(low));
        }
        output(frame)
    }
}

fn image(frame: Frame, controls: impl EffectValues) -> Frame {
    if controls.value(UtilityMono) == 1. {
        let [l, r] = frame.map(f64::from);
        return [(0.5 * (l + r)) as f32; 2];
    }
    let (mid_gain, side_gain) = if controls.value(UtilityMode) == 0. {
        (1., controls.value(UtilityWidth) / 100.)
    } else {
        let balance = controls.value(UtilityMidSide) / 100.;
        (1. - balance.max(0.), 1. + balance.min(0.))
    };
    if mid_gain == 1. && side_gain == 1. {
        frame
    } else {
        let [l, r] = frame.map(f64::from);
        let mid = 0.5 * (l + r) * mid_gain;
        let side = 0.5 * (l - r) * side_gain;
        [(mid + side) as f32, (mid - side) as f32]
    }
}
