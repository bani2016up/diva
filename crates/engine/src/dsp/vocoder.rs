//! A causal logarithmic filter bank. The modulator controls gains only.
use super::{EffectValues, Frame, mix};
use diva_domain::Param;
use std::f32::consts::{PI, TAU};

pub(crate) const MAX_BANDS: usize = 24;
const BAND_COUNTS: [usize; 4] = [8, 12, 16, MAX_BANDS];
const MIN_SIGNAL: f32 = 1e-20;
const NOISE_SEED: u32 = 0x6a09_e667;
// Filter settings track continuous automation on a fixed sample grid.
const COEFFICIENT_PERIOD: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VocoderReading {
    pub(crate) count: usize,
    pub(crate) levels: [f32; MAX_BANDS],
}

impl VocoderReading {
    /// Linear peak envelopes in order of increasing frequency.
    pub fn bands(&self) -> &[f32] {
        &self.levels[..self.count]
    }
}

#[derive(Clone, Copy, Default)]
struct Coefficients {
    g: f32,
    damping: f32,
    scale: f32,
}

impl Coefficients {
    fn new(hz: f32, damping: f32, rate: f32) -> Self {
        let g = (PI * hz / rate).tan();
        Self {
            g,
            damping,
            scale: 1. / (1. + g * (g + damping)),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Bandpass {
    band_state: f32,
    low_state: f32,
}

impl Bandpass {
    fn filter(&mut self, input: f32, p: Coefficients) -> f32 {
        let band = (self.band_state + p.g * (input - self.low_state)) * p.scale;
        let low = self.low_state + p.g * band;
        let flush = |value: f32| if value.abs() < MIN_SIGNAL { 0. } else { value };
        self.band_state = flush(2. * band - self.band_state);
        self.low_state = flush(2. * low - self.low_state);
        p.damping * band
    }
}

#[derive(Clone, Copy, Default)]
struct Band {
    coefficients: Coefficients,
    analysis: [Bandpass; 2],
    synthesis: [Bandpass; 2],
    envelope: f32,
}

#[derive(Default)]
struct Timing {
    milliseconds: f64,
    weight: f32,
}

impl Timing {
    fn update(&mut self, milliseconds: f64, rate: f32) -> f32 {
        if self.milliseconds != milliseconds {
            self.milliseconds = milliseconds;
            self.weight = -(-1000. / (rate * milliseconds as f32)).exp_m1();
        }
        self.weight
    }
}

struct Noise {
    random: u32,
    low: Frame,
    carrier: Frame,
    highpass: f32,
    follower: f32,
}

impl Noise {
    fn new(rate: f32) -> Self {
        Self {
            random: NOISE_SEED,
            low: [0.; 2],
            carrier: [0.; 2],
            highpass: -(-TAU * 2200. / rate).exp_m1(),
            follower: -(-1. / (0.008 * rate)).exp_m1(),
        }
    }

    fn detail(&mut self, carrier: Frame, amount: f32) -> Frame {
        for (envelope, sample) in self.carrier.iter_mut().zip(carrier) {
            *envelope += self.follower * (sample.abs() - *envelope);
            if *envelope < MIN_SIGNAL {
                *envelope = 0.;
            }
        }
        if amount == 0. || self.carrier == [0.; 2] {
            return [0.; 2];
        }
        std::array::from_fn(|channel| {
            // Fixed, decorrelated noise follows the carrier's channel balance.
            self.random ^= self.random << 13;
            self.random ^= self.random >> 17;
            self.random ^= self.random << 5;
            let white = (self.random as i32) as f32 / i32::MAX as f32;
            self.low[channel] += self.highpass * (white - self.low[channel]);
            amount * self.carrier[channel] * (white - self.low[channel])
        })
    }
}

pub(super) struct Processor {
    rate: f32,
    bands: [Band; MAX_BANDS],
    detail_weight: [f32; MAX_BANDS],
    count: usize,
    range: (f32, f32),
    spacing: f32,
    normalization: f32,
    until_update: usize,
    attack: Timing,
    release: Timing,
    noise: Noise,
    connected: bool,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let rate = rate as f32;
        Self {
            rate,
            bands: [Band::default(); MAX_BANDS],
            detail_weight: [0.; MAX_BANDS],
            count: 0,
            range: (0., 0.),
            spacing: 1.,
            normalization: 1.,
            until_update: 0,
            attack: Timing::default(),
            release: Timing::default(),
            noise: Noise::new(rate),
            connected: false,
        }
    }

    pub fn reset(&mut self) {
        self.bands.fill(Band::default());
        self.count = 0;
        self.until_update = 0;
        self.noise = Noise::new(self.rate);
        self.connected = false;
    }

    pub fn reading(&self) -> Option<VocoderReading> {
        self.connected.then(|| VocoderReading {
            count: self.count,
            levels: std::array::from_fn(|band| self.bands[band].envelope),
        })
    }

    fn tune(&mut self, count: usize, range: (f32, f32)) {
        let changes_count = self.count != count;
        if changes_count {
            self.count = count;
            self.bands.fill(Band::default());
        } else if self.range == range {
            return;
        }
        self.range = range;
        self.spacing = (range.1 / range.0).ln() / (count - 1) as f32;
        let ratio = (self.spacing * 0.5).exp();
        let width = ratio - ratio.recip();
        let damping = (1.2 * width).max(0.12);
        self.normalization = 2.8 * (width / damping);
        for (index, band) in self.bands[..count].iter_mut().enumerate() {
            let center = range.0 * (index as f32 * self.spacing).exp();
            band.coefficients = Coefficients::new(center, damping, self.rate);
            // Blend into consonant detail over the upper analysis bands.
            self.detail_weight[index] = ((center - 1500.) / 2200.).clamp(0., 1.);
        }
    }

    fn band_settings(&mut self, controls: impl EffectValues) {
        let count = BAND_COUNTS[controls.value(Param::VocoderBands) as usize];
        if self.until_update == 0 || count != self.count {
            let low = controls.value(Param::VocoderLow) as f32;
            let high = (controls.value(Param::VocoderHigh) as f32).min(self.rate * 0.44);
            self.tune(count, (low, high));
            self.until_update = COEFFICIENT_PERIOD;
        }
        self.until_update -= 1;
    }

    fn analyze(&mut self, modulator: Frame, attack: f32, release: f32) -> [f32; MAX_BANDS] {
        let mut envelopes = [0.; MAX_BANDS];
        for (band, envelope) in self.bands[..self.count].iter_mut().zip(&mut envelopes) {
            let [left, right] = &mut band.analysis;
            let detect = (left.filter(modulator[0], band.coefficients).abs()
                + right.filter(modulator[1], band.coefficients).abs())
                * 0.5;
            let weight = if detect > band.envelope {
                attack
            } else {
                release
            };
            band.envelope += weight * (detect - band.envelope);
            if band.envelope < MIN_SIGNAL {
                band.envelope = 0.;
            }
            *envelope = band.envelope;
        }
        envelopes
    }

    fn synthesize(&mut self, carrier: Frame, envelopes: &[f32], shift: f32) -> Frame {
        let mut wet = [0.; 2];
        let offset = shift * (std::f32::consts::LN_2 / (12. * self.spacing));
        let steps = offset.floor();
        let fraction = offset - steps;
        let steps = steps as isize;
        let envelope = |index: isize| envelopes.get(index as usize).copied().unwrap_or(0.);
        for (index, band) in self.bands[..self.count].iter_mut().enumerate() {
            let source = index as isize - steps;
            let gain = envelope(source) * (1. - fraction) + envelope(source - 1) * fraction;
            for (channel, sample) in wet.iter_mut().enumerate() {
                *sample +=
                    gain * band.synthesis[channel].filter(carrier[channel], band.coefficients);
            }
        }
        wet.map(|sample| sample * self.normalization)
    }

    pub fn process(
        &mut self,
        carrier: Frame,
        modulator: Option<Frame>,
        controls: impl EffectValues,
    ) -> Frame {
        let blend = controls.value(Param::VocoderMix) as f32 / 100.;
        let Some(modulator) = modulator else {
            if self.connected {
                self.reset();
            }
            return carrier.map(|sample| sample * (1. - blend));
        };
        self.connected = true;
        self.band_settings(controls);
        let attack = self
            .attack
            .update(controls.value(Param::VocoderAttack), self.rate);
        let release = self
            .release
            .update(controls.value(Param::VocoderRelease), self.rate);
        let envelopes = self.analyze(modulator, attack, release);
        let envelopes = &envelopes[..self.count];
        let shift = controls.value(Param::VocoderShift) as f32;
        let mut wet = self.synthesize(carrier, envelopes, shift);
        let upper = envelopes
            .iter()
            .zip(self.detail_weight)
            .map(|(&level, weight)| level * weight)
            .fold(0., f32::max);
        let lower = envelopes
            .iter()
            .zip(self.detail_weight)
            .map(|(&level, weight)| level * (1. - weight))
            .fold(0., f32::max);
        let consonant = 3. * (upper - 0.5 * lower).max(0.);
        let detail = consonant * controls.value(Param::VocoderUnvoiced) as f32 / 100.;
        for (sample, noise) in wet.iter_mut().zip(self.noise.detail(carrier, detail)) {
            *sample += noise;
        }
        let level = controls.gain(Param::VocoderLevel);
        mix(carrier, wet.map(|sample| sample * level), blend)
    }
}
