//! Prepare a score independently of processor state. Routing edits build a new
//! plan. Notes, controls and tempo can instead swap scores at a block boundary.
use super::{Parameters, voices::Part};
use crate::{
    EngineError,
    clock::Clock,
    schedule::{Sequence, Track, check_density, check_loop_density, expression},
};
use diva_domain::{AudioInput, Id, NodeKind, Param, Port, Project, Target, Time};
use std::collections::{BTreeMap, HashSet};

type CableTopology = (Id, Id, Port, Id, u8, Option<Target>);

#[derive(PartialEq, Clone)]
pub(crate) struct Topology {
    pub(super) project: Id,
    pub(super) master_limiter: bool,
    nodes: Vec<(Id, NodeKind, Option<Id>, bool)>,
    cables: Vec<CableTopology>,
    splitters: Vec<(Id, Option<usize>)>,
    compressor_lookaheads: Vec<(Id, Option<usize>)>,
}

impl Topology {
    pub fn same(a: &Project, b: &Project, rate: Option<u32>) -> bool {
        let first = Self::new(a, rate);
        first
            .splitters
            .iter()
            .chain(&first.compressor_lookaheads)
            .all(|(_, delay)| delay.is_some())
            && first == Self::new(b, rate)
    }

    fn new(p: &Project, rate: Option<u32>) -> Self {
        let mut connected = None;
        Self {
            compressor_lookaheads: p
                .nodes
                .iter()
                .filter(|n| n.audio_input(AudioInput::Sidechain.index()).is_some())
                .map(|n| (n.id, crate::dsp::compressor_lookahead(p, n)))
                .collect(),
            splitters: p
                .nodes
                .iter()
                .filter(|n| n.kind == NodeKind::Splitter)
                .map(|n| {
                    let delay = crate::dsp::split_choices(p, n).map(|choices| {
                        // Only the live controller needs an exact device latency.
                        let Some(rate) = rate else {
                            return 0;
                        };
                        let latency = choices
                            .into_iter()
                            .map(|effect| crate::dsp::technical_latency(effect, rate, 0))
                            .max()
                            .unwrap_or_default();
                        if latency == 0
                            || connected
                                .get_or_insert_with(|| live_inputs(p))
                                .contains(&n.id)
                        {
                            latency
                        } else {
                            // A pruned branch cannot affect the live alignment.
                            0
                        }
                    });
                    (n.id, delay)
                })
                .collect(),
            project: p.id,
            master_limiter: prepares_master_limiter(p),
            nodes: p
                .nodes
                .iter()
                .map(|n| {
                    (
                        n.id,
                        n.kind,
                        n.patch.as_ref().map(|patch| patch.id),
                        n.disabled,
                    )
                })
                .collect(),
            cables: p
                .connections
                .iter()
                .map(|c| (c.id, c.from, c.port, c.to, c.input, c.target))
                .collect(),
        }
    }
}

// Keep latency stable through automation and On/Bypass changes.
fn prepares_master_limiter(p: &Project) -> bool {
    let Some(master) = p.nodes.iter().find(|n| n.kind == NodeKind::Master) else {
        return false;
    };
    let active = |value| matches!(value, 1. | 2.);
    master
        .controls
        .get(&Param::Limiter)
        .copied()
        .is_some_and(active)
        || p.curve(Target::Node(master.id, Param::Limiter))
            .is_some_and(|curve| {
                active(curve.base)
                    || curve.override_value.is_some_and(active)
                    || curve.points.iter().any(|point| active(point.value))
            })
}

fn render_roots(project: &Project, monitoring: bool) -> HashSet<Id> {
    let mut roots = HashSet::from([project.master().id]);
    if monitoring {
        // Run free-standing clocks for their preview without making unused
        // audio detector branches take part in the live plan.
        let modulated: HashSet<_> = project
            .connections
            .iter()
            .filter(|edge| edge.target.is_some())
            .map(|edge| edge.to)
            .collect();
        roots.extend(
            project
                .nodes
                .iter()
                .filter(|n| n.kind == NodeKind::Lfo && !modulated.contains(&n.id))
                .map(|n| n.id),
        );
        // An Envelope Follower can display its input as soon as the tap is
        // connected, before its Modulation output has an audible destination.
        roots.extend(project.connections.iter().filter_map(|edge| {
            (edge.target.is_none() && project.node(edge.to)?.kind == NodeKind::EnvelopeFollower)
                .then_some(edge.to)
        }));
    }
    roots
}

fn live_inputs(p: &Project) -> HashSet<Id> {
    let mut pending: Vec<_> = render_roots(p, true).into_iter().collect();
    let mut seen = HashSet::new();
    while let Some(next) = pending.pop() {
        if seen.insert(next) {
            pending.extend(
                p.connections
                    .iter()
                    .filter(|c| c.to == next)
                    .map(|c| c.from),
            );
        }
    }
    seen
}

pub(super) struct Route {
    pub id: Id,
    pub source: usize,
    pub origin: Option<usize>,
    pub port: Port,
    pub input: AudioInput,
    pub bus: Option<usize>,
    pub disabled: bool,
    pub tap: bool,
    pub parameters: Parameters,
}

pub(super) struct Operation {
    pub id: Id,
    pub origin: Option<usize>,
    pub incoming: Vec<Route>,
    pub sidechain: bool,
    pub modulation: Vec<super::modulation::Destination>,
    pub controls: Parameters,
    pub part: Option<Box<Part>>,
    pub regions: Vec<super::recordings::Region>,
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
    /// Instrument operation index and pitches reachable from this source.
    pub destinations: Vec<(usize, u128)>,
    pub oscillator: Option<Parameters>,
    pub audible: Audibility,
}

/// Inspect playback edits without preparing samplers, DSP or display state.
pub fn validate_schedule(project: &Project, rate: u32) -> Result<(), EngineError> {
    // A window can extend the song beyond the representable output frame
    // range even when the project has no MIDI events.
    RoutedMidi::prepare(project, rate, None)?
        .clock
        .at(project.length)?;
    Ok(())
}

/// Preflight a candidate binding at the device rate using verified recording metadata.
pub fn validate_convolution_memory(
    project: &Project,
    rate: u32,
    info: impl Fn(Id) -> Option<crate::RecordingInfo>,
) -> Result<(), EngineError> {
    use crate::dsp::convolution::{BUDGET, MEMORY_LIMIT, memory_cost};
    let reachable = live_inputs(project);
    let mut budget = BUDGET;
    for node in &project.nodes {
        if let Some(response) = node.impulse_response
            && let Some(details) = info(response.recording)
            && let Ok(region) = response.region(details.frames, details.sample_rate)
        {
            let (_, bytes) = memory_cost(region.end - region.start, details.sample_rate, rate);
            let remaining = if reachable.contains(&node.id) {
                budget
            } else {
                BUDGET
            }
            .checked_sub(bytes)
            .ok_or_else(|| EngineError::Dependency(MEMORY_LIMIT.into()))?;
            if reachable.contains(&node.id) {
                budget = remaining;
            }
        }
    }
    Ok(())
}

/// One timed track per source. Each connected Instrument and each visible
/// MIDI stream consumes those events independently, so charge every copy.
struct RoutedMidi {
    clock: Clock,
    loop_range: Option<(u64, u64)>,
    order: Vec<Id>,
    sequence: Sequence,
    tracks: BTreeMap<Id, Track>,
    expression: BTreeMap<Id, expression::Prepared>,
}

impl RoutedMidi {
    fn prepare(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Self, EngineError> {
        let clock = Clock::new(project, rate)?;
        let loop_range = if range.is_none() {
            clock.loop_frames(project.loop_range)?
        } else {
            None
        };
        let mut sequence = Sequence::compile_at(project, Some(rate))?;
        if let Some((start, end)) = range {
            for notes in sequence.gates.values_mut() {
                notes.retain(|n| n.start >= start && n.start < end);
            }
        }
        let mut order = project.topological_order()?;
        let mut live = render_roots(project, range.is_none());
        let mut consumers = BTreeMap::<Id, usize>::new();
        for &id in order.iter().rev() {
            if !live.contains(&id) {
                continue;
            }
            let node = project.node(id).unwrap();
            if node.disabled {
                // Activity still tracks each MIDI source once. There is
                // no processor, Instrument track or audition destination.
                continue;
            }
            let instrument = node.kind == NodeKind::Instrument;
            for cable in project.connections.iter().filter(|c| c.to == id) {
                live.insert(cable.from);
                if instrument && cable.target.is_none() {
                    *consumers.entry(cable.midi_source()).or_default() += 1;
                }
            }
        }
        let master = project.master().id;
        order.retain(|id| *id != master && live.contains(id));
        // Master is a terminal node. The renderer copies the final slot.
        order.push(master);

        let mut tracks = BTreeMap::new();
        let mut expression = BTreeMap::new();
        let mut frames = Vec::new();
        let bounds = range
            .map(|(start, end)| Ok::<_, EngineError>((clock.at(start)?, clock.at(end)?)))
            .transpose()?;
        let mut releases = 0;
        for (&source, gates) in &sequence.gates {
            let copies =
                consumers.get(&source).copied().unwrap_or_default() + usize::from(range.is_none());
            if copies == 0 {
                continue;
            }
            let track = Track::prepare(gates, clock)?;
            for event in &track.events {
                frames.extend(std::iter::repeat_n(event.frame, copies));
                if let Some((start, end)) = loop_range
                    && event.velocity > 0
                    && (start..end).contains(&event.frame)
                    && event.end >= end
                {
                    releases += copies;
                }
            }
            let instruments = consumers.get(&source).copied().unwrap_or_default();
            if instruments != 0 {
                let controls = expression::Prepared::new(&sequence.expression[&source], clock)?;
                for change in controls.events() {
                    if bounds.is_none_or(|(start, end)| (start..end).contains(&change.at)) {
                        frames.extend(std::iter::repeat_n(change.at, instruments));
                    }
                }
                if controls
                    .lanes()
                    .any(|lane| matches!(lane, diva_domain::ExpressionLane::NotePressure(_)))
                {
                    for event in &track.events {
                        if event.velocity > 0
                            && controls
                                .before(
                                    diva_domain::ExpressionLane::NotePressure(event.pitch),
                                    event.frame,
                                )
                                .is_some()
                        {
                            // A new voice can post one more pressure event at its attack.
                            frames.extend(std::iter::repeat_n(event.frame, instruments));
                        }
                    }
                }
                if let Some((start, end)) = loop_range {
                    for lane in controls.lanes() {
                        if controls.before(lane, start).is_some() {
                            frames.extend(std::iter::repeat_n(start, instruments));
                        }
                        if controls
                            .before(lane, end)
                            .is_some_and(|value| value != lane.neutral())
                        {
                            releases += instruments;
                        }
                    }
                }
                expression.insert(source, controls);
            }
            tracks.insert(source, track);
        }
        frames.sort_unstable();
        check_density(&frames, |&at| at)?;
        if let Some(bounds) = loop_range {
            check_loop_density(&frames, bounds, releases)?;
            super::short_loop::check(project, &order, &sequence, &expression, clock, rate, bounds)?;
        }
        Ok(Self {
            clock,
            loop_range,
            order,
            sequence,
            tracks,
            expression,
        })
    }
}

pub(crate) struct Score {
    pub topology: Topology,
    pub clock: Clock,
    pub transport: diva_vst3::Transport,
    pub rate: u32,
    pub end: u64,
    pub loop_range: Option<(u64, u64)>,
    pub(super) ops: Vec<Operation>,
    pub(super) band_order: Vec<(Id, Id)>,
    pub(super) previous_band_order: Option<Vec<(Id, Id)>>,
    pub(super) eq_updates: Vec<(usize, crate::dsp::EqChange)>,
    pub(super) vst_origins: Vec<usize>,
    pub(super) split_updates: Vec<(usize, Vec<crate::dsp::SplitChange>)>,
    pub(super) activity: super::activity::Activity,
    pub(super) click: Option<super::metronome::Click>,
    pub(super) audition: BTreeMap<Id, Audition>,
}

impl Score {
    /// A score edit can add processors without changing the path delay.
    /// The control thread builds only those missing from the previous revision.
    pub fn revision(
        previous: &Project,
        project: &Project,
        rate: u32,
        recordings: &super::Recordings,
    ) -> Result<Self, EngineError> {
        let mut next = Self::with_audio(project, rate, None, recordings)?;
        for (index, op) in next.ops.iter().enumerate() {
            let node = project.node(op.id).expect("prepared operation");
            let prior = previous.node(op.id).expect("matching topology");
            if let Some(change) = crate::dsp::EqChange::prepare(prior, node) {
                next.eq_updates.push((index, change));
            }
            if node.kind != NodeKind::Splitter {
                continue;
            }
            let changes = crate::dsp::SplitChange::prepare(
                &crate::dsp::split_choices(previous, prior).expect("validated Splitter"),
                &crate::dsp::split_choices(project, node).expect("validated Splitter"),
                rate,
                node.bands.len(),
            );
            if !changes.is_empty() {
                next.split_updates.push((index, changes));
            }
        }
        let before = band_order(previous);
        if before != next.band_order {
            next.previous_band_order = Some(before);
        }
        Ok(next)
    }

    pub fn midi(&self) -> std::sync::Arc<super::MidiScreen> {
        self.activity.screen()
    }

    #[cfg(test)]
    pub fn new(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
    ) -> Result<Self, EngineError> {
        Self::with_audio(project, rate, range, &super::Recordings::default())
    }

    pub fn with_audio(
        project: &Project,
        rate: u32,
        range: Option<(Time, Time)>,
        recordings: &super::Recordings,
    ) -> Result<Self, EngineError> {
        if let Some(req) = project
            .requirements
            .iter()
            .find(|r| project.vst_node(r).is_none())
        {
            return Err(EngineError::Dependency(req.name.clone()));
        }
        let midi = RoutedMidi::prepare(project, rate, range)?;
        let clock = midi.clock;
        let end = clock.at(project.length)?;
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
        let mut ops = Vec::<Operation>::new();
        let mut vst_origins = Vec::new();
        let mut audition = BTreeMap::new();
        // For each output, compile which Oscillator pitches can reach it. A
        // Combiner merges masks to avoid auditioning a converging route twice.
        let mut ancestors: BTreeMap<Id, BTreeMap<Id, u128>> = BTreeMap::new();
        for id in midi.order {
            let node = project.node(id).unwrap();
            let mut feeds = project
                .connections
                .iter()
                .filter(|c| c.to == id && c.target.is_none());
            if node.emits_midi() {
                let mut sources = BTreeMap::new();
                if node.kind == NodeKind::Oscillator {
                    audition.insert(
                        id,
                        Audition {
                            destinations: Vec::new(),
                            oscillator: Some(Parameters::node(project, node, clock)?),
                            audible: Audibility::new(project, id, &switches, clock)?,
                        },
                    );
                    sources.insert(id, u128::MAX);
                } else {
                    for edge in feeds {
                        for (&source, &mask) in &ancestors[&edge.midi_source()] {
                            *sources.entry(source).or_default() |= mask;
                        }
                    }
                }
                if node.midi_split.enabled {
                    for group in &node.midi_split.groups {
                        let group_mask = group.mask();
                        ancestors.insert(
                            group.id,
                            sources
                                .iter()
                                .map(|(&source, &mask)| (source, mask & group_mask))
                                .collect(),
                        );
                        for mask in sources.values_mut() {
                            *mask &= !group_mask;
                        }
                    }
                }
                ancestors.insert(id, sources);
                continue;
            }
            let mut incoming = Vec::new();
            let audible = if node.kind.is_audio_source() {
                Audibility::new(project, id, &switches, clock)?
            } else {
                Audibility::default()
            };
            let mut part = None;
            let mut origin = None;
            let mut regions = Vec::new();
            if node.kind == NodeKind::Instrument {
                if !node.disabled {
                    let mut onsets = Box::default();
                    let mut expression = expression::Prepared::default();
                    if node.vst_instrument.is_some() && range.is_none() {
                        origin = Some(vst_origins.len());
                        vst_origins.push(ops.len());
                    }
                    let track = feeds
                        .next()
                        .map(|c| {
                            for (source, &mask) in &ancestors[&c.midi_source()] {
                                audition
                                    .get_mut(source)
                                    .unwrap()
                                    .destinations
                                    .push((ops.len(), mask));
                            }
                            if origin.is_some() {
                                onsets = midi.sequence.gates[&c.midi_source()]
                                    .iter()
                                    .map(|g| g.start)
                                    .collect();
                            }
                            expression = midi.expression[&c.midi_source()].clone();
                            midi.tracks[&c.midi_source()].clone()
                        })
                        .unwrap_or_default();
                    if node.sampler.is_some() {
                        audition.insert(
                            id,
                            Audition {
                                destinations: vec![(ops.len(), u128::MAX)],
                                oscillator: None,
                                audible: Audibility::new(project, id, &switches, clock)?,
                            },
                        );
                    }
                    part = Some(Box::new(Part::new(track, onsets, expression)));
                }
            } else if node.kind == NodeKind::AudioPlayer {
                regions = recordings.schedule(project, id, clock, rate, range)?;
            } else if !node.disabled {
                for cable in feeds {
                    let source = project.node(cable.from).unwrap();
                    incoming.push(Route {
                        id: cable.id,
                        source: slots[&cable.from],
                        origin: ops[slots[&cable.from]].origin,
                        port: cable.port,
                        input: node
                            .audio_input(cable.input)
                            .expect("validated audio input"),
                        bus: source.vst_bus(cable.port).map(|bus| bus.index as usize),
                        disabled: source.disabled,
                        tap: cable.controls.contains_key(&Param::Tap),
                        parameters: Parameters::connection(project, cable, clock)?,
                    });
                }
                // A branch carrying a single Instrument follows that Instrument's
                // exact attacks. A mix of distinct sources uses the shared clock.
                let mut sources = incoming
                    .iter()
                    .filter(|r| !r.disabled && r.input == AudioInput::Program)
                    .map(|r| r.origin);
                origin = sources
                    .next()
                    .flatten()
                    .filter(|&id| sources.all(|s| s == Some(id)));
            }
            let mut controls = Parameters::node(project, node, clock)?;
            let modulation = super::modulation::Destination::compile(
                project,
                node,
                &slots,
                &mut controls,
                &mut incoming,
                clock,
            )?;
            slots.insert(id, ops.len());
            ops.push(Operation {
                id,
                origin,
                sidechain: incoming
                    .iter()
                    .any(|route| route.input == AudioInput::Sidechain),
                incoming,
                modulation,
                part,
                regions,
                audible,
                controls,
            });
        }
        let activity = if range.is_none() {
            super::activity::Activity::new(&midi.sequence, midi.tracks)
        } else {
            Default::default()
        };
        Ok(Self {
            activity,
            clock,
            rate,
            end,
            loop_range: midi.loop_range,
            ops,
            vst_origins,
            audition,
            click: (range.is_none() && project.metronome.enabled)
                .then(|| super::metronome::Click::new(project, rate)),
            topology: Topology::new(project, Some(rate)),
            band_order: band_order(project),
            previous_band_order: None,
            eq_updates: Vec::new(),
            split_updates: Vec::new(),
            transport: diva_vst3::Transport {
                position: 0,
                playing: false,
                numerator: project.meter.beats,
                denominator: project.meter.denominator,
                tempo: project.bpm,
            },
        })
    }
}

fn band_order(project: &Project) -> Vec<(Id, Id)> {
    project
        .nodes
        .iter()
        .flat_map(|node| node.bands.iter().map(|band| (node.id, band.id)))
        .collect()
}
