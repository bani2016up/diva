//! An editable project never enters the audio callback. A score describes when
//! and how to play. The plan holds the mutable, preallocated processor state.
mod activity;
mod contributions;
pub(crate) use activity::MidiScreen;
mod metronome;
mod offline;
mod parameters;
mod player;
mod score;
mod short_loop;
mod voices;
pub use offline::Offline;
pub use parameters::control_value_at;
pub(crate) use parameters::{Parameters, is_ramped_gain};
pub(crate) use player::Player;
pub use score::validate_schedule;
pub(crate) use score::{Score, Topology};

use crate::dsp::{DelayLine, EffectUnit, EffectValues, Frame, Splitter, alignment, balance};
use crate::{BLOCK, EngineError, Instrument, Sampler};
use diva_domain::{Effect, Id, Node, NodeKind, Param, Port, Project, Time};
use score::Operation;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A collected SFZ filename for each assigned Instrument, keyed by node identity.
pub type PatchPaths = BTreeMap<Id, PathBuf>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("MIDI capacity exceeded. Playback paused and voices cleared.")]
    Overflow,
    #[error("A processor returned nonfinite audio. Playback paused.")]
    NonFinite,
    #[error("The prepared score belongs to a different graph.")]
    Topology,
}

/// Analysis is optional and receives post-send and post-Master samples only.
pub(crate) trait Observer {
    fn cable(&mut self, _id: Id, _frames: &[Frame]) {}
    fn voices(&mut self, _id: Id, _count: u32) {}
    fn master(&mut self, _frames: &[Frame]) {}
    fn programme(&mut self, _frames: &[Frame]) {}
}
impl Observer for () {}

#[derive(Clone, Copy)]
pub(crate) struct Window {
    start: u64,
    since: u64,
    moving: bool,
    // Audio frames advance during audition, independently of song time.
    rendered: u64,
}
impl Window {
    pub fn running(start: u64, since: u64) -> Self {
        Self {
            start,
            since,
            moving: true,
            rendered: start.saturating_sub(since),
        }
    }
    pub fn frozen(at: u64) -> Self {
        Self {
            start: at,
            since: at,
            moving: false,
            rendered: 0,
        }
    }
    fn at(self, offset: usize) -> u64 {
        if self.moving {
            self.start.saturating_add(offset as u64)
        } else {
            self.start
        }
    }
}

enum Stage {
    Transfer(Slot),
    Instrument(Option<Box<dyn Instrument>>),
    Effect(EffectUnit),
    Splitter(Box<Splitter>),
    Blender,
    Master,
}
impl Stage {
    fn latency(&self) -> usize {
        match self {
            Self::Transfer(slot) => slot.latency,
            Self::Effect(fx) => fx.latency(),
            Self::Splitter(s) => s.latency(),
            _ => 0,
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Instrument(Some(voice)) => voice.reset(),
            Self::Effect(fx) => fx.reset(),
            Self::Splitter(s) => s.reset(),
            _ => (),
        }
    }
}

struct Processing {
    stage: Stage,
    latency: usize,
    delays: Vec<DelayLine<Frame>>,
    main: [Frame; BLOCK],
    // Pre-Volume at Instruments, the signed remainder at Splitters.
    other: [Frame; BLOCK],
}

pub(crate) struct Plan {
    pub score: Score,
    states: Vec<Processing>,
    rendered: u64,
}

/// Identity to live processing slot. The compiler never borrows the live processor.
#[derive(Clone, Copy)]
pub(crate) struct Slot {
    index: usize,
    latency: usize,
}
pub(crate) type Slots = BTreeMap<Id, Slot>;

impl Plan {
    pub fn new(
        project: &Project,
        patches: &PatchPaths,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Self, EngineError> {
        Self::prepare(project, patches, rate, range, &Slots::new())
    }

    pub fn prepare(
        project: &Project,
        patches: &PatchPaths,
        rate: u32,
        range: Option<(Time, Time)>,
        reusable: &Slots,
    ) -> Result<Self, EngineError> {
        for node in &project.nodes {
            if let Some(patch) = &node.patch
                && !patches.contains_key(&node.id)
            {
                return Err(EngineError::Dependency(patch.bank.clone()));
            }
        }
        Self::with_slots(project, rate, range, reusable, |node| {
            if node.patch.is_some() {
                let sampler = Sampler::load(&patches[&node.id], rate)?;
                Ok(Some(Box::new(sampler)))
            } else {
                Ok(None)
            }
        })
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

    pub fn with_slots(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
        reusable: &Slots,
        mut factory: impl FnMut(&Node) -> Result<Option<Box<dyn Instrument>>, EngineError>,
    ) -> Result<Self, EngineError> {
        let score = Score::new(project, rate, range)?;
        let mut states: Vec<Processing> = Vec::with_capacity(score.ops.len());
        for op in &score.ops {
            let node = project.node(op.id).unwrap();
            let stage = if let Some(&slot) = reusable.get(&node.id) {
                Stage::Transfer(slot)
            } else {
                match node.kind {
                    NodeKind::Instrument => Stage::Instrument(factory(node)?),
                    NodeKind::Effect(kind) => {
                        Stage::Effect(EffectUnit::new(kind, rate, node.bands.len()))
                    }
                    NodeKind::Splitter => {
                        Stage::Splitter(Box::new(Splitter::new(rate, node.bands.len())))
                    }
                    NodeKind::Blender => Stage::Blender,
                    NodeKind::Master => Stage::Master,
                    _ => unreachable!("MIDI nodes compile into Instrument schedules"),
                }
            };
            let paths: Vec<_> = op
                .incoming
                .iter()
                .map(|feed| states[feed.source].latency)
                .collect();
            let (latency, delays) = alignment(&paths);
            states.push(Processing {
                latency: latency + stage.latency(),
                stage,
                delays: delays.into_iter().map(DelayLine::new).collect(),
                main: [[0.; 2]; BLOCK],
                other: [[0.; 2]; BLOCK],
            });
        }
        Ok(Self {
            score,
            states,
            rendered: 0,
        })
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
                    },
                )
            })
            .collect()
    }

    fn activate(&mut self, old: &mut Self) {
        for state in &mut self.states {
            if let Stage::Transfer(slot) = state.stage {
                std::mem::swap(&mut state.stage, &mut old.states[slot.index].stage);
            }
        }
    }

    pub fn reset(&mut self) {
        self.rendered = 0;
        self.score.activity.reset();
        for (state, op) in self.states.iter_mut().zip(&mut self.score.ops) {
            state.stage.reset();
            for delay in &mut state.delays {
                delay.reset()
            }
            if let Some(part) = &mut op.part {
                part.reset()
            }
            op.controls.reset();
            for route in &mut op.incoming {
                route.parameters.reset()
            }
        }
    }

    fn resume_gains(&mut self, mut window: Window) {
        window.rendered = self.rendered;
        for op in &mut self.score.ops {
            op.controls.resume_gains(window, self.score.rate);
            for route in &mut op.incoming {
                route.parameters.resume_gains(window, self.score.rate);
            }
        }
    }

    fn release(&mut self) {
        for (state, op) in self.states.iter_mut().zip(&mut self.score.ops) {
            if let (Stage::Instrument(Some(synth)), Some(part)) = (&mut state.stage, &mut op.part) {
                part.release(synth.as_mut());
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
        if self.score.topology != next.topology || self.score.rate != next.rate {
            return Err(Fault::Topology);
        }
        // An idle plan has no active notes or gains to transition from.
        let Some(mut window) = target else {
            std::mem::swap(&mut self.score, next);
            return Ok(());
        };
        window.rendered = self.rendered;
        for ((new, old), state) in next
            .ops
            .iter_mut()
            .zip(&self.score.ops)
            .zip(&mut self.states)
        {
            new.controls
                .transition(&old.controls, from, window, next.rate);
            for (a, b) in new.incoming.iter_mut().zip(&old.incoming) {
                a.parameters
                    .transition(&b.parameters, from, window, next.rate);
            }
            if let (Stage::Instrument(Some(voice)), Some(a), Some(b)) =
                (&mut state.stage, &mut new.part, &old.part)
            {
                a.adopt(b, window.start, voice.as_mut())?;
            }
        }
        next.activity.adopt(&self.score.activity, window.start)?;
        std::mem::swap(&mut self.score, next);
        Ok(())
    }

    pub fn process(
        &mut self,
        mut window: Window,
        out: &mut [Frame],
        observer: &mut impl Observer,
    ) -> Result<(), Fault> {
        debug_assert!(out.len() <= BLOCK);
        window.rendered = self.rendered;
        for (i, op) in self.score.ops.iter_mut().enumerate() {
            let (sources, current) = self.states.split_at_mut(i);
            let state = &mut current[0];
            if let Err(fault) = state.render(op, sources, window, out.len(), observer) {
                self.reset();
                out.fill([0.; 2]);
                return Err(fault);
            }
        }
        let master = self.states.last().expect("a validated plan ends at Master");
        self.rendered += out.len() as u64;
        out.copy_from_slice(&master.main[..out.len()]);
        observer.master(out);
        Ok(())
    }
}

impl Processing {
    fn render(
        &mut self,
        op: &mut Operation,
        sources: &[Self],
        window: Window,
        len: usize,
        observer: &mut impl Observer,
    ) -> Result<(), Fault> {
        self.main[..len].fill([0.; 2]);
        for (route, delay) in op.incoming.iter().zip(&mut self.delays) {
            let source = &sources[route.source];
            let mut observed = [[0.; 2]; BLOCK];
            for (i, frame) in observed[..len].iter_mut().enumerate() {
                let at = window.at(i);
                let other = route.port == Port::B
                    || (route.tap && route.parameters.at(Param::Tap, at) == 1.);
                let input = if other {
                    source.other[i]
                } else {
                    source.main[i]
                };
                let gain = route.parameters.gain(Param::Send, window, i);
                *frame = input.map(|v| v * gain);
                let aligned = delay.delay(*frame, delay.len());
                self.main[i][0] += aligned[0];
                self.main[i][1] += aligned[1];
            }
            observer.cable(route.id, &observed[..len]);
        }
        let frames = &mut self.main[..len];
        let controls = &op.controls;
        match &mut self.stage {
            Stage::Transfer(_) => return Err(Fault::Topology),
            Stage::Instrument(Some(synth)) => {
                op.part
                    .as_mut()
                    .unwrap()
                    .render(synth.as_mut(), controls, window, frames)?;
                let layout = synth.layout();
                for (i, post) in frames.iter_mut().enumerate() {
                    let at = window.at(i);
                    let pre = if op.audible(at) {
                        balance(*post, layout, controls.at(Param::Pan, at))
                    } else {
                        [0.; 2]
                    };
                    self.other[i] = pre;
                    let volume = controls.gain(Param::Volume, window, i);
                    *post = pre.map(|v| v * volume);
                }
                observer.voices(op.id, synth.active_voices());
            }
            Stage::Effect(fx) => {
                for (i, sample) in frames.iter_mut().enumerate() {
                    let values = controls.effect_values(window, i);
                    *sample = fx.process(*sample, values, values.value(Param::Bypass) == 1.);
                }
            }
            Stage::Splitter(split) => {
                for (i, sample) in frames.iter_mut().enumerate() {
                    let values = controls.effect_values(window, i);
                    let kind = Effect::ALL[values.value(Param::Effect) as usize];
                    (*sample, self.other[i]) =
                        split.process(*sample, kind, values, values.value(Param::Bypass) == 1.);
                }
            }
            Stage::Master => {
                for (i, sample) in frames.iter_mut().enumerate() {
                    let gain = controls.gain(Param::Volume, window, i);
                    *sample = sample.map(|v| v * gain);
                }
            }
            Stage::Instrument(None) | Stage::Blender => (),
        }
        if frames.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Fault::NonFinite);
        }
        Ok(())
    }
}
