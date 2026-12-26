//! Decimate into fixed storage on the audio thread. Readers get a coherent,
//! chronological copy without blocking the writer.
use std::sync::atomic::{
    AtomicU32, AtomicUsize,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
    fence,
};

pub const ENVELOPE_TRACE_POINTS: usize = 96;
const DISPLAY_HZ: u32 = 240;

pub(super) struct Snapshot {
    revision: AtomicUsize,
    next: AtomicUsize,
    count: AtomicUsize,
    skip: AtomicUsize,
    values: [AtomicU32; ENVELOPE_TRACE_POINTS],
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            revision: AtomicUsize::new(0),
            next: AtomicUsize::new(0),
            count: AtomicUsize::new(0),
            skip: AtomicUsize::new(0),
            values: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
}

impl Snapshot {
    pub fn reset(&self) {
        self.revision.fetch_add(1, AcqRel);
        self.next.store(0, Relaxed);
        self.count.store(0, Relaxed);
        self.skip.store(0, Relaxed);
        self.revision.fetch_add(1, Release);
    }

    pub fn publish(&self, values: impl ExactSizeIterator<Item = f32>, rate: u32) {
        let skip = self.skip.load(Relaxed);
        let len = values.len();
        if len <= skip {
            self.skip.store(skip - len, Relaxed);
            return;
        }
        let stride = rate.div_ceil(DISPLAY_HZ) as usize;
        let mut next = self.next.load(Relaxed);
        let mut count = self.count.load(Relaxed);
        let mut offset = skip;
        self.revision.fetch_add(1, AcqRel);
        for value in values.skip(skip).step_by(stride) {
            self.values[next].store(value.to_bits(), Relaxed);
            next = (next + 1) % ENVELOPE_TRACE_POINTS;
            count = (count + 1).min(ENVELOPE_TRACE_POINTS);
            offset += stride;
        }
        self.next.store(next, Relaxed);
        self.count.store(count, Relaxed);
        self.skip.store(offset - len, Relaxed);
        self.revision.fetch_add(1, Release);
    }

    pub fn read(&self) -> Option<Vec<f32>> {
        let start = self.revision.load(Acquire);
        if start & 1 == 1 {
            return None;
        }
        let count = self.count.load(Relaxed);
        if count == 0 {
            return None;
        }
        let first =
            (self.next.load(Relaxed) + ENVELOPE_TRACE_POINTS - count) % ENVELOPE_TRACE_POINTS;
        let values = (0..count)
            .map(|i| f32::from_bits(self.values[(first + i) % ENVELOPE_TRACE_POINTS].load(Relaxed)))
            .collect();
        fence(Acquire);
        (start == self.revision.load(Relaxed)).then_some(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_follower_trace_is_chronological_across_blocks_and_reset() {
        let trace = Snapshot::default();
        for start in (0..21_000).step_by(7) {
            trace.publish((start..start + 7).map(|value| value as f32), 48_000);
        }
        let expected = (1_800..21_000)
            .step_by(200)
            .map(|value| value as f32)
            .collect::<Vec<_>>();
        assert_eq!(trace.read(), Some(expected));
        trace.reset();
        assert_eq!(trace.read(), None);
        trace.publish(std::iter::once(0.125), 48_000);
        assert_eq!(trace.read(), Some(vec![0.125]));
    }
}
