use super::{DelayLine, EffectValues, Frame, mix};
use diva_domain::{Param, frequency_shift_offsets};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};

fn filter_half_len(rate: u32) -> usize {
    // Stretch the filter with the sample rate to keep its edge transition
    // approximately constant in Hz.
    rate.div_ceil(94).next_multiple_of(2) as usize
}

fn block_len(rate: u32) -> usize {
    rate.div_ceil(188).next_power_of_two().max(64) as usize
}

/// Streaming overlap-save convolution with a linear-phase Hilbert FIR.
/// The completed block becomes readable on the next sample.
struct Quadrature {
    position: usize,
    input: Box<[Frame]>,
    output: Box<[Frame]>,
    kernel: Box<[Complex32]>,
    bins: Box<[Complex32]>,
    scratch: Box<[Complex32]>,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
}

impl Quadrature {
    fn new(rate: u32) -> Self {
        let half = filter_half_len(rate);
        let overlap = 2 * half;
        let block = block_len(rate);
        let fft_len = (overlap + block).next_power_of_two();
        let complex = || vec![Complex32::default(); fft_len].into_boxed_slice();
        let mut kernel = complex();
        for (tap, coefficient) in kernel[..=overlap].iter_mut().enumerate() {
            let n = tap as isize - half as isize;
            if n % 2 != 0 {
                let angle = PI * n as f64 / half as f64;
                let window = 0.42 + 0.5 * angle.cos() + 0.08 * (2. * angle).cos();
                // Normalize here because rustfft leaves the inverse unscaled.
                coefficient.re = (2. * window / (PI * n as f64 * fft_len as f64)) as f32;
            }
        }
        let mut planner = FftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(fft_len);
        let inverse = planner.plan_fft_inverse(fft_len);
        let scratch_len = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        let mut scratch = vec![Complex32::default(); scratch_len].into_boxed_slice();
        forward.process_with_scratch(&mut kernel, &mut scratch);
        Self {
            position: 0,
            input: vec![[0.; 2]; overlap + block].into_boxed_slice(),
            output: vec![[0.; 2]; block].into_boxed_slice(),
            kernel,
            bins: complex(),
            scratch,
            forward,
            inverse,
        }
    }

    fn reset(&mut self) {
        self.position = 0;
        self.input.fill([0.; 2]);
        self.output.fill([0.; 2]);
    }

    fn tick(&mut self, input: Frame) -> Frame {
        let block = self.output.len();
        let overlap = self.input.len() - block;
        let output = self.output[self.position];
        self.input[overlap + self.position] = input;
        self.position += 1;
        if self.position == block {
            for channel in 0..2 {
                for (value, frame) in self.bins.iter_mut().zip(self.input.iter()) {
                    *value = Complex32::new(frame[channel], 0.);
                }
                self.bins[self.input.len()..].fill(Complex32::default());
                self.forward
                    .process_with_scratch(&mut self.bins, &mut self.scratch);
                for (value, &coefficient) in self.bins.iter_mut().zip(self.kernel.iter()) {
                    *value *= coefficient;
                }
                self.inverse
                    .process_with_scratch(&mut self.bins, &mut self.scratch);
                for (frame, value) in self.output.iter_mut().zip(&self.bins[overlap..]) {
                    frame[channel] = value.re;
                }
            }
            self.input.copy_within(block.., 0);
            self.position = 0;
        }
        output
    }
}

#[derive(Clone, Copy, Default)]
struct Oscillator {
    phase: f64,
    neutral: f64,
}

impl Oscillator {
    fn weights(&mut self, hz: f64, seconds: f64) -> Frame {
        // Keep the oscillator continuous through signed sweeps. If an offset
        // settles at zero, restore the aligned waveform over five milliseconds.
        let step = 200. * seconds;
        if hz == 0. {
            self.neutral = (self.neutral + step).min(1.);
            if self.neutral == 1. {
                self.phase = 0.;
            }
        } else {
            self.neutral = (self.neutral - step).max(0.);
        }
        let (sin, cos) = self.phase.sin_cos();
        self.phase = (self.phase + TAU * hz * seconds).rem_euclid(TAU);
        mix([cos as f32, -sin as f32], [1., 0.], self.neutral as f32)
    }
}

pub(super) struct Processor {
    quadrature: Quadrature,
    feedback_delay: DelayLine<Frame>,
    last_wet: Frame,
    oscillators: [Oscillator; 2],
    stereo_neutral: f64,
    seconds: f64,
}

impl Processor {
    pub fn latency(rate: u32) -> usize {
        filter_half_len(rate) + block_len(rate)
    }

    pub fn new(rate: u32) -> Self {
        Self {
            quadrature: Quadrature::new(rate),
            feedback_delay: DelayLine::new(Self::latency(rate)),
            last_wet: [0.; 2],
            oscillators: [Oscillator::default(); 2],
            stereo_neutral: 0.,
            seconds: f64::from(rate).recip(),
        }
    }

    pub fn reset(&mut self) {
        self.quadrature.reset();
        self.feedback_delay.reset();
        self.last_wet = [0.; 2];
        self.oscillators = [Oscillator::default(); 2];
        self.stereo_neutral = 0.;
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, values: impl EffectValues) -> Frame {
        let spread = values.value(Param::ShiftStereo);
        let hz = frequency_shift_offsets(
            values.value(Param::ShiftHz),
            values.value(Param::ShiftFine),
            spread,
        );
        let gain = (values.value(Param::ShiftFeedback) / 100.).clamp(0., 0.85) as f32;
        let feedback = self.last_wet.map(|sample| sample * gain);
        let imaginary = self
            .quadrature
            .tick(std::array::from_fn(|i| input[i] + feedback[i]));
        let real = self
            .feedback_delay
            .delay(feedback, self.feedback_delay.len());
        let [left, mut right] = std::array::from_fn(|i| {
            self.oscillators[i].weights(hz[i], self.seconds)
        });
        // Equal offsets hold the accumulated phase difference indefinitely.
        // Fade to the shared carrier before locking so a moving stereo offset
        // can return to mono without leaving a phase cancellation behind.
        let step = 200. * self.seconds;
        if spread == 0. {
            self.stereo_neutral = (self.stereo_neutral + step).min(1.);
        } else {
            self.stereo_neutral = (self.stereo_neutral - step).max(0.);
        }
        let weights = if self.stereo_neutral == 1. {
            self.oscillators[1] = self.oscillators[0];
            [left, left]
        } else {
            for i in 0..2 {
                right[i] += (left[i] - right[i]) * self.stereo_neutral as f32;
            }
            [left, right]
        };
        let wet = std::array::from_fn(|i| {
            (aligned[i] + real[i]) * weights[i][0] + imaginary[i] * weights[i][1]
        });
        // Bound only the recirculated signal. The output preserves dry and wet headroom.
        self.last_wet = wet.map(|sample| {
            if sample.is_finite() && sample.abs() >= 1e-20 {
                sample.clamp(-1., 1.)
            } else {
                0.
            }
        });
        mix(aligned, wet, (values.value(Param::ShiftMix) / 100.) as f32)
    }
}
