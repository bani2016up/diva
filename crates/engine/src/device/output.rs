//! One interleaved output stream. Always initialize unused channels to digital silence.
use crate::{BLOCK, DeviceInfo, live::Callback};
use cpal::{ErrorKind, FromSample, Sample};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed},
};
use std::time::Instant;

pub(super) const CHANGED: u8 = 1;
pub(super) const LOST: u8 = 2;
pub(super) const INVALID: u8 = 3;

#[derive(Default)]
pub(super) struct Events {
    pub route: AtomicU8,
    pub frames: AtomicU32,
    pub xruns: AtomicU64,
}

impl Events {
    pub fn notify(&self, kind: ErrorKind) {
        let change = match kind {
            ErrorKind::Xrun => {
                self.xruns.fetch_add(1, Relaxed);
                return;
            }
            ErrorKind::DeviceChanged => CHANGED,
            ErrorKind::DeviceNotAvailable => LOST,
            ErrorKind::RealtimeDenied => return,
            _ => INVALID,
        };
        self.route.fetch_max(change, Relaxed);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CallbackTiming {
    /// Software callback entry, before conversion and hardware output latency.
    pub started: Instant,
    pub frames: u32,
    pub nanos: u64,
    /// At least one output sample differed from digital silence after conversion.
    pub signal: bool,
}

pub(super) struct Output {
    audio: Callback,
    pub channels: usize,
    first: usize,
    pub events: Arc<Events>,
    timings: Producer<CallbackTiming>,
}

impl Output {
    pub fn new(info: &DeviceInfo, audio: Callback) -> (Self, Consumer<CallbackTiming>) {
        let (timings, read) = RingBuffer::new(16_384);
        (
            Self {
                audio,
                channels: usize::from(info.channels),
                first: usize::from(info.first_channel),
                events: Arc::new(Events::default()),
                timings,
            },
            read,
        )
    }

    pub fn render<T: Sample + FromSample<f32>>(&mut self, out: &mut [T]) {
        let start = Instant::now();
        let count = (out.len() / self.channels) as u32;
        let mut block = [[0.; 2]; BLOCK];
        let mut signal = false;
        out.fill(T::EQUILIBRIUM);
        for part in out.chunks_mut(BLOCK * self.channels) {
            let frames = &mut block[..part.len() / self.channels];
            self.audio.render(frames);
            for (dest, frame) in part.chunks_exact_mut(self.channels).zip(frames) {
                dest[self.first] = T::from_sample(frame[0].clamp(-1., 1.));
                dest[self.first + 1] = T::from_sample(frame[1].clamp(-1., 1.));
                signal |=
                    dest[self.first] != T::EQUILIBRIUM || dest[self.first + 1] != T::EQUILIBRIUM;
            }
        }
        self.events.frames.store(count, Relaxed);
        let _ = self.timings.push(CallbackTiming {
            started: start,
            frames: count,
            nanos: start.elapsed().as_nanos() as u64,
            signal,
        });
    }
}
