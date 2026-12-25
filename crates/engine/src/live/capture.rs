//! A single render writer publishes only the transport coordinates used by
//! automation gestures. The UI can miss many blocks, including entire loops.
use super::Progress;
use std::sync::{
    Arc,
    atomic::{
        AtomicU64,
        Ordering::{AcqRel, Acquire, Relaxed, Release},
        fence,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureStamp {
    /// First source frame following the most recently rendered block.
    pub frame: u64,
    /// Device frames, including complete loop passes.
    pub elapsed: u64,
    /// Changes on seek, graph replacement or transport discontinuity.
    pub run: u64,
    pub rate: u32,
}

pub(super) fn new_run() -> u64 {
    static RUN: AtomicU64 = AtomicU64::new(1);
    RUN.fetch_add(1, Relaxed)
}

#[derive(Debug, Default)]
pub(super) struct Publication {
    revision: AtomicU64,
    frame: AtomicU64,
    elapsed: AtomicU64,
    run: AtomicU64,
}

impl Publication {
    pub(super) fn publish(&self, run: u64, elapsed: u64, frame: Option<u64>) {
        self.revision.fetch_add(1, AcqRel);
        self.frame.store(frame.unwrap_or(0), Relaxed);
        self.elapsed.store(elapsed, Relaxed);
        self.run
            .store(if frame.is_some() { run } else { 0 }, Relaxed);
        self.revision.fetch_add(1, Release);
    }
}

#[derive(Debug, Clone)]
pub struct CaptureClock {
    progress: Arc<Progress>,
    rate: u32,
}

impl CaptureClock {
    pub(super) fn new(progress: Arc<Progress>, rate: u32) -> Self {
        Self { progress, rate }
    }

    pub fn read(&self) -> Option<CaptureStamp> {
        let p = &self.progress.capture;
        for _ in 0..8 {
            let epoch = p.revision.load(Acquire);
            if !epoch.is_multiple_of(2) {
                std::hint::spin_loop();
                continue;
            }
            let stamp = CaptureStamp {
                frame: p.frame.load(Relaxed),
                elapsed: p.elapsed.load(Relaxed),
                run: p.run.load(Relaxed),
                rate: self.rate,
            };
            fence(Acquire);
            if p.revision.load(Relaxed) == epoch {
                return (stamp.run != 0).then_some(stamp);
            }
        }
        None
    }
}
