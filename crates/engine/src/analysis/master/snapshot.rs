//! One audio writer. The control thread accepts a complete snapshot or
//! keeps its last reading until the next poll. All payload words are atomic.
use super::{DOTS, MasterReading, REDUCTION_BUCKETS};
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
    fence,
};

pub(in crate::analysis) struct Snapshot {
    revision: AtomicU64,
    frames: AtomicU64,
    held: AtomicBool,
    values: [AtomicU32; 9],
    scope: [AtomicU64; DOTS],
    reduction: [AtomicU32; REDUCTION_BUCKETS],
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            revision: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            held: AtomicBool::new(false),
            values: std::array::from_fn(|_| AtomicU32::new(0)),
            scope: std::array::from_fn(|_| AtomicU64::new(0)),
            reduction: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
}

impl Snapshot {
    pub fn publish(&self, m: &MasterReading, held: bool) {
        self.revision.fetch_add(1, AcqRel);
        self.frames.store(m.frames, Relaxed);
        self.held.store(held, Relaxed);
        let values = [
            m.momentary,
            m.short_term,
            m.integrated,
            m.balance,
            m.correlation,
            Some(m.sample_peak_db[0]),
            Some(m.sample_peak_db[1]),
            Some(m.true_peak_db[0]),
            Some(m.true_peak_db[1]),
        ];
        for (dest, v) in self.values.iter().zip(values) {
            dest.store(v.unwrap_or(f32::NAN).to_bits(), Relaxed);
        }
        for (dest, [l, r]) in self.scope.iter().zip(m.scope) {
            dest.store(
                (u64::from(l.to_bits()) << 32) | u64::from(r.to_bits()),
                Relaxed,
            );
        }
        for (dest, db) in self.reduction.iter().zip(m.reduction_db) {
            dest.store(db.to_bits(), Relaxed);
        }
        self.revision.fetch_add(1, Release);
    }
    pub fn read(&self) -> Option<(MasterReading, bool)> {
        let start = self.revision.load(Acquire);
        if start == 0 {
            return Some((MasterReading::default(), false));
        }
        if start & 1 == 1 {
            return None;
        }
        let get = |i: usize| f32::from_bits(self.values[i].load(Relaxed));
        let optional = |i| {
            let v = get(i);
            (!v.is_nan()).then_some(v)
        };
        let held = self.held.load(Relaxed);
        let m = MasterReading {
            frames: self.frames.load(Relaxed),
            momentary: optional(0),
            short_term: optional(1),
            integrated: optional(2),
            balance: optional(3),
            correlation: optional(4),
            sample_peak_db: [get(5), get(6)],
            true_peak_db: [get(7), get(8)],
            reduction_db: std::array::from_fn(|i| f32::from_bits(self.reduction[i].load(Relaxed))),
            scope: std::array::from_fn(|i| {
                let word = self.scope[i].load(Relaxed);
                [
                    f32::from_bits((word >> 32) as u32),
                    f32::from_bits(word as u32),
                ]
            }),
        };
        fence(Acquire);
        (start == self.revision.load(Relaxed)).then_some((m, held))
    }
}
