//! Single-producer handoff. No locks, planning, heap operations or FFT work in Feed.
use super::Analysis;
use crate::{BLOCK, dsp::Frame};
use diva_domain::Id;
use rtrb::{Consumer, Producer, RingBuffer};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use std::{thread, time::Duration};

type Source = Option<Id>;
type Charts = BTreeMap<Source, Plot>;
const SIZE: usize = 4096;
const BANDS: usize = 64;

pub(crate) struct Packet {
    source: Source,
    samples: [Frame; BLOCK],
    len: usize,
    start: u64,
    epoch: u64,
}

pub(crate) struct Feed {
    tx: Producer<Packet>,
    selection: Analysis,
    epoch: u64,
    skipped: u64,
}

impl Feed {
    pub fn channel(slots: usize) -> (Self, Consumer<Packet>) {
        let (tx, rx) = RingBuffer::new(slots);
        (
            Self {
                tx,
                selection: Analysis::default(),
                epoch: 0,
                skipped: 0,
            },
            rx,
        )
    }
    pub fn select(&mut self, selection: Analysis) {
        if selection != self.selection {
            self.selection = selection;
            self.invalidate();
        }
    }
    pub fn invalidate(&mut self) {
        self.epoch = self.epoch.wrapping_add(1)
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    pub fn offer(&mut self, source: Source, start: u64, frames: &[Frame]) {
        match self.selection {
            Analysis::Off => return,
            Analysis::Selected(id) if source.is_some_and(|c| c != id) => return,
            _ => (),
        }
        let mut packet = Packet {
            source,
            start,
            samples: [[0.; 2]; BLOCK],
            len: frames.len(),
            epoch: self.epoch,
        };
        packet.samples[..frames.len()].copy_from_slice(frames);
        if self.tx.push(packet).is_err() {
            self.skipped = self.skipped.wrapping_add(1);
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Plot {
    pub spectrum_db: Vec<f32>,
    pub waveform: Vec<f32>,
}

pub(crate) struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    bands: [std::ops::RangeInclusive<usize>; BANDS],
    data: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Analyzer {
    pub fn new(rate: u32) -> Self {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(SIZE);
        let window = (0..SIZE)
            .map(|i| {
                let phase = std::f32::consts::TAU * i as f32 / SIZE as f32;
                // Periodic Hann, normalized for a full-scale real sinusoid.
                (1. - phase.cos()) * (2. / SIZE as f32)
            })
            .collect();
        let bands = std::array::from_fn(|i| {
            let bin = |index: f32| {
                20. * 1000f32.powf(index / (BANDS - 1) as f32) * SIZE as f32 / rate as f32
            };
            let central = bin(i as f32).round() as usize;
            let lower = (bin(i as f32 - 0.5).ceil() as usize).min(central).max(1);
            let upper = (bin(i as f32 + 0.5).floor() as usize)
                .max(central)
                .min(SIZE / 2);
            lower..=upper
        });
        let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        Self {
            fft,
            window,
            bands,
            data: vec![Complex32::default(); SIZE],
            scratch,
        }
    }

    pub fn analyze(&mut self, samples: &[Frame]) -> Plot {
        debug_assert_eq!(samples.len(), SIZE);
        let mut levels = [0f32; BANDS];
        for channel in 0..2 {
            for ((x, w), frame) in self.data.iter_mut().zip(&self.window).zip(samples) {
                *x = Complex32::from(frame[channel] * w);
            }
            self.fft
                .process_with_scratch(&mut self.data, &mut self.scratch);
            for (level, band) in levels.iter_mut().zip(&self.bands) {
                for j in band.clone() {
                    *level = level.max(self.data[j].norm_sqr());
                }
            }
        }
        let slice = &samples[SIZE - 256..];
        let energy = |channel: usize| slice.iter().map(|f| f[channel].abs()).sum::<f32>();
        let stronger = usize::from(energy(1) > energy(0));
        Plot {
            spectrum_db: levels.into_iter().map(|l| 10. * l.log10()).collect(),
            waveform: slice.iter().map(|frame| frame[stronger]).collect(),
        }
    }
}

struct History {
    next: u64,
    last: u64,
    frames: VecDeque<Frame>,
}

impl History {
    fn new() -> Self {
        Self {
            next: 0,
            last: 0,
            frames: VecDeque::with_capacity(SIZE),
        }
    }

    fn extend(&mut self, packet: &Packet, interval: u64) -> Option<&[Frame]> {
        if self.next != packet.start {
            self.frames.clear();
        }
        self.next = packet.start + packet.len as u64;
        let trim = (self.frames.len() + packet.len).saturating_sub(SIZE);
        self.frames.drain(..trim);
        self.frames.extend(&packet.samples[..packet.len]);
        if self.frames.len() < SIZE || self.next < self.last + interval {
            return None;
        }
        self.last = self.next;
        Some(self.frames.make_contiguous())
    }
}

#[derive(Default)]
struct Results {
    epoch: u64,
    charts: Charts,
}

pub(crate) struct SpectrumReader {
    results: Arc<Mutex<Results>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl SpectrumReader {
    pub fn start(rate: u32, mut rx: Consumer<Packet>) -> std::io::Result<Self> {
        let result = Arc::new(Mutex::new(Results::default()));
        let results = Arc::clone(&result);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let worker = thread::Builder::new()
            .name("Diva spectrum".into())
            .spawn(move || {
                let mut analyzer = Analyzer::new(rate);
                let mut histories = BTreeMap::new();
                let mut epoch = 0;
                let interval = u64::from(rate).div_ceil(30);
                while !cancel.load(Relaxed) {
                    let Ok(packet) = rx.pop() else {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    if epoch != packet.epoch {
                        epoch = packet.epoch;
                        histories.clear();
                        *result.lock().unwrap() = Results {
                            epoch,
                            charts: Charts::new(),
                        };
                    }
                    let history = histories.entry(packet.source).or_insert_with(History::new);
                    if let Some(frames) = history.extend(&packet, interval) {
                        let chart = analyzer.analyze(frames);
                        result.lock().unwrap().charts.insert(packet.source, chart);
                    }
                }
            })?;
        Ok(Self {
            results,
            stop,
            worker: Some(worker),
        })
    }

    pub fn snapshot(&self, epoch: u64) -> Charts {
        let result = self.results.lock().unwrap();
        if result.epoch == epoch {
            result.charts.clone()
        } else {
            Charts::new()
        }
    }
}

impl Drop for SpectrumReader {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
