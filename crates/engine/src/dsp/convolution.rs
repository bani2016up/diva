//! One independent convolution path per captured channel. All preparation and
//! retirement occur on the control side of the graph handoff.
mod partition;
mod resample;

use super::{DelayLine, EffectValues, Frame, mix};
use crate::{EngineError, decode_verified_recording};
use diva_domain::{Asset, ImpulseResponse, Param};
use partition::{Partitioned, Segment};
use rustfft::FftPlanner;
use std::path::Path;

pub(super) const LATENCY: usize = 128;
pub(crate) const BUDGET: usize = 128 * 1024 * 1024;
pub(crate) const STAGING_BUDGET: usize = 2 * BUDGET;

#[derive(Clone, Copy)]
pub(crate) struct Memory {
    pub graph: usize,
    pub staging: usize,
}
// A single captured region can be staged at the highest supported source rate.
const MAX_SOURCE_FRAMES: usize = 384_000 * ImpulseResponse::MAX_SECONDS as usize;

pub(crate) const MEMORY_LIMIT: &str = "Convolution memory exceeds 128 MiB at this output rate. Trim the responses or reduce the number of Convolution Reverb nodes.";

pub(crate) fn memory_cost(source_frames: u64, source_rate: u32, rate: u32) -> (usize, usize) {
    let count = (source_frames * u64::from(rate)).div_ceil(u64::from(source_rate)) as usize;
    let delay = (f64::from(rate) * Param::ConvolutionPreDelay.spec().max / 1000.).ceil() as usize;
    let bytes = Segment::all(count).map(Segment::bytes).sum::<usize>()
        + (count + delay) * size_of::<Frame>();
    (delay, bytes)
}

pub(super) struct Processor {
    response: Box<[Frame]>,
    partitions: Vec<Partitioned>,
    predelay: DelayLine<Frame>,
    low_cut: LowPass,
    high_cut: LowPass,
    rate: f64,
    memory: usize,
    audition_gain: f32,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        Self {
            response: Box::default(),
            partitions: Vec::new(),
            predelay: DelayLine::new(0),
            low_cut: LowPass::default(),
            high_cut: LowPass::default(),
            rate: rate.into(),
            memory: 0,
            audition_gain: 0.,
        }
    }

    pub fn latency(_: u32) -> usize {
        LATENCY
    }

    pub fn capture(
        rate: u32,
        binding: ImpulseResponse,
        asset: &Asset,
        path: &Path,
        limits: Memory,
    ) -> Result<Self, EngineError> {
        let fail = |reason: &str| EngineError::Patch {
            path: path.into(),
            reason: reason.into(),
        };
        let mut samples = Vec::new();
        let mut at = 0u64;
        // The resolver verifies the exact staged file before any DSP is built.
        // Retain only the selected source region, capped even if metadata is wrong.
        let info = decode_verified_recording(asset, path, |chunk| {
            let next = at + chunk.len() as u64;
            if samples.len() < MAX_SOURCE_FRAMES {
                let begin = binding.start.max(at);
                let end = binding.end.unwrap_or(next).min(next);
                if begin < end {
                    let count = ((end - begin) as usize).min(MAX_SOURCE_FRAMES - samples.len());
                    let start = (begin - at) as usize;
                    samples.extend_from_slice(&chunk[start..start + count]);
                }
            }
            at = next;
        })
        .map_err(|error| fail(&error.to_string()))?;
        let region = binding
            .region(info.frames, info.sample_rate)
            .map_err(fail)?;
        let count = region.end - region.start;
        if count != samples.len() as u64 {
            return Err(fail(
                "The impulse response source exceeds the preparation limit.",
            ));
        }
        let (delay, bytes) = memory_cost(count, info.sample_rate, rate);
        if bytes > limits.graph {
            return Err(fail(MEMORY_LIMIT));
        }
        if bytes > limits.staging {
            return Err(EngineError::ConvolutionStaging);
        }
        if binding.decay_db != 0. {
            let span = (samples.len() - 1).max(1) as f64;
            for (i, sample) in samples.iter_mut().enumerate() {
                let gain = binding.decay_gain(i as f64 / span);
                *sample = sample.map(|v| v * gain);
            }
        }
        let samples = resample::response(samples, info.sample_rate, rate);
        let absolute_peak = samples
            .iter()
            .flatten()
            .map(|sample| sample.abs())
            .fold(0., f32::max);
        if !samples.iter().flatten().all(|sample| sample.is_finite()) {
            return Err(fail(
                "The prepared impulse response contains nonfinite audio.",
            ));
        }
        let mut planner = FftPlanner::new();
        let mut partitions = Vec::new();
        for segment in Segment::all(samples.len()) {
            let partitioned = Partitioned::new(segment, &samples, &mut planner);
            if !partitioned.is_finite() {
                return Err(fail(
                    "The response level exceeds the convolution transform range.",
                ));
            }
            partitions.push(partitioned);
        }
        Ok(Self {
            response: samples.into_boxed_slice(),
            partitions,
            predelay: DelayLine::new(delay),
            low_cut: LowPass::default(),
            high_cut: LowPass::default(),
            rate: rate.into(),
            memory: bytes,
            audition_gain: if absolute_peak > 0. {
                0.5 / absolute_peak.max(0.5)
            } else {
                1.
            },
        })
    }

    pub fn memory(&self) -> usize {
        self.memory
    }

    pub fn audition(&self, start: usize, out: &mut [Frame]) -> (usize, bool) {
        let Some(samples) = self.response.get(start..) else {
            return (0, true);
        };
        let count = out.len().min(samples.len());
        for (frame, sample) in out[..count].iter_mut().zip(samples) {
            *frame = sample.map(|v| v * self.audition_gain);
        }
        (count, count == samples.len())
    }

    pub fn tail(&self, delay_ms: f64) -> usize {
        let delay = (self.rate * delay_ms / 1000.).ceil() as usize;
        self.response.len().saturating_sub(1) + delay.min(self.predelay.len())
    }

    pub fn has_response(&self) -> bool {
        !self.response.is_empty()
    }

    pub fn reset(&mut self) {
        for tier in &mut self.partitions {
            tier.reset();
        }
        self.predelay.reset();
        self.low_cut.reset();
        self.high_cut.reset();
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        if !self.has_response() {
            return aligned;
        }
        let mut wet = [0.; 2];
        for tier in &mut self.partitions {
            for (value, part) in wet.iter_mut().zip(tier.process(input)) {
                *value += part;
            }
        }
        // Time-invariant pre-delay commutes with convolution. Apply the tap to
        // the wet output to align predelay automation to the audible timeline.
        let delay = self.rate * controls.value(Param::ConvolutionPreDelay) / 1000.;
        let first = (delay.floor() as usize).min(self.predelay.len());
        let next = (first + 1).min(self.predelay.len());
        let tap = |frames| {
            if frames == 0 {
                wet
            } else {
                self.predelay.tap(frames)
            }
        };
        let mut delayed_wet = tap(first);
        let fraction = (delay - first as f64) as f32;
        for (value, delayed) in delayed_wet.iter_mut().zip(tap(next)) {
            *value += fraction * (delayed - *value);
        }
        self.predelay.push(wet);
        let mut wet = delayed_wet;
        let low_cut = controls.value(Param::ConvolutionLowCut);
        if low_cut > 0. {
            let lows = self.low_cut.process(wet, low_cut, self.rate);
            for (wet, low) in wet.iter_mut().zip(lows) {
                *wet -= low;
            }
        } else {
            self.low_cut.reset();
        }
        let high_cut = controls.value(Param::ConvolutionHighCut);
        if high_cut > 0. {
            wet = self.high_cut.process(wet, high_cut, self.rate);
        } else {
            self.high_cut.reset();
        }
        let gain = controls.gain(Param::ConvolutionGain);
        let amount = (controls.value(Param::ConvolutionMix) / 100.) as f32;
        mix(aligned, wet.map(|sample| sample * gain), amount)
    }
}

#[derive(Default)]
struct LowPass {
    cutoff: f64,
    coeff: f32,
    state: Frame,
}

impl LowPass {
    fn reset(&mut self) {
        self.state = [0.; 2];
    }

    fn process(&mut self, input: Frame, cutoff: f64, rate: f64) -> Frame {
        if cutoff != self.cutoff {
            let omega = std::f64::consts::TAU * cutoff.min(rate * 0.49) / rate;
            self.cutoff = cutoff;
            self.coeff = (-(-omega).exp_m1()) as f32;
        }
        for (state, input) in self.state.iter_mut().zip(input) {
            *state += self.coeff * (input - *state);
            // Subnormal filter state can otherwise dominate a silent tail.
            if state.abs() < 1e-20 {
                *state = 0.;
            }
        }
        self.state
    }
}
