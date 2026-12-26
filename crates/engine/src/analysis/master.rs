//! Passive stereo programme meter shared by the live Master and final WAV bytes.
mod filter;
mod gate;
pub(super) mod snapshot;
use crate::dsp::{Frame, true_peak::Interpolator};
use filter::Filter;
use gate::Gate;

const DOTS: usize = 96;
const REDUCTION_BUCKETS: usize = 60;

/// A missing time window is different from a complete silent window.
/// Balance is -1 at the left and +1 at the right. A silent channel has no correlation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MasterReading {
    pub frames: u64,
    pub momentary: Option<f32>,
    pub short_term: Option<f32>,
    pub integrated: Option<f32>,
    pub sample_peak_db: [f32; 2],
    pub true_peak_db: [f32; 2],
    pub balance: Option<f32>,
    pub correlation: Option<f32>,
    pub scope: [Frame; DOTS],
    /// Maximum applied gain reduction in each 50 ms programme window, newest first.
    pub reduction_db: [f32; REDUCTION_BUCKETS],
}

impl Default for MasterReading {
    fn default() -> Self {
        Self {
            frames: 0,
            momentary: None,
            short_term: None,
            integrated: None,
            sample_peak_db: [f32::NEG_INFINITY; 2],
            true_peak_db: [f32::NEG_INFINITY; 2],
            balance: None,
            correlation: None,
            scope: [[0.; 2]; DOTS],
            reduction_db: [0.; REDUCTION_BUCKETS],
        }
    }
}

fn lufs(power: f64) -> f64 {
    -0.691 + 10. * power.log10()
}
fn db(peak: f64) -> f32 {
    (20. * peak.log10()) as f32
}

#[derive(Default, Clone, Copy)]
struct Slice {
    samples: u64,
    energy: f64,
    left: f64,
    right: f64,
    product: f64,
}
impl Slice {
    fn power(&self) -> f64 {
        self.energy / self.samples as f64
    }
    fn include(&mut self, other: Self) {
        self.energy += other.energy;
        self.left += other.left;
        self.right += other.right;
        self.product += other.product;
        self.samples += other.samples;
    }
}

pub struct MasterMeter {
    rate: u64,
    weighting: [Filter; 2],
    gate: Gate,
    tp: Interpolator,
    maximum: [f64; 2],
    // The latest 30 non-overlapping tenths of a second, newest first.
    history: [Slice; 30],
    current: Slice,
    completed: u64,
    boundary: u64,
    sample_period: u64,
    next_dot: usize,
    reduction_bucket: u64,
    status: MasterReading,
}

impl MasterMeter {
    /// Set up off the audio thread, once per physical stream or WAV.
    pub fn new(rate: u32) -> Self {
        Self {
            rate: u64::from(rate),
            weighting: Filter::weighting(rate),
            gate: Gate::new(),
            tp: Interpolator::default(),
            maximum: [0.; 2],
            history: [Slice::default(); 30],
            current: Slice::default(),
            completed: 0,
            boundary: (u64::from(rate) + 5) / 10,
            sample_period: u64::from((rate / 5500).max(1)) * 4,
            next_dot: 0,
            reduction_bucket: 1,
            status: MasterReading::default(),
        }
    }
    pub fn reset(&mut self) {
        for f in &mut self.weighting {
            f.clear();
        }
        self.gate.reset();
        self.tp = Interpolator::default();
        self.maximum = [0.; 2];
        self.completed = 0;
        self.boundary = (self.rate + 5) / 10;
        self.current = Slice::default();
        self.next_dot = 0;
        self.reduction_bucket = 1;
        self.status = MasterReading::default();
    }
    /// No allocations, locks or changes to sample data.
    pub fn push(&mut self, frames: &[Frame]) {
        self.push_with_reduction(frames, None);
    }

    pub(super) fn push_with_reduction(&mut self, frames: &[Frame], reduction: Option<&[f32]>) {
        debug_assert!(reduction.is_none_or(|db| db.len() == frames.len()));
        for (i, &frame) in frames.iter().enumerate() {
            if self.status.frames == (self.reduction_bucket * self.rate + 10) / 20 {
                self.reduction_bucket += 1;
                self.status
                    .reduction_db
                    .copy_within(..REDUCTION_BUCKETS - 1, 1);
                self.status.reduction_db[0] = 0.;
            }
            if let Some(reduction) = reduction {
                self.status.reduction_db[0] = self.status.reduction_db[0].max(reduction[i]);
            }
            self.tp.push(frame);
            let mut energy = 0.;
            for (i, s) in frame.into_iter().enumerate() {
                let x = f64::from(s);
                self.maximum[i] = self.maximum[i].max(x.abs());
                let high = self.weighting[0].apply(i, x);
                let k = self.weighting[1].apply(i, high);
                energy += k * k;
            }
            let [l, r] = frame.map(f64::from);
            self.current.samples += 1;
            self.current.energy += energy;
            self.current.left += l * l;
            self.current.right += r * r;
            self.current.product += l * r;
            // Keep the actual pairs at both extremes of each display axis.
            // A louder mono peak must never erase the side signal in a window.
            let dots = &mut self.status.scope[self.next_dot..self.next_dot + 4];
            if self.status.frames.is_multiple_of(self.sample_period) {
                dots.fill(frame);
            } else {
                let mid = |[l, r]: Frame| l + r;
                let side = |[l, r]: Frame| l - r;
                if mid(frame) < mid(dots[0]) {
                    dots[0] = frame;
                }
                if mid(frame) > mid(dots[1]) {
                    dots[1] = frame;
                }
                if side(frame) < side(dots[2]) {
                    dots[2] = frame;
                }
                if side(frame) > side(dots[3]) {
                    dots[3] = frame;
                }
            }
            self.status.frames += 1;
            if self.status.frames.is_multiple_of(self.sample_period) {
                self.next_dot = (self.next_dot + 4) % DOTS;
            }
            if self.status.frames == self.boundary {
                self.complete_slice();
            }
        }
    }

    fn complete_slice(&mut self) {
        self.history.copy_within(0..29, 1);
        self.history[0] = std::mem::take(&mut self.current);
        self.completed += 1;
        self.boundary = ((self.completed + 1) * self.rate + 5) / 10;
        let mut sum = Slice::default();
        for (i, slice) in self
            .history
            .iter()
            .take(self.completed as usize)
            .enumerate()
        {
            sum.include(*slice);
            if i == 3 {
                self.status.momentary = Some(lufs(sum.power()) as f32);
                self.status.integrated = self.gate.add(sum.power());
            }
            if i == 29 {
                self.status.short_term = Some(lufs(sum.power()) as f32);
            }
        }
    }

    pub fn reading(&self) -> MasterReading {
        let mut out = self.status;
        out.sample_peak_db = self.maximum.map(db);
        out.true_peak_db = self.tp.peak.map(db);
        let mut stereo = self.current;
        for slice in self.history.iter().take(self.completed.min(4) as usize) {
            stereo.include(*slice);
        }
        let [l, r] = [stereo.left, stereo.right].map(f64::sqrt);
        if l + r > 0. {
            out.balance = Some(((r - l) / (l + r)) as f32);
        }
        // A hard pan can leave roundoff from cos(π/2) in the silent channel.
        // Use the precision reported for balance, even for asymmetric inputs.
        // Quiet stereo with two distinct channels remains measurable.
        if out.balance.is_some_and(|balance| balance.abs() < 1.) {
            out.correlation = Some((stereo.product / (l * r)).clamp(-1., 1.) as f32);
        }
        out
    }
    /// A pause or preview hold ends the contiguous peak waveform. Do not
    /// interpolate across the gap, or lose a peak that was already shown.
    pub(super) fn pause(&mut self) {
        let peak = self.tp.finish();
        self.tp = Interpolator::default();
        self.tp.peak = peak;
    }

    /// Drain the interpolator on a copy. Padding never enters the time windows.
    pub fn finish(&self) -> MasterReading {
        MasterReading {
            true_peak_db: self.tp.finish().map(db),
            ..self.reading()
        }
    }
}
