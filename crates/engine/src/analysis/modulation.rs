//! Publish coherent cable readings without sending per-sample UI messages.
use crate::ModulationReading;
use diva_domain::ModulationRange;
use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
    fence,
};

#[derive(Default)]
pub(super) struct Snapshot {
    revision: AtomicU64,
    bipolar: AtomicBool,
    values: [AtomicU64; 4],
}

impl Snapshot {
    pub fn publish(&self, reading: ModulationReading) {
        self.revision.fetch_add(1, AcqRel);
        self.bipolar
            .store(reading.range == ModulationRange::Bipolar, Relaxed);
        for (slot, value) in
            self.values
                .iter()
                .zip([reading.source, reading.depth, reading.base, reading.value])
        {
            slot.store(value.to_bits(), Relaxed);
        }
        self.revision.fetch_add(1, Release);
    }

    pub fn read(&self) -> Option<ModulationReading> {
        let start = self.revision.load(Acquire);
        if start == 0 || start & 1 == 1 {
            return None;
        }
        let [source, depth, base, value] = self
            .values
            .each_ref()
            .map(|slot| f64::from_bits(slot.load(Relaxed)));
        let range = if self.bipolar.load(Relaxed) {
            ModulationRange::Bipolar
        } else {
            ModulationRange::Unipolar
        };
        fence(Acquire);
        (start == self.revision.load(Relaxed)).then_some(ModulationReading {
            source,
            range,
            depth,
            base,
            value,
        })
    }
}
