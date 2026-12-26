//! Stereo phase-locked spectral transposition. The analysis and synthesis hops
//! are identical. Overlap-add produces one output frame per input frame.
use super::{EffectValues, Frame, mix};
use diva_domain::PitchParameters;
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::{
    f32::consts::{PI, TAU},
    sync::Arc,
};

const OVERLAP: usize = 4;
const QUIET: f32 = 0.0001;

pub fn pitch_shifter_latency(rate: u32) -> usize {
    (rate as usize / 24).max(64).next_power_of_two()
}

fn hann(size: usize) -> Vec<f32> {
    (0..size)
        .map(|n| 0.5 - 0.5 * (TAU * n as f32 / size as f32).cos())
        .collect()
}

fn principal(phase: f32) -> f32 {
    (phase + PI).rem_euclid(TAU) - PI
}

/// Estimate the spectral envelope from linked stereo power. Two moving
/// averages form a triangular window and smooth across successive harmonics.
struct Envelope {
    radius: usize,
    first: Vec<f32>,
    power: Vec<f32>,
    prefix: Vec<f64>,
}

impl Envelope {
    fn new(bins: usize, resolution: f32) -> Self {
        Self {
            radius: (145. / resolution).round().max(1.) as usize,
            first: vec![0.; bins],
            power: vec![0.; bins],
            prefix: vec![0.; bins + 1],
        }
    }

    fn smooth(input: &[f32], output: &mut [f32], prefix: &mut [f64], radius: usize) {
        for (i, &v) in input.iter().enumerate() {
            prefix[i + 1] = prefix[i] + f64::from(v);
        }
        let len = output.len();
        for (i, out) in output.iter_mut().enumerate() {
            let from = i.saturating_sub(radius);
            let to = (i + radius + 1).min(len);
            *out = ((prefix[to] - prefix[from]) / (to - from) as f64) as f32;
        }
    }

    fn measure(&mut self, input: &[f32]) {
        Self::smooth(input, &mut self.first, &mut self.prefix, self.radius);
        Self::smooth(&self.first, &mut self.power, &mut self.prefix, self.radius);
    }

    fn correction(&self, source: usize, destination: f32, floor: f32) -> f32 {
        let below = destination as usize;
        let frac = destination - below as f32;
        let above = (below + 1).min(self.power.len() - 1);
        let target = self.power[below] * (1. - frac) + self.power[above] * frac;
        ((target + floor) / (self.power[source] + floor))
            .sqrt()
            .clamp(0.126, 7.94)
    }
}

/// A short linked attack blend prevents pre-echo from silence and keeps the
/// first part of an exposed attack at its original time.
struct Onset {
    gap: usize,
    quiet_for: usize,
    fade: usize,
    age: usize,
}

impl Onset {
    fn new(size: usize, rate: u32) -> Self {
        Self {
            gap: size / OVERLAP,
            quiet_for: size / OVERLAP,
            fade: (rate as usize / 160).max(1),
            age: 0,
        }
    }

    fn reset(&mut self) {
        self.quiet_for = self.gap;
        self.age = 0;
    }

    fn wet_gain(&mut self, aligned: Frame) -> f32 {
        if aligned[0].abs().max(aligned[1].abs()) >= QUIET {
            self.quiet_for = 0;
        } else {
            self.quiet_for = (self.quiet_for + 1).min(self.gap);
        }
        if self.quiet_for == self.gap {
            self.age = 0;
            return 0.;
        }
        let wet = self.age as f32 / self.fade as f32;
        self.age = (self.age + 1).min(self.fade);
        wet
    }
}

pub(super) struct Processor {
    params: PitchParameters,
    input: Vec<Frame>,
    output: Vec<Frame>,
    cursor: usize,
    hop: usize,
    hop_semitones: f64,
    shifted_tail: usize,
    analysis_window: Vec<f32>,
    synthesis_window: Vec<f32>,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    analysis: [Vec<Complex32>; 2],
    synthesis: [Vec<Complex32>; 2],
    scratch: Vec<Complex32>,
    previous: Vec<[Complex32; 2]>,
    power: Vec<f32>,
    peaks: Vec<usize>,
    prior_shift: Vec<f32>,
    next_shift: Vec<f32>,
    envelope: Option<Envelope>,
    onset: Onset,
}

impl Processor {
    pub fn new(params: PitchParameters, rate: u32) -> Self {
        let latency = pitch_shifter_latency(rate);
        let size = latency * 2;
        let hop = latency / OVERLAP;
        let bins = size / 2 + 1;
        let analysis_window = hann(size);

        // A wider analysis separates neighboring notes. Synthesize only
        // its later half so the overlap-add delay remains one half window.
        let mut synthesis_window = hann(latency);
        let mut normalization = vec![0.; hop];
        for (i, &weight) in synthesis_window.iter().enumerate() {
            normalization[i % hop] += weight * analysis_window[latency + i];
        }
        for (i, weight) in synthesis_window.iter_mut().enumerate() {
            *weight /= normalization[i % hop];
        }
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(size);
        let inverse = planner.plan_fft_inverse(size);
        let scratch_size = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        Self {
            params,
            input: vec![[0.; 2]; size],
            output: vec![[0.; 2]; size],
            cursor: 0,
            hop,
            hop_semitones: 0.,
            shifted_tail: 0,
            analysis_window,
            synthesis_window,
            forward,
            inverse,
            analysis: [(); 2].map(|_| vec![Complex32::ZERO; size]),
            synthesis: [(); 2].map(|_| vec![Complex32::ZERO; size]),
            scratch: vec![Complex32::ZERO; scratch_size],
            previous: vec![[Complex32::ZERO; 2]; bins],
            power: vec![0.; bins],
            peaks: Vec::with_capacity(bins),
            prior_shift: vec![f32::NAN; bins],
            next_shift: vec![f32::NAN; bins],
            envelope: params
                .formants
                .map(|_| Envelope::new(bins, rate as f32 / size as f32)),
            onset: Onset::new(latency, rate),
        }
    }

    pub fn reset(&mut self) {
        self.input.fill([0.; 2]);
        self.output.fill([0.; 2]);
        self.clear_phases();
        self.cursor = 0;
        self.hop_semitones = 0.;
        self.shifted_tail = 0;
        self.onset.reset();
    }

    fn clear_phases(&mut self) {
        self.previous.fill([Complex32::ZERO; 2]);
        self.prior_shift.fill(f32::NAN);
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        let index = self.cursor;
        self.input[index] = input;
        let wet = std::mem::take(&mut self.output[index]);
        let contains_shift = self.shifted_tail > 0;
        self.shifted_tail = self.shifted_tail.saturating_sub(1);
        self.hop_semitones +=
            controls.value(self.params.semitones) + 0.01 * controls.value(self.params.cents);
        self.cursor = (index + 1) & (self.input.len() - 1);
        if self.cursor.is_multiple_of(self.hop) {
            let semitones = std::mem::take(&mut self.hop_semitones) / self.hop as f64;
            let preserve = self
                .params
                .formants
                .is_some_and(|p| controls.value(p) == 1.);
            self.synthesize(semitones, preserve);
        }
        let attack = self.onset.wet_gain(aligned);
        if contains_shift {
            mix(
                aligned,
                wet,
                attack * (controls.value(self.params.wet) as f32 / 100.),
            )
        } else {
            aligned
        }
    }

    fn synthesize(&mut self, semitones: f64, preserve: bool) {
        let size = self.input.len();
        let mask = size - 1;
        let latency = self.synthesis_window.len();
        if semitones == 0. {
            for (i, &window) in self.synthesis_window.iter().enumerate() {
                let at = (self.cursor + i) & mask;
                let source = (at + latency) & mask;
                let weight = window * self.analysis_window[latency + i];
                for channel in 0..2 {
                    self.output[at][channel] += weight * self.input[source][channel];
                }
            }
            self.clear_phases();
            return;
        }

        for channel in 0..2 {
            for (i, &window) in self.analysis_window.iter().enumerate() {
                let at = (self.cursor + i) & mask;
                self.analysis[channel][i] = Complex32::new(self.input[at][channel] * window, 0.);
            }
            self.forward
                .process_with_scratch(&mut self.analysis[channel], &mut self.scratch);
            self.synthesis[channel].fill(Complex32::ZERO);
        }
        let mut loudest: f32 = 0.;
        for (i, power) in self.power.iter_mut().enumerate() {
            *power = self.analysis[0][i].norm_sqr() + self.analysis[1][i].norm_sqr();
            loudest = loudest.max(*power);
        }

        let last = size / 2;
        let floor = loudest * 1e-8 + f32::MIN_POSITIVE;
        self.peaks.clear();
        for (i, &power) in self.power.iter().enumerate() {
            let lower = i.checked_sub(1).map_or(0., |j| self.power[j]);
            let higher = self.power.get(i + 1).copied().unwrap_or_default();
            if power > floor && power > lower && power >= higher {
                self.peaks.push(i);
            }
        }
        // Sparse spectra have no reliable vowel envelope. Leave isolated
        // tones alone even when vocal preservation is selected.
        let preserve = preserve
            && self
                .peaks
                .iter()
                .filter(|&&peak| self.power[peak] > loudest * 0.0004)
                .take(4)
                .count()
                == 4;
        let mut envelope = self.envelope.as_mut().filter(|_| preserve);
        if let Some(envelope) = envelope.as_mut() {
            envelope.measure(&self.power);
        }

        self.next_shift.fill(f32::NAN);
        let ratio = 2_f64.powf(semitones / 12.) as f32;
        let mut from = 0;
        let step = TAU * self.hop as f32 / size as f32;
        for (index, &peak) in self.peaks.iter().enumerate() {
            let end = self
                .peaks
                .get(index + 1)
                .map_or(last + 1, |next| (peak + next) / 2 + 1);
            // Estimate one instantaneous frequency from both channels. The
            // conjugate products keep polarity and stereo phase out of the estimate.
            let [left, right] = self.previous[peak];
            let across_hops =
                self.analysis[0][peak] * left.conj() + self.analysis[1][peak] * right.conj();
            let expected = peak as f32 * step;
            let actual = if across_hops.norm_sqr() > floor * floor {
                expected + principal(across_hops.arg() - expected)
            } else {
                expected
            };
            let offset = (ratio - 1.) * (actual / step).max(0.);
            let previous = [peak, peak.saturating_sub(1), (peak + 1).min(last)]
                .into_iter()
                .map(|bin| self.prior_shift[bin])
                .find(|phase| phase.is_finite());
            // Only the difference between source and destination frequency
            // needs to accumulate. The source spectrum carries its own phase.
            let shift = previous.map_or(0., |previous| principal(previous + (ratio - 1.) * actual));
            self.next_shift[peak] = shift;
            let rotate = Complex32::cis(shift);
            if peak as f32 + offset <= last as f32 {
                for bin in from..end {
                    let destination = bin as f32 + offset;
                    if !(0. ..=last as f32).contains(&destination) {
                        continue;
                    }
                    let lower = destination as usize;
                    let fraction = destination - lower as f32;
                    let gain = envelope.as_deref().map_or(1., |envelope| {
                        envelope.correction(bin, destination, loudest * 1e-6 + floor)
                    });
                    for channel in 0..2 {
                        // Centering the DFT makes neighboring bins comparable
                        // before fractional redistribution. Undo it at synthesis.
                        let source = if bin.is_multiple_of(2) { gain } else { -gain };
                        let value = self.analysis[channel][bin] * rotate * source;
                        self.synthesis[channel][lower] += value * (1. - fraction);
                        if lower < last {
                            self.synthesis[channel][lower + 1] += value * fraction;
                        }
                    }
                }
            }
            from = end;
        }
        std::mem::swap(&mut self.prior_shift, &mut self.next_shift);
        for (i, value) in self.previous.iter_mut().enumerate() {
            *value = [self.analysis[0][i], self.analysis[1][i]];
        }

        for channel in 0..2 {
            let spectrum = &mut self.synthesis[channel];
            spectrum[0].im = 0.;
            spectrum[last].im = 0.;
            for bin in 1..last {
                if !bin.is_multiple_of(2) {
                    spectrum[bin] = -spectrum[bin];
                }
                spectrum[size - bin] = spectrum[bin].conj();
            }
            self.inverse
                .process_with_scratch(spectrum, &mut self.scratch);
            let scale = 1. / size as f32;
            for (i, &window) in self.synthesis_window.iter().enumerate() {
                let at = (self.cursor + i) & mask;
                self.output[at][channel] += spectrum[latency + i].re * (scale * window);
            }
        }
        self.shifted_tail = latency;
    }
}
