//! Nonuniform overlap-add. Later parts calculate their sum over one additional
//! hop, using captured silence at startup to stagger the larger transforms.
use super::{Frame, LATENCY};
use crate::dsp::DelayLine;
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::sync::Arc;

const WORK_SLICE: usize = LATENCY;

#[derive(Clone, Copy)]
pub(super) struct Segment {
    offset: usize,
    hop: usize,
    frames: usize,
}

impl Segment {
    pub fn all(count: usize) -> impl Iterator<Item = Self> {
        [(0, 128), (1024, 512), (4096, 2048), (16384, 8192)]
            .into_iter()
            .zip([1024, 4096, 16384, count])
            .filter_map(move |((offset, hop), end)| {
                let frames = end.min(count).saturating_sub(offset);
                (frames != 0).then_some(Self {
                    offset,
                    hop,
                    frames,
                })
            })
    }

    fn partitions(self) -> usize {
        self.frames.div_ceil(self.hop)
    }

    fn padding(self) -> usize {
        self.offset + LATENCY - self.hop * if self.offset == 0 { 1 } else { 2 }
    }

    pub fn bytes(self) -> usize {
        // Kernel + history, per channel. Allow conservative space for the
        // transform, scratch, input, overlap, output, and alignment.
        self.partitions() * (self.hop + 1) * 4 * size_of::<Complex32>()
            + self.hop * 128
            + self.padding() * size_of::<Frame>()
    }
}

struct Channel {
    input: Box<[f32]>,
    output: Box<[f32]>,
    overlap: Box<[f32]>,
    kernel: Box<[Complex32]>,
    history: Box<[Complex32]>,
    sum: Box<[Complex32]>,
}

impl Channel {
    fn new(index: usize, ir: &[Frame], transforms: &mut Transforms) -> Self {
        let hop = transforms.work.len() / 2;
        let bins = hop + 1;
        let count = ir.len().div_ceil(hop);
        let mut kernel = vec![Complex32::default(); count * bins].into_boxed_slice();
        for (partition, spectra) in ir.chunks(hop).zip(kernel.chunks_exact_mut(bins)) {
            let fft = transforms.forward(partition.iter().map(|frame| frame[index]), 0);
            let scale = 1. / (2 * hop) as f32;
            for (output, bin) in spectra.iter_mut().zip(fft) {
                *output = *bin * scale;
            }
        }
        Self {
            input: vec![0.; hop].into_boxed_slice(),
            output: vec![0.; hop].into_boxed_slice(),
            overlap: vec![0.; hop].into_boxed_slice(),
            kernel,
            history: vec![Complex32::default(); count * bins].into_boxed_slice(),
            sum: vec![Complex32::default(); bins].into_boxed_slice(),
        }
    }

    fn analyze(&mut self, head: usize, leading_zeros: usize, transforms: &mut Transforms) {
        let bins = self.sum.len();
        let fft = transforms.forward(self.input[leading_zeros..].iter().copied(), leading_zeros);
        self.history[head * bins..(head + 1) * bins].copy_from_slice(&fft[..bins]);
    }

    fn accumulate(&mut self, head: usize, count: usize, partitions: std::ops::Range<usize>) {
        let bins = self.sum.len();
        for partition in partitions {
            let age = (head + count - partition) % count;
            let source = &self.history[age * bins..(age + 1) * bins];
            let kernel = &self.kernel[partition * bins..(partition + 1) * bins];
            for ((output, &input), &impulse) in self.sum.iter_mut().zip(source).zip(kernel) {
                *output += input * impulse;
            }
        }
    }

    fn synthesize(&mut self, transforms: &mut Transforms, has_overlap: bool) {
        let hop = self.output.len();
        let fft = transforms.inverse(&self.sum);
        for (i, output) in self.output.iter_mut().enumerate() {
            *output = fft[i].re + if has_overlap { self.overlap[i] } else { 0. };
            self.overlap[i] = fft[hop + i].re;
        }
        self.sum.fill(Complex32::default());
    }
}

struct Transforms {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    scratch: Box<[Complex32]>,
    work: Box<[Complex32]>,
}

impl Transforms {
    fn new(size: usize, planner: &mut FftPlanner<f32>) -> Self {
        let forward = planner.plan_fft_forward(size);
        let inverse = planner.plan_fft_inverse(size);
        let scratch = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        Self {
            forward,
            inverse,
            scratch: vec![Complex32::default(); scratch].into_boxed_slice(),
            work: vec![Complex32::default(); size].into_boxed_slice(),
        }
    }

    fn forward(&mut self, input: impl Iterator<Item = f32>, at: usize) -> &[Complex32] {
        self.work.fill(Complex32::default());
        for (bin, sample) in self.work[at..].iter_mut().zip(input) {
            bin.re = sample;
        }
        self.forward
            .process_with_scratch(&mut self.work, &mut self.scratch);
        &self.work
    }

    fn inverse(&mut self, input: &[Complex32]) -> &[Complex32] {
        self.work[..input.len()].copy_from_slice(input);
        for (bin, mirror) in self.work[input.len()..].iter_mut().rev().zip(&input[1..]) {
            *bin = mirror.conj();
        }
        self.inverse
            .process_with_scratch(&mut self.work, &mut self.scratch);
        &self.work
    }
}

pub(super) struct Partitioned {
    transforms: Transforms,
    channels: [Channel; 2],
    padding: DelayLine<Frame>,
    count: usize,
    filled: usize,
    head: usize,
    phase: usize,
    cursor: usize,
    output_ready: bool,
}

impl Partitioned {
    pub fn new(segment: Segment, ir: &[Frame], planner: &mut FftPlanner<f32>) -> Self {
        let mut transforms = Transforms::new(2 * segment.hop, planner);
        let ir = &ir[segment.offset..segment.offset + segment.frames];
        let phase = if segment.offset == 0 {
            0
        } else {
            segment.hop / 2
        };
        Self {
            channels: std::array::from_fn(|i| Channel::new(i, ir, &mut transforms)),
            transforms,
            padding: DelayLine::new(segment.padding()),
            count: segment.partitions(),
            filled: 0,
            head: 0,
            phase,
            cursor: phase,
            output_ready: false,
        }
    }

    pub fn is_finite(&self) -> bool {
        self.channels.iter().all(|channel| {
            channel
                .kernel
                .iter()
                .all(|bin| bin.re.is_finite() && bin.im.is_finite())
        })
    }

    pub fn reset(&mut self) {
        self.filled = 0;
        self.head = 0;
        self.cursor = self.phase;
        self.output_ready = false;
        self.padding.reset();
    }

    pub fn process(&mut self, input: Frame) -> Frame {
        let pos = self.cursor;
        let hop = self.channels[0].input.len();
        let mut output = [0.; 2];
        for ((channel, sample), out) in self.channels.iter_mut().zip(input).zip(&mut output) {
            channel.input[pos] = sample;
            if self.output_ready {
                *out = channel.output[pos];
            }
        }
        if self.phase != 0 && self.filled != 0 && pos.is_multiple_of(WORK_SLICE) {
            let slices = hop / WORK_SLICE;
            let slice = pos / WORK_SLICE;
            let first = self.filled * slice / slices;
            let end = self.filled * (slice + 1) / slices;
            for channel in &mut self.channels {
                channel.accumulate(self.head, self.count, first..end);
            }
        }
        self.cursor += 1;
        if self.cursor == hop {
            self.complete();
            self.cursor = 0;
        }
        self.padding.delay(output, self.padding.len())
    }

    fn complete(&mut self) {
        let first = self.filled == 0;
        if first {
            for channel in &mut self.channels {
                channel.sum.fill(Complex32::default());
            }
        }
        if self.phase != 0 && !first {
            for channel in &mut self.channels {
                channel.synthesize(&mut self.transforms, self.output_ready);
            }
            self.output_ready = true;
        }
        if !first {
            self.head = (self.head + 1) % self.count;
        }
        self.filled = (self.filled + 1).min(self.count);
        for channel in &mut self.channels {
            channel.analyze(
                self.head,
                if first { self.phase } else { 0 },
                &mut self.transforms,
            );
            if self.phase == 0 {
                channel.accumulate(self.head, self.count, 0..self.filled);
                channel.synthesize(&mut self.transforms, self.output_ready);
            }
        }
        if self.phase == 0 {
            self.output_ready = true;
        }
    }
}
