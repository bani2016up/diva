//! Publish one fixed-size display reading without allocating in the callback.
use crate::VocoderReading;
use std::sync::atomic::{
    AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
    fence,
};

#[derive(Default)]
pub(super) struct Snapshot {
    revision: AtomicU64,
    count: AtomicU32,
    levels: [AtomicU32; crate::dsp::VOCODER_MAX_BANDS],
}

impl Snapshot {
    pub fn publish(&self, reading: Option<VocoderReading>) {
        self.revision.fetch_add(1, AcqRel);
        if let Some(reading) = reading {
            for (dest, level) in self.levels.iter().zip(reading.bands()) {
                dest.store(level.to_bits(), Relaxed);
            }
        }
        self.count
            .store(reading.map_or(0, |v| v.count as u32), Relaxed);
        self.revision.fetch_add(1, Release);
    }

    pub fn read(&self) -> Option<VocoderReading> {
        let revision = self.revision.load(Acquire);
        let count = self.count.load(Relaxed) as usize;
        if revision & 1 == 1 || count == 0 {
            return None;
        }
        let mut reading = VocoderReading {
            count,
            ..Default::default()
        };
        for (level, source) in reading.levels[..count].iter_mut().zip(&self.levels) {
            *level = f32::from_bits(source.load(Relaxed));
        }
        fence(Acquire);
        (revision == self.revision.load(Relaxed)).then_some(reading)
    }
}
