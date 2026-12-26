//! Prepare a native-rate, pitch-preserving stretch on the control worker.
//! The callback needs no analysis state or lookahead at a seek or loop seam.
use super::{EngineError, Frame, Id, Recording};
use diva_domain::{AudioLoop, AudioWarp};

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Stretch {
    take: Id,
    start: usize,
    end: usize,
    downbeat: usize,
    source: u64,
    song: u64,
}

impl Stretch {
    pub fn new(take: Id, frames: u64, cycle: Option<AudioLoop>, warp: AudioWarp, bpm: f64) -> Self {
        let start = cycle.map_or(warp.first_beat, |r| r.start);
        // Every f64 tempo in 40..=240 is an integer multiple of 2^-48.
        let ticks = |value: f64| (value * (1u64 << 48) as f64) as u64;
        Self {
            take,
            start: start as usize,
            end: cycle.map_or(frames, |r| r.end) as usize,
            downbeat: (warp.first_frame(cycle) - start) as usize,
            source: ticks(warp.source_bpm),
            song: ticks(bpm),
        }
    }

    /// Convert a source phase to a playback phase. Divide the large
    /// integer part first so even u64::MAX nanoseconds fits in u128.
    pub fn scale(self, units: u128) -> u128 {
        let (n, d) = (u128::from(self.source), u128::from(self.song));
        units / d * n + (units % d * n + d / 2) / d
    }

    pub fn prepare(self, raw: &Recording) -> Result<Recording, EngineError> {
        let input = &raw.samples[self.start..self.end];
        let count = (input.len() as u128 * u128::from(self.source)).div_ceil(u128::from(self.song));
        let count = usize::try_from(count).map_err(|_| EngineError::Timing)?;
        let mut samples = Vec::new();
        samples
            .try_reserve_exact(count)
            .map_err(|_| EngineError::Dependency("Not enough memory to prepare Warp".into()))?;
        samples.resize(count, [0.; 2]);
        // Place sharp attacks at their absolute mapped frames. No grain
        // crosses a detected onset, so isolated drum hits are read once.
        let (mut from, mut to) = (0, 0);
        let mut split = |end: usize| {
            let at = if end == input.len() {
                count
            } else {
                self.scale(end as u128) as usize
            };
            stretch_segment(&input[from..end], &mut samples[to..at], raw.rate as usize);
            (from, to) = (end, at);
        };
        for range in [0..self.downbeat, self.downbeat..input.len()] {
            if range.is_empty() {
                continue;
            }
            attacks(&input[range.clone()], raw.rate as usize, |i| {
                split(range.start + i)
            });
            split(range.end);
        }
        Ok(Recording {
            samples,
            rate: raw.rate,
            asset: raw.asset.clone(),
        })
    }
}

/// Compare short stereo peak blocks with the preceding 10 ms. Use a
/// common onset and grain position even for opposite-polarity channels.
fn attacks(input: &[Frame], rate: usize, mut mark: impl FnMut(usize)) {
    let peak = |s: &Frame| s[0].abs().max(s[1].abs());
    let width = (rate / 500).max(1);
    let mut previous = [0f32; 5];
    for (i, block) in input.chunks(width).enumerate() {
        let level = block.iter().map(peak).fold(0., f32::max);
        let background = previous.iter().copied().fold(0., f32::max);
        let threshold = (level * 0.1).max(background * 2.);
        if i >= previous.len()
            && level > (background * 5.).max(1e-5)
            && let Some(first) = block.iter().position(|v| peak(v) >= threshold)
        {
            mark(i * width + first);
        }
        previous[i % previous.len()] = level;
    }
}

/// Stereo waveform-similarity overlap-add. Read grains at their original
/// speed. Move each grain around its nominal source time to match the
/// existing overlap, then crossfade. Absolute positions bound timing error.
fn stretch_segment(input: &[Frame], output: &mut [Frame], rate: usize) {
    if input.is_empty() || output.is_empty() {
        return;
    }
    let hop = (rate / 50).min(input.len() / 4).max(1);
    let first = (2 * hop).min(input.len()).min(output.len());
    output[..first].copy_from_slice(&input[..first]);
    if input.len() < 4 {
        output[first..].fill(input[input.len() - 1]);
        return;
    }
    let mut written = first;
    while written < output.len() {
        let at = written - hop;
        let size = (output.len() - at).min(2 * hop);
        let ideal = (at as u128 * input.len() as u128 / output.len() as u128) as usize;
        let last = input.len() - size;
        // Don't re-trigger the very first attack at high stretch factors.
        let min = (rate / 250).min(hop / 2).max(1);
        let center = ideal.clamp(min, last);
        let radius = (rate / 80).min(hop);
        let start = center.saturating_sub(radius).max(min);
        let end = (center + radius).min(last);
        let grain = best_match(input, &output[at..written], center, start, end, rate);
        for i in 0..hop {
            let mix = (i + 1) as f32 / (hop + 1) as f32;
            for channel in 0..2 {
                let left = output[at + i][channel];
                let right = input[grain + i][channel];
                output[at + i][channel] = left * (1. - mix) + right * mix;
            }
        }
        output[written..at + size].copy_from_slice(&input[grain + hop..grain + size]);
        written = at + size;
    }
}

fn best_match(
    input: &[Frame],
    overlap: &[Frame],
    center: usize,
    start: usize,
    end: usize,
    rate: usize,
) -> usize {
    let stride = (overlap.len() / 96).max(1);
    let step = (rate / 8_000).max(1);
    let mut best = center;
    let mut score = f64::INFINITY;
    // The normalized squared error favors phase and level agreement.
    // Silence and near-ties prefer a grain close to the desired time.
    let mut search = |from: usize, to: usize, shift: usize| {
        for candidate in (from..=to).step_by(shift) {
            let mut error = 0.;
            let mut energy = 0.;
            for i in (0..overlap.len()).step_by(stride) {
                for channel in 0..2 {
                    let a = f64::from(overlap[i][channel]);
                    let b = f64::from(input[candidate + i][channel]);
                    error += (a - b) * (a - b);
                    energy += a * a + b * b;
                }
            }
            let distance = candidate.abs_diff(center) as f64 / overlap.len() as f64;
            let value = error / energy.max(1e-20) + 0.001 * distance * distance;
            if value < score {
                score = value;
                best = candidate;
            }
        }
        best
    };
    let coarse = search(start, end, step);
    search(
        coarse.saturating_sub(step).max(start),
        (coarse + step).min(end),
        1,
    )
}
