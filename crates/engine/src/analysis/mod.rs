//! Peak holds and clip latches are independent from the lossy spectrum feed.
//! The callback publishes current levels. The control worker consumes
//! one-shot layer starts independently of the current display mask.
mod envelope;
mod master;
mod modulation;
mod spectrum;
mod vocoder;
use crate::{
    AutoFilterResponse, GateReading, MultibandReading, SaturatorReading, VocoderReading,
    dsp::Frame, render::Observer,
};
use diva_domain::{Effect, Id, NodeKind, Project, Signal};
pub use envelope::ENVELOPE_TRACE_POINTS;
pub use master::{MasterMeter, MasterReading};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed},
};

#[cfg(test)]
pub(crate) use spectrum::Analyzer;
pub(crate) use spectrum::{Feed, SpectrumReader};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Analysis {
    Off,
    Selected(Id),
    Equalizer(Id),
    #[default]
    All,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectrumPeak {
    pub hz: f32,
    pub db: f32,
}

/// Separate spectra of summed input and processed output, before any sends.
/// Both use the same 64 log-spaced frequency bands as connection analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct EqReading {
    pub node: Id,
    pub input_db: Vec<f32>,
    pub output_db: Vec<f32>,
    pub peaks: Vec<SpectrumPeak>,
    pub movement_db: BTreeMap<Id, f32>,
}

impl EqReading {
    fn new(node: Id) -> Self {
        Self {
            node,
            input_db: Vec::new(),
            output_db: Vec::new(),
            peaks: Vec::new(),
            movement_db: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct MeterReading {
    pub peak_db: [f32; 2],
    pub clip: [bool; 2],
    /// 64 logarithmic bands at 20 * 1000^(index / 63) Hz. Empty when unavailable.
    pub spectrum_db: Vec<f32>,
    pub waveform: Vec<f32>,
}

impl Default for MeterReading {
    fn default() -> Self {
        Self {
            peak_db: [f32::NEG_INFINITY; 2],
            clip: [false; 2],
            spectrum_db: Vec::new(),
            waveform: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Readout {
    peak: [AtomicU32; 2],
    clip: AtomicU8,
}

impl Readout {
    fn read(&self) -> MeterReading {
        let clip = self.clip.load(Relaxed);
        MeterReading {
            peak_db: std::array::from_fn(|i| {
                20. * f32::from_bits(self.peak[i].load(Relaxed)).log10()
            }),
            clip: [clip & 1 != 0, clip & 2 != 0],
            ..Default::default()
        }
    }
}

const NO_REDUCTION_READING: u32 = u32::MAX;

#[derive(Default)]
struct LayerReadout {
    current: AtomicU64,
    pending: AtomicU64,
}

impl LayerReadout {
    fn publish(&self, current: u64, starts: u64) {
        if starts != 0 {
            self.pending.fetch_or(starts, Relaxed);
        }
        self.current
            .store(current, std::sync::atomic::Ordering::Release);
    }

    fn take(&self) -> u64 {
        // Observing a new display mask also sees all starts that preceded it.
        self.current.load(std::sync::atomic::Ordering::Acquire) | self.pending.swap(0, Relaxed)
    }
}

#[derive(Default)]
pub(crate) struct Published {
    master: Readout,
    programme: master::snapshot::Snapshot,
    signals: BTreeMap<Id, Readout>,
    envelopes: BTreeMap<Id, envelope::Snapshot>,
    lfo_phases: BTreeMap<Id, AtomicU64>,
    modulation: BTreeMap<Id, modulation::Snapshot>,
    voices: BTreeMap<Id, AtomicU32>,
    compressor_gains: BTreeMap<Id, AtomicU32>,
    gates: BTreeMap<Id, AtomicU64>,
    layers: BTreeMap<Id, LayerReadout>,
    saturators: BTreeMap<Id, AtomicU64>,
    multiband: BTreeMap<Id, AtomicU64>,
    vocoders: BTreeMap<Id, vocoder::Snapshot>,
    auto_filters: BTreeMap<Id, AtomicU64>,
}

impl Published {
    pub fn compressor_reduction(&self) -> impl Iterator<Item = (Id, f32)> + '_ {
        self.compressor_gains.iter().filter_map(|(&id, gain)| {
            let bits = gain.load(Relaxed);
            (bits != NO_REDUCTION_READING).then(|| {
                (
                    id,
                    (20. * f32::from_bits(bits).max(f32::MIN_POSITIVE).log10()).abs(),
                )
            })
        })
    }

    pub fn gates(&self) -> impl Iterator<Item = (Id, GateReading)> + '_ {
        self.gates.iter().filter_map(|(&id, slot)| {
            GateReading::unpack(slot.load(Relaxed)).map(|reading| (id, reading))
        })
    }

    pub fn envelopes(&self) -> impl Iterator<Item = (Id, Vec<f32>)> + '_ {
        self.envelopes
            .iter()
            .filter_map(|(&id, snapshot)| Some((id, snapshot.read()?)))
    }

    pub fn programme(&self) -> Option<(MasterReading, bool)> {
        self.programme.read()
    }

    pub fn master(&self) -> MeterReading {
        self.master.read()
    }
    pub fn signal(&self, id: Id) -> MeterReading {
        self.signals[&id].read()
    }
    pub fn voices(&self, id: Id) -> u32 {
        self.voices[&id].load(Relaxed)
    }
    pub fn take_layer_activity(&self) -> impl Iterator<Item = (Id, u64)> + '_ {
        self.layers.iter().map(|(&id, layers)| (id, layers.take()))
    }
    pub fn signals(&self) -> impl Iterator<Item = Id> + '_ {
        self.signals.keys().copied()
    }
    pub fn modulation(&self) -> impl Iterator<Item = (Id, crate::ModulationReading)> + '_ {
        self.modulation
            .iter()
            .filter_map(|(&id, s)| Some((id, s.read()?)))
    }
    pub fn lfo_phases(&self) -> impl Iterator<Item = (Id, f64)> + '_ {
        self.lfo_phases.iter().filter_map(|(&id, slot)| {
            let phase = f64::from_bits(slot.load(Relaxed));
            phase.is_finite().then_some((id, phase))
        })
    }

    pub fn instruments(&self) -> impl Iterator<Item = Id> + '_ {
        self.voices.keys().copied()
    }
    pub fn auto_filters(&self) -> impl Iterator<Item = (Id, AutoFilterResponse)> + '_ {
        self.auto_filters
            .iter()
            .filter_map(|(&id, slot)| Some((id, AutoFilterResponse::unpack(slot.load(Relaxed))?)))
    }

    pub fn multiband(&self) -> impl Iterator<Item = (Id, MultibandReading)> + '_ {
        self.multiband.iter().filter_map(|(&id, slot)| {
            let packed = slot.load(Relaxed);
            (packed != 0).then(|| {
                (
                    id,
                    std::array::from_fn(|i| {
                        let value = (packed >> (16 * i)) as i16;
                        f32::from(value) / 100.
                    }),
                )
            })
        })
    }

    pub fn vocoders(&self) -> impl Iterator<Item = (Id, VocoderReading)> + '_ {
        self.vocoders
            .iter()
            .filter_map(|(&id, slot)| slot.read().map(|reading| (id, reading)))
    }

    pub fn saturators(&self) -> impl Iterator<Item = (Id, SaturatorReading)> + '_ {
        self.saturators.iter().filter_map(|(&id, slot)| {
            let packed = slot.load(Relaxed);
            (packed != 0).then(|| {
                (
                    id,
                    SaturatorReading {
                        shaper_peak: f32::from_bits(packed as u32),
                        change_db: f32::from_bits((packed >> 32) as u32),
                    },
                )
            })
        })
    }
}

#[derive(Default, Clone, Copy)]
struct Peak {
    values: [f32; 2],
    until: [u64; 2],
    clip: u8,
}

impl Peak {
    fn update(&mut self, frames: &[Frame], start: u64, rate: u64, out: &Readout) {
        for (index, frame) in frames.iter().enumerate() {
            let time = start + index as u64 + 1;
            for (i, sample) in frame.iter().enumerate() {
                let value = sample.abs();
                if value > 1. {
                    self.clip |= 1 << i
                }
                if value >= self.values[i] || time >= self.until[i] {
                    self.values[i] = value;
                    self.until[i] = time + rate;
                }
            }
        }
        for i in 0..2 {
            if frames.is_empty() && start >= self.until[i] {
                self.values[i] = 0.
            }
            out.peak[i].store(self.values[i].to_bits(), Relaxed);
        }
        out.clip.store(self.clip, Relaxed);
    }

    fn reset_clip(&mut self, out: &Readout) {
        self.clip = 0;
        out.clip.store(0, Relaxed);
    }
}

#[derive(Default)]
struct ReductionHold {
    gain: Option<f32>,
    until: u64,
}

impl ReductionHold {
    fn update(&mut self, gain: Option<f32>, now: u64, rate: u64) -> u32 {
        if let Some(gain) = gain {
            if self.gain.is_none_or(|held| gain < held) || now >= self.until {
                self.gain = Some(gain);
                self.until = now + rate / 12;
            }
        } else {
            self.gain = None;
        }
        self.gain.map_or(NO_REDUCTION_READING, f32::to_bits)
    }
}

pub(crate) struct Levels {
    published: Arc<Published>,
    master: Peak,
    programme: MasterMeter,
    dirty: bool,
    held: bool,
    end_of_run: bool,
    monitoring: bool,
    signals: BTreeMap<Id, Peak>,
    compressor_holds: BTreeMap<Id, ReductionHold>,
    rate: u64,
    now: u64,
}

impl Levels {
    pub fn new(project: &Project, rate: u32) -> Self {
        let mut published = Published::default();
        let mut compressor_holds = BTreeMap::new();
        for node in &project.nodes {
            if node.kind == NodeKind::Lfo {
                published
                    .lfo_phases
                    .insert(node.id, AtomicU64::new(f64::NAN.to_bits()));
            }
            if node.kind == NodeKind::Instrument && node.vst_instrument.is_none() {
                published.voices.insert(node.id, AtomicU32::new(0));
                if node.sampler.is_some() {
                    published.layers.insert(node.id, LayerReadout::default());
                }
            }
            if matches!(
                node.kind,
                NodeKind::Effect(Effect::Saturator) | NodeKind::Splitter
            ) {
                published.saturators.insert(node.id, AtomicU64::new(0));
            }
            if !node.disabled && node.kind == NodeKind::Effect(Effect::Vocoder) {
                published
                    .vocoders
                    .insert(node.id, vocoder::Snapshot::default());
            }
            if !node.disabled
                && (matches!(node.kind, NodeKind::Effect(effect) if effect.is_gate())
                    || (node.kind == NodeKind::Splitter && !node.midi_split.enabled))
            {
                published.gates.insert(node.id, AtomicU64::new(0));
            }
            if !node.disabled
                && (node.kind == NodeKind::Effect(Effect::Compressor)
                    || (node.kind == NodeKind::Splitter && !node.midi_split.enabled))
            {
                published
                    .compressor_gains
                    .insert(node.id, AtomicU32::new(NO_REDUCTION_READING));
                compressor_holds.insert(node.id, ReductionHold::default());
            }
            if matches!(
                node.kind,
                NodeKind::Effect(Effect::MultibandDynamics) | NodeKind::Splitter
            ) {
                published.multiband.insert(node.id, AtomicU64::new(0));
            }
            if matches!(
                node.kind,
                NodeKind::Effect(Effect::AutoFilter) | NodeKind::Splitter
            ) {
                published.auto_filters.insert(node.id, AtomicU64::new(0));
            }
        }
        let mut signals = BTreeMap::new();
        for connection in &project.connections {
            if connection.target.is_some() {
                published
                    .modulation
                    .insert(connection.id, modulation::Snapshot::default());
            } else if project
                .node(connection.from)
                .and_then(|n| n.output(connection.port))
                == Some(Signal::Audio)
            {
                published.signals.insert(connection.id, Readout::default());
                signals.insert(connection.id, Peak::default());
            }
        }
        published.envelopes = project
            .nodes
            .iter()
            .filter(|node| node.kind == NodeKind::EnvelopeFollower)
            .map(|node| (node.id, envelope::Snapshot::default()))
            .collect();
        Self {
            published: Arc::new(published),
            master: Peak::default(),
            programme: MasterMeter::new(rate),
            dirty: false,
            held: false,
            end_of_run: false,
            monitoring: false,
            signals,
            compressor_holds,
            rate: u64::from(rate),
            now: 0,
        }
    }

    pub fn published(&self) -> Arc<Published> {
        Arc::clone(&self.published)
    }

    pub fn reset_envelopes(&mut self) {
        for snapshot in self.published.envelopes.values() {
            snapshot.reset();
        }
    }

    pub fn reset_meter(&mut self) {
        self.programme.reset();
        self.dirty = true;
        self.end_of_run = false;
    }

    pub fn pause_interpolation(&mut self) {
        self.programme.pause();
        self.dirty = true;
    }

    pub fn start_meter(&mut self) {
        if self.end_of_run {
            self.reset_meter();
        }
    }

    pub fn finish_meter(&mut self) {
        self.end_of_run = true;
        self.dirty = true;
    }

    pub fn publish_meter(&mut self, playing: bool, held: bool) {
        if self.dirty || self.held != held || self.monitoring != playing {
            self.monitoring = playing;
            if !playing || held {
                self.programme.pause();
            }
            let reading = self.programme.reading();
            self.published.programme.publish(&reading, held);
            self.dirty = false;
            self.held = held;
        }
    }

    pub fn adopt(&mut self, old: &mut Self) {
        std::mem::swap(&mut self.programme, &mut old.programme);
        self.dirty = true;
        self.end_of_run = old.end_of_run;
        self.now = old.now;
        self.master = old.master;
        for (id, meter) in &mut self.signals {
            if let Some(previous) = old.signals.get(id) {
                *meter = *previous;
            }
        }
        self.idle(0);
    }

    pub fn reset_clip(&mut self) {
        self.master.reset_clip(&self.published.master);
        for (&id, peak) in &mut self.signals {
            peak.reset_clip(&self.published.signals[&id])
        }
    }

    pub fn clear_layers(&self) {
        for layers in self.published.layers.values() {
            layers.pending.store(0, Relaxed);
            layers.current.store(0, Relaxed);
        }
    }

    pub fn idle(&mut self, frames: usize) {
        self.now += frames as u64;
        self.master
            .update(&[], self.now, self.rate, &self.published.master);
        for (&id, peak) in &mut self.signals {
            peak.update(&[], self.now, self.rate, &self.published.signals[&id]);
        }
        for (&id, hold) in &mut self.compressor_holds {
            self.published.compressor_gains[&id]
                .store(hold.update(None, self.now, self.rate), Relaxed);
        }
        // Preserve unobserved short hits even when a preview ends naturally.
        for layers in self.published.layers.values() {
            layers.current.store(0, Relaxed);
        }
        for count in self.published.voices.values() {
            count.store(0, Relaxed);
        }
        for reading in self
            .published
            .saturators
            .values()
            .chain(self.published.multiband.values())
            .chain(self.published.gates.values())
            .chain(self.published.auto_filters.values())
        {
            reading.store(0, Relaxed);
        }
        for reading in self.published.vocoders.values() {
            reading.publish(None);
        }
    }

    pub fn observe<'a>(&'a mut self, feed: &'a mut Feed) -> impl Observer + 'a {
        Taps { levels: self, feed }
    }
    pub fn now(&self) -> u64 {
        self.now
    }
}

struct Taps<'a> {
    levels: &'a mut Levels,
    feed: &'a mut Feed,
}

impl Observer for Taps<'_> {
    fn gate(&mut self, id: Id, reading: Option<GateReading>) {
        if let Some(slot) = self.levels.published.gates.get(&id) {
            slot.store(reading.map_or(0, GateReading::pack), Relaxed);
        }
    }

    fn auto_filter(&mut self, id: Id, response: Option<AutoFilterResponse>) {
        if let Some(slot) = self.levels.published.auto_filters.get(&id) {
            slot.store(response.map_or(0, AutoFilterResponse::pack), Relaxed);
        }
    }

    fn multiband(&mut self, id: Id, reading: Option<MultibandReading>) {
        if let Some(slot) = self.levels.published.multiband.get(&id) {
            // Publish all three signed centidecibel readings together.
            let packed = reading.map_or(0, |reading| {
                reading
                    .into_iter()
                    .enumerate()
                    .fold(1_u64 << 63, |bits, (i, db)| {
                        bits | (u64::from((db * 100.).round() as i16 as u16) << (16 * i))
                    })
            });
            slot.store(packed, Relaxed);
        }
    }

    fn vocoder(&mut self, id: Id, reading: Option<VocoderReading>) {
        if let Some(slot) = self.levels.published.vocoders.get(&id) {
            slot.publish(reading);
        }
    }
    fn saturator(&mut self, id: Id, reading: Option<SaturatorReading>) {
        if let Some(slot) = self.levels.published.saturators.get(&id) {
            let packed = reading.map_or(0, |reading| {
                u64::from(reading.shaper_peak.to_bits())
                    | (u64::from(reading.change_db.to_bits()) << 32)
            });
            slot.store(packed, Relaxed);
        }
    }
    fn cable(&mut self, id: Id, frames: &[Frame]) {
        let l = &mut self.levels;
        l.signals
            .get_mut(&id)
            .unwrap()
            .update(frames, l.now, l.rate, &l.published.signals[&id]);
        self.feed.offer(Some(id), l.now, frames);
    }
    fn equalizer_selected(&self, id: Id) -> bool {
        self.feed.equalizer_selected(id)
    }
    fn equalizer(
        &mut self,
        id: Id,
        before: &[Frame],
        after: &[Frame],
        bands: &[(Id, usize)],
        movement: impl Fn(usize) -> f64,
    ) {
        self.feed
            .equalizer(id, self.levels.now, before, after, bands, movement);
    }
    fn envelope(&mut self, id: Id, values: impl ExactSizeIterator<Item = f32>) {
        self.levels.published.envelopes[&id].publish(values, self.levels.rate as u32);
    }

    fn lfo_phase(&mut self, id: Id, phase: f64) {
        self.levels.published.lfo_phases[&id].store(phase.to_bits(), Relaxed);
    }

    fn modulation(&mut self, id: Id, reading: crate::ModulationReading) {
        self.levels.published.modulation[&id].publish(reading);
    }
    fn layers(&mut self, id: Id, mask: u64, starts: u64) {
        self.levels.published.layers[&id].publish(mask, starts);
    }
    fn voices(&mut self, id: Id, count: u32) {
        self.levels.published.voices[&id].store(count, Relaxed);
    }
    fn compressor(&mut self, id: Id, gain: Option<f32>) {
        let levels = &mut self.levels;
        if let Some(hold) = levels.compressor_holds.get_mut(&id) {
            levels.published.compressor_gains[&id]
                .store(hold.update(gain, levels.now, levels.rate), Relaxed);
        }
    }
    fn programme(&mut self, frames: &[Frame], reduction: Option<&[f32]>) {
        self.levels.programme.push_with_reduction(frames, reduction);
        self.levels.dirty = true;
    }
    fn master(&mut self, frames: &[Frame]) {
        let l = &mut self.levels;
        l.master.update(frames, l.now, l.rate, &l.published.master);
        self.feed.offer(None, l.now, frames);
        l.now += frames.len() as u64;
    }
}
