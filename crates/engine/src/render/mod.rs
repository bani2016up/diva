//! An editable project never enters the audio callback. A score describes when
//! and how to play. The plan holds the mutable, preallocated processor state.
mod activity;
mod contributions;
pub(crate) use activity::MidiScreen;
mod history;
mod hosted;
mod hosted_effect;
mod hosted_parameters;
mod listen;
pub use listen::EffectListen;
use listen::Monitor;
mod metronome;
mod modulation;
pub use modulation::ModulationReading;
mod multisample;
mod offline;
mod parameters;
mod player;
mod recordings;
pub(crate) use recordings::Recordings;
mod score;
mod short_loop;
mod synth;
pub use synth::inspect_synth;
mod voices;
pub use offline::Offline;
pub use parameters::control_value_at;
pub(crate) use parameters::{Parameters, is_ramped_gain};
pub use player::Player;
pub(crate) use score::{Score, Topology};
pub use score::{validate_convolution_memory, validate_schedule};

#[cfg(test)]
use crate::Instrument;
use crate::dsp::master_limiter::MasterLimiter;
use crate::dsp::{
    DelayLine, EffectUnit, EffectValues, Frame, RhythmTiming, Splitter, alignment, balance,
};
use crate::{BLOCK, EngineError, Sampler};
use diva_domain::{AudioInput, Effect, Id, Node, NodeKind, Param, Port, Project, Time};
use diva_vst3::{Instruments, Mode, Transport};
use score::Operation;
use std::collections::BTreeMap;
use std::path::PathBuf;
use voices::Voice;

/// Collected SFZ definitions by Instrument node ID and recordings by asset ID.
pub type PatchPaths = BTreeMap<Id, PathBuf>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("MIDI capacity exceeded. Playback paused and voices cleared.")]
    Overflow,
    #[error("A processor returned nonfinite audio. Playback paused.")]
    NonFinite,
    #[error("The prepared score belongs to a different graph.")]
    Topology,
    #[error("VST3 processing failed. Playback paused.")]
    Vst,
    #[error("VST3 latency changed. Start playback again to rebuild alignment.")]
    VstLatency,
}

/// Optional read-only taps receive the samples at their designated graph stages.
pub(crate) trait Observer {
    fn cable(&mut self, _id: Id, _frames: &[Frame]) {}
    fn voices(&mut self, _id: Id, _count: u32) {}
    fn compressor(&mut self, _id: Id, _gain: Option<f32>) {}
    fn gate(&mut self, _id: Id, _reading: Option<crate::GateReading>) {}
    fn lfo_phase(&mut self, _id: Id, _phase: f64) {}
    fn modulation(&mut self, _id: Id, _reading: ModulationReading) {}
    fn envelope(&mut self, _id: Id, _values: impl ExactSizeIterator<Item = f32>) {}
    fn layers(&mut self, _id: Id, _mask: u64, _starts: u64) {}
    fn master(&mut self, _frames: &[Frame]) {}
    fn programme(&mut self, _frames: &[Frame], _reduction: Option<&[f32]>) {}
    fn equalizer_selected(&self, _id: Id) -> bool {
        false
    }
    fn equalizer(
        &mut self,
        _id: Id,
        _before: &[Frame],
        _after: &[Frame],
        _bands: &[(Id, usize)],
        _movement: impl Fn(usize) -> f64,
    ) {
    }
    fn saturator(&mut self, _id: Id, _reading: Option<crate::SaturatorReading>) {}
    fn auto_filter(&mut self, _id: Id, _response: Option<crate::AutoFilterResponse>) {}
    fn multiband(&mut self, _id: Id, _reading: Option<crate::MultibandReading>) {}
    fn vocoder(&mut self, _id: Id, _reading: Option<crate::VocoderReading>) {}
}
impl Observer for () {}

#[derive(Clone, Copy)]
pub(crate) struct Window<'a> {
    // At a score change, read one history ring using either musical clock.
    history: Option<(&'a history::History, &'a crate::clock::Clock)>,
    origin: Option<usize>,
    // Gain targets can look past the next transport boundary.
    loop_range: Option<&'a (u64, u64)>,
    delay: usize,
    start: u64,
    since: u64,
    moving: bool,
    // Output frames left before the exclusive end, including any pending delay.
    output_remaining: u64,
    // Audio frames advance during audition, independently of song time.
    rendered: u64,
}
impl Window<'_> {
    pub fn running(start: u64, since: u64) -> Self {
        Self {
            history: None,
            origin: None,
            loop_range: None,
            delay: 0,
            start,
            since,
            moving: true,
            output_remaining: u64::MAX,
            rendered: start.saturating_sub(since),
        }
    }
    pub fn frozen(at: u64) -> Self {
        Self {
            history: None,
            origin: None,
            loop_range: None,
            delay: 0,
            start: at,
            since: at,
            moving: false,
            output_remaining: u64::MAX,
            rendered: 0,
        }
    }
    fn ending_in(self, output_remaining: u64) -> Self {
        Self {
            output_remaining,
            ..self
        }
    }

    fn delayed(self, delay: usize, origin: Option<usize>) -> Self {
        Self {
            delay,
            origin,
            ..self
        }
    }

    fn preroll(self) -> usize {
        self.history
            .map_or(self.delay, |(h, _)| h.preroll(self.delay))
    }

    fn begins_cycle(self, offset: usize) -> bool {
        let Some((history, _)) = self.history else {
            return false;
        };
        if offset < self.delay {
            history.prior(self.delay - offset).is_some_and(|s| s.wrap)
        } else {
            offset == self.delay && history.wrapping
        }
    }

    fn rhythm_timing(self, offset: usize) -> RhythmTiming {
        RhythmTiming {
            preroll: offset < self.preroll(),
            loop_start: self.begins_cycle(offset),
            playing: self.advances(offset),
        }
    }

    fn advances(self, offset: usize) -> bool {
        if offset < self.delay {
            self.history
                .and_then(|(history, _)| history.prior(self.delay - offset))
                .is_some_and(|stamp| stamp.moving)
        } else {
            self.moving
        }
    }

    fn next_wrap(self) -> Option<(u64, std::ops::Range<u64>)> {
        let &(start, end) = self.loop_range?;
        if !self.moving || self.start >= end {
            return None;
        }
        let offset = (end - self.start).checked_add(self.delay as u64)?;
        Some((offset, start..end))
    }

    fn at(self, offset: usize) -> u64 {
        if offset < self.delay {
            self.history
                .and_then(|(history, clock)| {
                    history.position(self.delay - offset, self.origin, *clock)
                })
                .unwrap_or(self.start)
        } else if let Some((wrap, range)) = self.next_wrap()
            && offset as u64 >= wrap
        {
            range.start + (offset as u64 - wrap) % (range.end - range.start)
        } else if self.moving {
            self.start.saturating_add((offset - self.delay) as u64)
        } else {
            self.start
        }
    }
}

enum Stage {
    Transfer(Slot),
    Instrument(Option<Voice>),
    AudioPlayer,
    Modulator(Box<modulation::Generator>),
    Effect(EffectUnit),
    VstEffect(Box<hosted_effect::Effect>),
    Silent,
    Splitter(Box<Splitter>),
    Blender,
    Master,
}
impl Stage {
    fn latency(&self) -> usize {
        match self {
            Self::Transfer(slot) => slot.latency,
            Self::Instrument(Some(Voice::Vst(plugin))) => plugin.latency(),
            Self::Effect(fx) => fx.latency(),
            Self::VstEffect(fx) => fx.latency(),
            Self::Splitter(s) => s.latency(),
            _ => 0,
        }
    }

    fn latency_change(&self) -> Option<diva_vst3::LatencyChange> {
        match self {
            Self::Transfer(slot) => slot.change.clone(),
            Self::Instrument(Some(Voice::Vst(plugin))) => Some(plugin.latency_change()),
            Self::VstEffect(fx) => Some(fx.latency_change()),
            _ => None,
        }
    }

    fn tail(&self) -> usize {
        match self {
            Self::Transfer(slot) => slot.tail,
            Self::VstEffect(fx) => fx.tail(),
            _ => 0,
        }
    }

    fn reset_on_loop(&mut self) {
        match self {
            Self::Effect(fx) => fx.reset_on_loop(),
            Self::Splitter(split) => split.reset_on_loop(),
            _ => self.reset(),
        }
    }

    fn owned_convolution_memory(&self) -> usize {
        match self {
            Self::Effect(effect) => effect.convolution_memory(),
            _ => 0,
        }
    }

    fn convolution_memory(&self) -> usize {
        match self {
            Self::Transfer(slot) => slot.convolution_memory,
            _ => self.owned_convolution_memory(),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Instrument(Some(voice)) => voice.reset(),
            Self::Effect(fx) => fx.reset(),
            Self::Modulator(source) => source.reset(),
            Self::VstEffect(fx) => fx.reset(),
            Self::Splitter(s) => s.reset(),
            _ => (),
        }
    }
}

struct Processing {
    stage: Stage,
    latency: usize,
    tail: usize,
    delays: Vec<DelayLine<Frame>>,
    control_delays: Vec<DelayLine<modulation::Sample>>,
    // A delayed detector may arrive after an audio source's native output.
    source_delays: Vec<DelayLine<Frame>>,
    main: [Frame; BLOCK],
    // Pre-Volume at Instruments, the signed remainder at Splitters.
    other: [Frame; BLOCK],
}

pub(crate) struct Plan {
    pub score: Score,
    states: Vec<Processing>,
    history: history::History,
    limiter: Option<Box<MasterLimiter>>,
    reduction: [f32; BLOCK],
    monitor: Option<Box<Monitor>>,
    has_convolution: bool,
    rendered: u64,
}

/// Identity to live processing slot. The compiler never borrows the live processor.
#[derive(Clone)]
pub(crate) struct Slot {
    index: usize,
    latency: usize,
    convolution_memory: usize,
    tail: usize,
    change: Option<diva_vst3::LatencyChange>,
}

impl Slot {
    pub fn latency_changed(&self) -> bool {
        self.change
            .as_ref()
            .is_some_and(diva_vst3::LatencyChange::pending)
    }
}

pub(crate) type Slots = BTreeMap<Id, Slot>;

pub(crate) struct PlanAssets<'a> {
    pub patches: &'a PatchPaths,
    pub recordings: &'a Recordings,
    pub staging_bytes: usize,
}

impl Plan {
    #[cfg(test)]
    pub fn new(
        project: &Project,
        patches: &PatchPaths,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Self, EngineError> {
        Self::with_instruments(project, patches, &Instruments::new(), rate, range)
    }

    fn with_instruments(
        project: &Project,
        patches: &PatchPaths,
        instruments: &Instruments,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Self, EngineError> {
        project.validate()?;
        let recordings = Recordings::prepare(project, patches, |_| None)?;
        Self::prepare(
            project,
            instruments,
            rate,
            range,
            &Slots::new(),
            PlanAssets {
                patches,
                recordings: &recordings,
                staging_bytes: crate::dsp::convolution::BUDGET,
            },
        )
    }

    pub fn prepare(
        project: &Project,
        instruments: &Instruments,
        rate: u32,
        range: Option<(Time, Time)>,
        reusable: &Slots,
        assets: PlanAssets<'_>,
    ) -> Result<Self, EngineError> {
        let PlanAssets {
            patches,
            recordings,
            staging_bytes,
        } = assets;
        let mode = if range.is_some() {
            Mode::Offline
        } else {
            Mode::Live
        };
        check_instruments(project, instruments, mode)?;
        for node in &project.nodes {
            if let Some(patch) = &node.patch
                && !patches.contains_key(&node.id)
            {
                return Err(EngineError::Dependency(patch.bank.clone()));
            }
        }
        let score = Score::with_audio(project, rate, range, recordings)?;
        Self::build(
            project,
            score,
            reusable,
            range.is_none(),
            (Some(patches), staging_bytes),
            |node| {
                if let Some(map) = &node.sampler {
                    let sampler = multisample::Multisample::new(map, recordings, rate)?;
                    Ok(Stage::Instrument(Some(Voice::Sampler(Box::new(sampler)))))
                } else if node.is_vst_hosted() {
                    let installed = &instruments[&node.id];
                    let requirement = project
                        .vst_requirement(node.id)
                        .expect("validated instance");
                    if node.kind == NodeKind::VstEffect {
                        let fx = hosted_effect::Effect::prepare(
                            installed,
                            node,
                            requirement,
                            mode,
                            rate,
                        )?;
                        Ok(Stage::VstEffect(Box::new(fx)))
                    } else {
                        let plugin =
                            hosted::Hosted::prepare(installed, node, requirement, mode, rate)?;
                        Ok(Stage::Instrument(Some(Voice::Vst(Box::new(plugin)))))
                    }
                } else if let Some(preset) = node.synth {
                    let synth = synth::PresetSynth::new(preset, rate)?;
                    Ok(Stage::Instrument(Some(Voice::Synth(Box::new(synth)))))
                } else if node.patch.is_some() {
                    let sampler = Sampler::load(&patches[&node.id], rate)?;
                    Ok(Stage::Instrument(Some(Voice::Sampler(Box::new(sampler)))))
                } else {
                    Ok(Stage::Instrument(None))
                }
            },
        )
    }

    #[cfg(test)]
    pub fn with_factory(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
        factory: impl FnMut(&Node) -> Result<Option<Box<dyn Instrument>>, EngineError>,
    ) -> Result<Self, EngineError> {
        Self::with_slots(project, rate, range, &Slots::new(), factory)
    }

    #[cfg(test)]
    pub fn with_slots(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
        reusable: &Slots,
        mut factory: impl FnMut(&Node) -> Result<Option<Box<dyn Instrument>>, EngineError>,
    ) -> Result<Self, EngineError> {
        Self::build(
            project,
            Score::new(project, rate, range)?,
            reusable,
            range.is_none(),
            (None, crate::dsp::convolution::BUDGET),
            |node| factory(node).map(|voice| Stage::Instrument(voice.map(Voice::Sampler))),
        )
    }

    fn build(
        project: &Project,
        score: Score,
        reusable: &Slots,
        live: bool,
        (patches, staging_bytes): (Option<&PatchPaths>, usize),
        mut factory: impl FnMut(&Node) -> Result<Stage, EngineError>,
    ) -> Result<Self, EngineError> {
        let rate = score.rate;
        let mut states: Vec<Processing> = Vec::with_capacity(score.ops.len());
        // Count all alignment buffers and the shared output clock before
        // allocating delay lines. Many routes can repeat one plugin's delay.
        let mut layouts = Vec::with_capacity(score.ops.len());
        let mut convolution = crate::dsp::convolution::Memory {
            graph: crate::dsp::convolution::BUDGET,
            staging: staging_bytes,
        };
        let mut needs_monitor = false;
        let mut budget = 128_usize * 1024 * 1024;
        let mut reserve = |bytes| -> Result<(), EngineError> {
            budget = budget.checked_sub(bytes).ok_or_else(|| {
                EngineError::Dependency(
                    "Latency compensation exceeds 128 MiB. Reduce parallel routes or choose a lower-latency plugin.".into(),
                )
            })?;
            Ok(())
        };
        for op in &score.ops {
            let node = project.node(op.id).unwrap();
            needs_monitor |= live && Monitor::supports(node.kind);
            let stage = if node.disabled {
                Stage::Silent
            } else if let Some(slot) = reusable.get(&node.id) {
                Stage::Transfer(slot.clone())
            } else {
                match node.kind {
                    NodeKind::Instrument | NodeKind::VstEffect => factory(node)?,
                    NodeKind::AudioPlayer => Stage::AudioPlayer,
                    kind if kind.output(Port::Out) == Some(diva_domain::Signal::Modulation) => {
                        Stage::Modulator(modulation::Generator::new(node, rate)?)
                    }
                    NodeKind::Effect(kind) => {
                        let unit = if let Some(response) = node.impulse_response {
                            let asset = project
                                .assets
                                .iter()
                                .find(|asset| asset.id == response.recording)
                                .expect("validated response asset");
                            let file = patches.and_then(|paths| paths.get(&asset.id)).ok_or_else(
                                || {
                                    EngineError::Dependency(format!(
                                        "Impulse response {}",
                                        asset.path
                                    ))
                                },
                            )?;
                            EffectUnit::capture_impulse(rate, response, asset, file, convolution)?
                        } else {
                            let choice = crate::dsp::compressor_lookahead(project, node)
                                .expect("validated lookahead");
                            let frames = crate::dsp::lookahead_frames(choice as f64, rate);
                            EffectUnit::with_lookahead(kind, rate, node.bands.len(), frames)
                        };
                        Stage::Effect(unit)
                    }
                    NodeKind::Splitter => {
                        Stage::Splitter(Box::new(Splitter::for_node(project, node, rate)))
                    }
                    NodeKind::Blender => Stage::Blender,
                    NodeKind::Master => Stage::Master,
                    _ => unreachable!("MIDI nodes compile into Instrument schedules"),
                }
            };
            convolution.staging -= stage.owned_convolution_memory();
            convolution.graph = convolution
                .graph
                .checked_sub(stage.convolution_memory())
                .ok_or_else(|| {
                    EngineError::Dependency(crate::dsp::convolution::MEMORY_LIMIT.into())
                })?;
            let mut paths: Vec<_> = op
                .incoming
                .iter()
                .map(|feed| {
                    if feed.disabled {
                        0
                    } else {
                        states[feed.source].latency
                    }
                })
                .collect();
            let native = stage.latency();
            paths.extend(
                op.modulation
                    .iter()
                    .map(|m| m.incoming_latency(&states, native)),
            );
            let (latency, mut delays) = alignment(&paths);
            delays.truncate(op.incoming.len());
            for (route, frames) in op.incoming.iter().zip(&mut delays) {
                // A disabled bus keeps its connection and silent meter.
                if route.disabled {
                    *frames = 0;
                }
                reserve(*frames * size_of::<Frame>())?;
            }
            let control_delays: Vec<_> = op
                .modulation
                .iter()
                .flat_map(|destination| destination.delay_lengths(&states, latency, native))
                .collect();
            for frames in &control_delays {
                reserve(*frames * size_of::<modulation::Sample>())?;
            }
            let buses = if !node.disabled && node.kind.is_audio_source() && latency != 0 {
                node.vst_instrument.as_ref().map_or(1, |v| v.outputs.len())
            } else {
                0
            };
            reserve(latency * buses * size_of::<Frame>())?;
            if node.kind == NodeKind::VstEffect {
                reserve(native * size_of::<Frame>())?;
            }
            let tail = tail(&op.incoming, &states, stage.tail(), rate as usize * 30);
            layouts.push((delays, control_delays, vec![latency; buses]));
            states.push(Processing {
                latency: if node.disabled { 0 } else { latency + native },
                tail: if node.disabled { 0 } else { tail },
                stage,
                delays: Vec::new(),
                control_delays: Vec::new(),
                source_delays: Vec::new(),
                main: [[0.; 2]; BLOCK],
                other: [[0.; 2]; BLOCK],
            });
        }
        let limiter = score
            .topology
            .master_limiter
            .then(|| Box::new(MasterLimiter::new(rate)));
        let graph_latency = states.last().expect("Master").latency;
        let limiter_latency = limiter.as_ref().map_or(0, |limiter| limiter.latency());
        let latency = graph_latency + limiter_latency;
        let mut origins: Vec<_> = score.vst_origins.iter().map(|&i| (i, 0)).collect();
        for (op, state) in score.ops.iter().zip(&states) {
            if let Some(origin) = op.origin {
                origins[origin].1 = origins[origin].1.max(state.latency);
            }
            for route in &op.incoming {
                if let Some(origin) = route.origin
                    && route.parameters.modulated(Param::Send)
                {
                    // A modulated Send reads after its alignment delay.
                    let input_latency = state.latency - state.stage.latency();
                    origins[origin].1 = origins[origin].1.max(input_latency);
                }
            }
        }
        for &(_, len) in &origins {
            reserve(len * size_of::<Time>())?;
        }
        // The meter also needs the limiter's lookahead. A monitor-only
        // detector can be later still, without delaying the audible mix.
        let longest_path = states
            .iter()
            .map(|state| state.latency)
            .fold(latency, usize::max);
        reserve(longest_path * size_of::<history::Stamp>() + latency * size_of::<f32>())?;
        if needs_monitor {
            reserve(size_of::<Monitor>() + latency * size_of::<Option<Frame>>())?;
        }
        for (state, (audio, control, source)) in states.iter_mut().zip(layouts) {
            state.delays = audio.into_iter().map(DelayLine::new).collect();
            state.control_delays = control.into_iter().map(DelayLine::new).collect();
            state.source_delays = source.into_iter().map(DelayLine::new).collect();
            if let Stage::VstEffect(fx) = &mut state.stage {
                fx.allocate_dry_delay();
            }
        }
        Ok(Self {
            score,
            history: history::History::new(latency, longest_path, &origins),
            limiter,
            reduction: [0.; BLOCK],
            monitor: needs_monitor.then(|| Box::new(Monitor::new(graph_latency, limiter_latency))),
            has_convolution: convolution.graph < crate::dsp::convolution::BUDGET,
            states,
            rendered: 0,
        })
    }

    pub fn owned_convolution_memory(&self) -> usize {
        self.states
            .iter()
            .map(|state| state.stage.owned_convolution_memory())
            .sum()
    }

    pub fn slots(&self) -> Slots {
        self.score
            .ops
            .iter()
            .zip(&self.states)
            .enumerate()
            .map(|(index, (op, state))| {
                (
                    op.id,
                    Slot {
                        index,
                        latency: state.stage.latency(),
                        convolution_memory: state.stage.convolution_memory(),
                        tail: state.stage.tail(),
                        change: state.stage.latency_change(),
                    },
                )
            })
            .collect()
    }

    fn drain_frames(&mut self, frame: u64) -> usize {
        if self.has_convolution {
            let limit = self.score.rate as usize * 30;
            // A score edit can move the final predelay without allocating a new
            // kernel. Recompute the serial/parallel tails at the frozen cursor.
            for (index, op) in self.score.ops.iter().enumerate() {
                let (prior, current) = self.states.split_at_mut(index);
                let state = &mut current[0];
                if matches!(state.stage, Stage::Silent) {
                    continue;
                }
                let own = match &state.stage {
                    Stage::Effect(fx) if fx.kind == Effect::ConvolutionReverb => {
                        let key = Param::ConvolutionPreDelay;
                        let delay = if op.controls.modulated(key) {
                            key.spec().max
                        } else {
                            op.controls.at(key, frame)
                        };
                        fx.convolution_tail(delay)
                    }
                    stage => stage.tail(),
                };
                state.tail = tail(&op.incoming, prior, own, limit);
            }
        }
        self.history.latency() + self.states.last().expect("Master").tail
    }

    fn activate(&mut self, old: &mut Self) {
        for state in &mut self.states {
            if let Stage::Transfer(slot) = &state.stage {
                let retired = &mut old.states[slot.index];
                std::mem::swap(&mut state.stage, &mut retired.stage);
            }
        }
    }

    pub fn reset(&mut self) {
        self.clear(false);
    }

    fn clear(&mut self, wrapping: bool) {
        self.rendered = 0;
        self.history.reset();
        self.history.wrapping = wrapping;
        if let Some(limiter) = &mut self.limiter {
            limiter.reset();
        }
        self.score.activity.reset();
        for (state, op) in self.states.iter_mut().zip(&mut self.score.ops) {
            state.reset(op, wrapping);
        }
    }

    fn wrap(&mut self) {
        self.release();
        if !self.history.has_delays() {
            self.clear(true);
            return;
        }
        // Keep queued samples alive. Each stage handles the loop boundary
        // when the first frame of the new cycle reaches its aligned output.
        self.score.activity.reset();
        self.history.wrapping = true;
        for (state, op) in self.states.iter_mut().zip(&mut self.score.ops) {
            if state.latency == 0 {
                if self.history.latency() == 0 {
                    // A delayed monitor branch must not change how an
                    // undelayed Master and its inputs restart at a wrap.
                    state.reset(op, true);
                } else {
                    state.stage.reset_on_loop();
                }
            }
        }
    }

    fn resume_gains(&mut self, window: Window) {
        let window = Window {
            history: Some((&self.history, &self.score.clock)),
            loop_range: self.score.loop_range.as_ref(),
            rendered: self.rendered,
            ..window
        };
        for (op, state) in self.score.ops.iter_mut().zip(&self.states) {
            op.controls
                .resume_gains(window.delayed(state.latency, op.origin), self.score.rate);
            for route in &mut op.incoming {
                route.parameters.resume_gains(
                    window.delayed(
                        if route.parameters.modulated(Param::Send) {
                            state.latency - state.stage.latency()
                        } else {
                            self.states[route.source].latency
                        },
                        route.origin,
                    ),
                    self.score.rate,
                );
            }
        }
    }

    fn release(&mut self) {
        for (state, op) in self.states.iter_mut().zip(&mut self.score.ops) {
            if let (Stage::Instrument(Some(synth)), Some(part)) = (&mut state.stage, &mut op.part) {
                part.release(synth);
            }
        }
    }

    /// The caller takes the old score back to the control thread for destruction.
    pub fn refresh(
        &mut self,
        next: &mut Score,
        from: u64,
        target: Option<Window>,
    ) -> Result<(), Fault> {
        if self.score.topology != next.topology
            || self.score.rate != next.rate
            || self.score.band_order
                != *next
                    .previous_band_order
                    .as_ref()
                    .unwrap_or(&next.band_order)
        {
            return Err(Fault::Topology);
        }
        for (index, changes) in &mut next.split_updates {
            let Stage::Splitter(split) = &mut self.states[*index].stage else {
                return Err(Fault::Topology);
            };
            split.update(changes);
        }
        // After the score swap, the retired score owns all displaced units.
        std::mem::swap(&mut self.score.split_updates, &mut next.split_updates);
        // An idle plan has no active notes or gains to transition from.
        let Some(window) = target else {
            self.swap_score(next);
            return Ok(());
        };
        let window = Window {
            history: Some((&self.history, &next.clock)),
            loop_range: next.loop_range.as_ref(),
            rendered: self.rendered,
            ..window
        };
        let previous = Window {
            history: Some((&self.history, &self.score.clock)),
            loop_range: self.score.loop_range.as_ref(),
            start: from,
            ..window
        };
        for ((new, old), state) in next
            .ops
            .iter_mut()
            .zip(&self.score.ops)
            .zip(&mut self.states)
        {
            new.controls.transition(
                &old.controls,
                previous.delayed(state.latency, old.origin).at(0),
                window.delayed(state.latency, new.origin),
                next.rate,
            );
            let input_latency = state.latency - state.stage.latency();
            for ((a, b), delay) in new
                .incoming
                .iter_mut()
                .zip(&old.incoming)
                .zip(&state.delays)
            {
                if a.disabled {
                    continue;
                }
                let source = if a.parameters.modulated(Param::Send) {
                    input_latency
                } else {
                    input_latency - delay.len()
                };
                a.parameters.transition(
                    &b.parameters,
                    previous.delayed(source, b.origin).at(0),
                    window.delayed(source, a.origin),
                    next.rate,
                );
            }
            if let (Stage::Instrument(Some(voice)), Some(a), Some(b)) =
                (&mut state.stage, &mut new.part, &old.part)
            {
                a.adopt(b, &self.score.activity, from, window.start, voice)?;
            }
        }
        next.activity
            .adopt(&self.score.activity, from, window.start)?;
        self.swap_score(next);
        Ok(())
    }

    fn swap_score(&mut self, next: &mut Score) {
        // Install the new band layout only after successful voice and
        // activity adoption. The previous score can still render on failure.
        for (index, change) in &mut next.eq_updates {
            match &mut self.states[*index].stage {
                Stage::Effect(fx) => fx.update_eq(change),
                Stage::Splitter(split) => split.update_eq(change),
                _ => unreachable!("prepared EQ revision"),
            }
        }
        // The retired score carries displaced filter memory off the callback.
        std::mem::swap(&mut self.score.eq_updates, &mut next.eq_updates);
        std::mem::swap(
            &mut self.score.previous_band_order,
            &mut next.previous_band_order,
        );
        std::mem::swap(&mut self.score, next);
    }

    pub fn process(
        &mut self,
        mut window: Window,
        out: &mut [Frame],
        observer: &mut impl Observer,
    ) -> Result<(), Fault> {
        debug_assert!(out.len() <= BLOCK);
        window.rendered = self.rendered;
        let transport = Transport {
            position: window.start,
            playing: window.moving,
            ..self.score.transport
        };
        let timed = Window {
            history: Some((&self.history, &self.score.clock)),
            ..window
        };
        for (i, op) in self.score.ops.iter_mut().enumerate() {
            let (sources, current) = self.states.split_at_mut(i);
            let state = &mut current[0];
            let tap = self
                .monitor
                .as_mut()
                .and_then(|m| m.tap(op.id, &op.controls, state.latency));
            let block = RenderBlock {
                window: timed,
                transport,
                len: out.len(),
                tap,
            };
            if let Err(fault) = state.render(op, sources, observer, block) {
                self.reset();
                out.fill([0.; 2]);
                return Err(fault);
            }
        }
        let master = self.states.last().expect("a validated plan ends at Master");
        self.rendered += out.len() as u64;
        out.copy_from_slice(&master.main[..out.len()]);
        let op = self.score.ops.last().expect("Master");
        let time = timed.delayed(master.latency, op.origin);
        let controls = &op.controls;
        if let Some(limiter) = &mut self.limiter {
            // Do not let unrequested synth or wet tail influence the last
            // exported or played samples that are still inside the lookahead.
            let input_len = window
                .output_remaining
                .saturating_sub(limiter.latency() as u64);
            for (i, sample) in out.iter_mut().enumerate() {
                let at = time.at(i);
                let input = if (i as u64) < input_len {
                    *sample
                } else {
                    [0.; 2]
                };
                let Some((frame, reduction)) = limiter.process(
                    input,
                    controls.at(Param::Limiter, at) == 1.,
                    controls.gain(Param::LimiterDrive, time, i),
                    controls.sample(Param::LimiterCeiling, time, i),
                    controls.sample(Param::LimiterRelease, time, i),
                ) else {
                    self.reset();
                    out.fill([0.; 2]);
                    return Err(Fault::NonFinite);
                };
                *sample = frame;
                self.reduction[i] = reduction;
            }
        }
        observer.master(out);
        if let Some(monitor) = &mut self.monitor {
            monitor.align(controls, time, out.len())?;
        }
        self.history.finish(window, &self.score, out.len());
        Ok(())
    }
}

fn tail(routes: &[score::Route], states: &[Processing], own: usize, limit: usize) -> usize {
    routes
        .iter()
        .filter(|feed| !feed.disabled)
        .map(|feed| states[feed.source].tail)
        .max()
        .unwrap_or(0)
        .saturating_add(own)
        .min(limit)
}

fn mix_source(
    op: &Operation,
    layout: crate::Layout,
    window: Window,
    frames: &mut [Frame],
    other: &mut [Frame],
    mut delay: Option<&mut DelayLine<Frame>>,
) {
    for (i, post) in frames.iter_mut().enumerate() {
        let at = window.at(i);
        if let Some(line) = &mut delay {
            *post = line.delay(*post, line.len());
        }
        let pre = if op.audible(at) {
            balance(*post, layout, op.controls.sample(Param::Pan, window, i))
        } else {
            [0.; 2]
        };
        other[i] = pre;
        let volume = op.controls.gain(Param::Volume, window, i);
        *post = pre.map(|v| v * volume);
    }
}

struct RenderBlock<'a> {
    window: Window<'a>,
    transport: Transport,
    len: usize,
    tap: Option<listen::Tap<'a>>,
}

impl Processing {
    fn reset(&mut self, op: &mut Operation, wrapping: bool) {
        if wrapping {
            self.stage.reset_on_loop();
        } else {
            self.stage.reset();
        }
        for delay in &mut self.control_delays {
            delay.reset();
        }
        for delay in self.delays.iter_mut().chain(&mut self.source_delays) {
            delay.reset();
        }
        if let Some(part) = &mut op.part {
            part.reset();
        }
        op.controls.reset();
        for route in &mut op.incoming {
            route.parameters.reset();
        }
    }

    fn render(
        &mut self,
        op: &mut Operation,
        sources: &[Self],
        observer: &mut impl Observer,
        block: RenderBlock<'_>,
    ) -> Result<(), Fault> {
        let RenderBlock {
            window,
            transport,
            len,
            tap,
        } = block;
        self.main[..len].fill([0.; 2]);
        if !op.modulation.is_empty() && len != 0 {
            self.modulate(op, sources, window, len, observer)?;
        }
        let mut sidechain = op.sidechain.then_some([[0.; 2]; BLOCK]);
        for (route, delay) in op.incoming.iter().zip(&mut self.delays) {
            let source = &sources[route.source];
            if route.disabled {
                observer.cable(route.id, &[[0.; 2]; BLOCK][..len]);
                continue;
            }
            let (main, other) = match (route.bus, &source.stage) {
                (Some(index), Stage::Instrument(Some(Voice::Vst(plugin)))) => {
                    let output = plugin.outputs.get(index).ok_or(Fault::Topology)?;
                    (&output.post, &output.pre)
                }
                (Some(_), _) => return Err(Fault::Topology),
                (None, _) => (&source.main, &source.other),
            };
            let modulated = route.parameters.modulated(Param::Send);
            let gain_time = window.delayed(
                source.latency + if modulated { delay.len() } else { 0 },
                route.origin,
            );
            let window = window.delayed(source.latency, route.origin);
            let target = match route.input {
                AudioInput::Program => &mut self.main,
                AudioInput::Sidechain => sidechain.as_mut().expect("connected sidechain"),
            };
            let mut observed = [[0.; 2]; BLOCK];
            for (i, frame) in observed[..len].iter_mut().enumerate() {
                let at = window.at(i);
                let secondary = route.port == Port::B
                    || (route.tap && route.parameters.at(Param::Tap, at) == 1.);
                let input = if secondary { other[i] } else { main[i] };
                let gain = route.parameters.gain(Param::Send, gain_time, i);
                // A modulated Send needs its aligned detector sample. Keep the
                // original pre-delay gain and meter timing for all other sends.
                let input = if modulated {
                    delay.delay(input, delay.len())
                } else {
                    input
                };
                *frame = input.map(|v| v * gain);
                let aligned = if modulated {
                    *frame
                } else {
                    delay.delay(*frame, delay.len())
                };
                target[i][0] += aligned[0];
                target[i][1] += aligned[1];
            }
            observer.cable(route.id, &observed[..len]);
        }
        let frames = &mut self.main[..len];
        let controls = &op.controls;
        let key = |i: usize| sidechain.as_ref().map(|frames| frames[i]);
        let output_time = window.delayed(self.latency, op.origin);
        match &mut self.stage {
            Stage::Transfer(_) => return Err(Fault::Topology),
            Stage::Instrument(Some(synth)) => {
                op.part
                    .as_mut()
                    .unwrap()
                    .render(synth, controls, window, frames)?;
                match synth {
                    Voice::Sampler(sampler) => {
                        mix_source(
                            op,
                            sampler.layout(),
                            output_time,
                            frames,
                            &mut self.other,
                            self.source_delays.first_mut(),
                        );
                        observer.voices(op.id, sampler.active_voices());
                        if let Some((mask, starts)) = sampler.take_layer_activity() {
                            observer.layers(op.id, mask, starts);
                        }
                    }
                    Voice::Synth(synth) => {
                        mix_source(
                            op,
                            synth.layout(),
                            output_time,
                            frames,
                            &mut self.other,
                            self.source_delays.first_mut(),
                        );
                        observer.voices(op.id, synth.active_voices());
                    }
                    Voice::Vst(plugin) => plugin.process(
                        op,
                        window,
                        output_time,
                        len,
                        transport,
                        &mut self.source_delays,
                    )?,
                }
            }
            Stage::Modulator(source) => {
                source.render(controls, output_time, frames)?;
                source.observe_envelope(op.id, len, observer);
                if let Some(phase) = source.lfo_phase() {
                    observer.lfo_phase(op.id, phase);
                }
            }
            Stage::VstEffect(fx) => {
                let input_time = window.delayed(self.latency - fx.latency(), op.origin);
                fx.process(frames, controls, input_time, output_time, transport)?;
            }
            Stage::AudioPlayer => {
                recordings::render(&op.regions, window, frames);
                mix_source(
                    op,
                    crate::Layout::Stereo,
                    output_time,
                    frames,
                    &mut self.other,
                    self.source_delays.first_mut(),
                );
            }
            Stage::Effect(fx) => {
                let observed = fx.kind == Effect::Eq && observer.equalizer_selected(op.id);
                let mut before = [[0.; 2]; BLOCK];
                if observed {
                    before[..len].copy_from_slice(frames);
                }
                let mut minimum = 1f32;
                for (i, sample) in frames.iter_mut().enumerate() {
                    if self.latency > 0 && output_time.begins_cycle(i) {
                        fx.wrap_wet();
                    }
                    let values = controls
                        .effect_values(output_time, i)
                        .with_monitor(tap, fx.kind, i)
                        .with_rhythm(fx.kind, output_time);
                    *sample = fx.process_keyed(
                        *sample,
                        key(i),
                        values,
                        values.value(Param::Bypass) == 1.,
                    );
                    minimum = fx.compressor_gain().map_or(1., |gain| minimum.min(gain));
                }
                if observed {
                    observer.equalizer(
                        op.id,
                        &before[..len],
                        frames,
                        controls.band_slots(),
                        |index| fx.eq_movement(index),
                    );
                }
                observer.compressor(op.id, fx.compressor_gain().map(|_| minimum));
                observer.saturator(op.id, fx.saturator());
                observer.gate(op.id, fx.gate());
                observer.multiband(op.id, fx.multiband());
                if fx.kind == Effect::Vocoder {
                    observer.vocoder(op.id, fx.vocoder());
                }
                observer.auto_filter(op.id, fx.auto_filter());
            }
            Stage::Splitter(split) => {
                let mut observed = observer.equalizer_selected(op.id);
                let mut before = [[0.; 2]; BLOCK];
                let mut minimum = 1f32;
                for (i, sample) in frames.iter_mut().enumerate() {
                    if self.latency > 0 && output_time.begins_cycle(i) {
                        split.wrap_wet();
                    }
                    let values = controls.effect_values(output_time, i);
                    let kind = Effect::SPLITTER[values.value(Param::Effect) as usize];
                    observed &= kind == Effect::Eq;
                    if observed {
                        before[i] = split.aligned_input(*sample);
                    }
                    let values = values
                        .with_monitor(tap, kind, i)
                        .with_rhythm(kind, output_time);
                    (*sample, self.other[i]) = split.process_keyed(
                        *sample,
                        key(i),
                        kind,
                        values,
                        values.value(Param::Bypass) == 1.,
                    );
                    minimum = split.compressor_gain().map_or(1., |gain| minimum.min(gain));
                }
                if observed {
                    observer.equalizer(
                        op.id,
                        &before[..len],
                        frames,
                        controls.band_slots(),
                        |index| split.eq_movement(index),
                    );
                }
                observer.compressor(op.id, split.compressor_gain().map(|_| minimum));
                observer.saturator(op.id, split.saturator());
                observer.gate(op.id, split.gate());
                observer.multiband(op.id, split.multiband());
                observer.auto_filter(op.id, split.auto_filter());
            }
            Stage::Master => {
                for (i, sample) in frames.iter_mut().enumerate() {
                    let gain = controls.gain(Param::Volume, output_time, i);
                    *sample = sample.map(|v| v * gain);
                }
            }
            Stage::Silent => frames.fill([0.; 2]),
            Stage::Instrument(None) | Stage::Blender => (),
        }
        if frames.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Fault::NonFinite);
        }
        Ok(())
    }
}

pub(crate) fn check_instruments(
    project: &Project,
    instruments: &Instruments,
    mode: Mode,
) -> Result<(), EngineError> {
    for req in &project.requirements {
        let Some(node) = project.vst_node(req) else {
            return Err(EngineError::Dependency(req.name.clone()));
        };
        if !node.disabled {
            let installed = instruments
                .get(&node.id)
                .ok_or_else(|| EngineError::Dependency(req.name.clone()))?;
            installed
                .check_node(node, req, mode)
                .map_err(|reason| match node.kind {
                    NodeKind::VstEffect => EngineError::VstEffect {
                        id: node.id,
                        name: node.name.clone(),
                        reason,
                    },
                    _ => EngineError::VstInstrument {
                        id: node.id,
                        name: node.name.clone(),
                        reason,
                    },
                })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod limiter_tests;

#[cfg(test)]
mod listen_tests;
