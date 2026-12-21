//! Prepare a score independently of processor state. Routing edits build a new
//! plan. Notes, controls and tempo can instead swap scores at a block boundary.
use super::{Parameters, voices::Part};
use crate::{
    EngineError,
    clock::Clock,
    schedule::{Sequence, Track},
};
use diva_domain::{Id, NodeKind, Param, Port, Project, Signal, Target, Time};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(PartialEq, Clone)]
pub(crate) struct Topology {
    pub(super) project: Id,
    nodes: Vec<(Id, NodeKind, Option<Id>)>,
    cables: Vec<(Id, Id, Port, Id, u8)>,
}

impl Topology {
    pub fn new(p: &Project) -> Self {
        Self {
            project: p.id,
            nodes: p
                .nodes
                .iter()
                .map(|n| (n.id, n.kind, n.patch.as_ref().map(|patch| patch.id)))
                .collect(),
            cables: p
                .connections
                .iter()
                .map(|c| (c.id, c.from, c.port, c.to, c.input))
                .collect(),
        }
    }
}

pub(super) struct Route {
    pub id: Id,
    pub source: usize,
    pub port: Port,
    pub tap: bool,
    pub parameters: Parameters,
}

pub(super) struct Operation {
    pub id: Id,
    pub incoming: Vec<Route>,
    pub controls: Parameters,
    pub part: Option<Box<Part>>,
    pub audible: Audibility,
}

impl Operation {
    pub fn audible(&self, frame: u64) -> bool {
        self.audible.at(frame)
    }
}

#[derive(Default)]
pub(super) struct Audibility(Vec<(u64, bool)>);

impl Audibility {
    fn new(
        project: &Project,
        id: Id,
        switches: &[Time],
        clock: Clock,
    ) -> Result<Self, EngineError> {
        let mut events = Vec::new();
        for &time in switches {
            events.push((clock.at(time)?, project.audible(id, time)));
        }
        Ok(Self(events))
    }

    pub fn at(&self, frame: u64) -> bool {
        let index = self.0.partition_point(|&(start, _)| start <= frame);
        index == 0 || self.0[index - 1].1
    }

    pub fn next_switch(&self, frame: u64) -> Option<u64> {
        let next = self.0.partition_point(|&(start, _)| start <= frame);
        self.0.get(next).map(|event| event.0)
    }
}

pub(super) struct Audition {
    pub destinations: Vec<usize>,
    pub controls: Parameters,
    pub audible: Audibility,
}

pub(crate) struct Score {
    pub topology: Topology,
    pub clock: Clock,
    pub rate: u32,
    pub end: u64,
    pub loop_range: Option<(u64, u64)>,
    pub(super) ops: Vec<Operation>,
    pub(super) activity: super::activity::Activity,
    pub(super) click: Option<super::metronome::Click>,
    pub(super) audition: BTreeMap<Id, Audition>,
}

impl Score {
    pub fn midi(&self) -> std::sync::Arc<super::MidiScreen> {
        self.activity.screen()
    }

    pub fn new(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Self, EngineError> {
        if let Some(req) = project.requirements.first() {
            return Err(EngineError::Dependency(req.name.clone()));
        }
        let clock = Clock::new(project, rate)?;
        let mut sequence = Sequence::compile(project)?;
        if let Some((start, end)) = range {
            for notes in sequence.gates.values_mut() {
                notes.retain(|n| n.start >= start && n.start < end);
            }
        }
        let end = clock.at(project.length)?;
        let loop_range = if project.loop_range.enabled && range.is_none() {
            let (start, end) = (
                clock.at(project.loop_range.start)?,
                clock.at(project.loop_range.end)?,
            );
            if start >= end {
                return Err(EngineError::InvalidRange);
            }
            Some((start, end))
        } else {
            None
        };
        let order = project.topological_order()?;
        let mut live = HashSet::from([project.master().id]);
        for &id in order.iter().rev() {
            if live.contains(&id) {
                live.extend(
                    project
                        .connections
                        .iter()
                        .filter(|c| c.to == id)
                        .map(|c| c.from),
                );
            }
        }
        let mut switches: Vec<Time> = project
            .curves
            .iter()
            .filter(|curve| {
                matches!(curve.target, Target::Node(_, Param::Mute | Param::Solo))
                    && curve.override_value.is_none()
            })
            .flat_map(|curve| curve.points.iter().map(|p| p.time))
            .collect();
        switches.push(Time::ZERO);
        switches.sort_unstable();
        switches.dedup();

        let mut slots = BTreeMap::new();
        let mut event_frames = Vec::new();
        let mut ops = Vec::new();
        let mut audition = BTreeMap::new();
        let mut ancestors: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
        for id in order.into_iter().filter(|id| live.contains(id)) {
            let node = project.node(id).unwrap();
            let mut feeds = project.connections.iter().filter(|c| c.to == id);
            if node.kind.output(Port::Out) == Some(Signal::Midi) {
                let sources = if node.kind == NodeKind::Oscillator {
                    audition.insert(
                        id,
                        Audition {
                            destinations: Vec::new(),
                            controls: Parameters::node(project, node, clock)?,
                            audible: Audibility::new(project, id, &switches, clock)?,
                        },
                    );
                    BTreeSet::from([id])
                } else {
                    feeds
                        .flat_map(|c| ancestors[&c.from].iter().copied())
                        .collect()
                };
                ancestors.insert(id, sources);
                continue;
            }
            let mut incoming = Vec::new();
            let mut audible = Audibility::default();
            let mut part = None;
            if node.kind == NodeKind::Instrument {
                let gates = feeds
                    .next()
                    .map(|c| {
                        for source in &ancestors[&c.from] {
                            audition
                                .get_mut(source)
                                .unwrap()
                                .destinations
                                .push(ops.len());
                        }
                        sequence.gates[&c.from].as_slice()
                    })
                    .unwrap_or_default();
                let track = Track::prepare(gates, clock)?;
                event_frames.extend(track.events.iter().map(|event| event.frame));
                part = Some(Box::new(Part::new(track)));
                audible = Audibility::new(project, id, &switches, clock)?;
            } else {
                for cable in feeds {
                    incoming.push(Route {
                        id: cable.id,
                        source: slots[&cable.from],
                        port: cable.port,
                        tap: cable.controls.contains_key(&Param::Tap),
                        parameters: Parameters::connection(project, cable, clock)?,
                    });
                }
            }
            slots.insert(id, ops.len());
            ops.push(Operation {
                id,
                incoming,
                part,
                audible,
                controls: Parameters::node(project, node, clock)?,
            });
        }
        let activity = if range.is_none() {
            super::activity::Activity::new(&sequence, clock)?
        } else {
            Default::default()
        };
        event_frames.extend(activity.frames());
        event_frames.sort_unstable();
        crate::schedule::check_density(&event_frames, |&at| at)?;
        Ok(Self {
            activity,
            clock,
            rate,
            end,
            loop_range,
            ops,
            audition,
            click: (range.is_none() && project.metronome.enabled)
                .then(|| super::metronome::Click::new(project, rate)),
            topology: Topology::new(project),
        })
    }
}
