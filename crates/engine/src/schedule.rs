//! Compile project-local MIDI into exact gates, preserving every live contribution
//! through a MIDI Combiner. The renderer never traverses the editable project.
use crate::{BLOCK, EngineError, clock::Clock};
use diva_domain::{Id, NodeKind, Param, Project, Target, Time};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MidiGate {
    pub pitch: u8,
    pub velocity: u8,
    /// Absolute, zero-based bars.
    pub start: f64,
    pub end: f64,
}

/// Logical outputs of Oscillator, MIDI Combiner and Arpeggiator nodes.
pub fn midi_preview(project: &Project) -> Result<BTreeMap<Id, Vec<MidiGate>>, EngineError> {
    Ok(Sequence::compile(project)?.preview())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub(crate) struct NoteKey {
    pub placement: Id,
    pub note: Id,
    // A fan-out may reach the same Combiner through two different arpeggiators.
    via: Option<Id>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct Contribution {
    key: NoteKey,
    start: Time,
    end: Time,
    velocity: u8,
}

#[derive(Clone, Debug)]
pub(crate) struct Gate {
    pub pitch: u8,
    pub velocity: u8,
    pub start: Time,
    pub end: Time,
    parts: Vec<Contribution>,
}

impl Gate {
    pub(crate) fn preview(&self) -> MidiGate {
        MidiGate {
            pitch: self.pitch,
            velocity: self.velocity,
            start: self.start.as_f64(),
            end: self.end.as_f64(),
        }
    }
}

pub(crate) struct Sequence {
    pub gates: BTreeMap<Id, Vec<Gate>>,
}

impl Sequence {
    pub fn compile(project: &Project) -> Result<Self, EngineError> {
        Self::compile_at(project, None)
    }

    pub fn compile_at(project: &Project, rate: Option<u32>) -> Result<Self, EngineError> {
        project.validate()?;
        let mut gates: BTreeMap<Id, Vec<Gate>> = BTreeMap::new();
        let mut switches: Vec<Time> = project
            .curves
            .iter()
            .filter(|c| {
                matches!(c.target, Target::Node(_, Param::Mute | Param::Solo))
                    && c.override_value.is_none()
            })
            .flat_map(|c| c.points.iter().map(|p| p.time))
            .collect();
        switches.sort_unstable();
        switches.dedup();
        for id in project.topological_order()? {
            let inputs = || project.connections.iter().filter(|c| c.to == id);
            let mut notes = match project.node(id).unwrap().kind {
                NodeKind::Oscillator => oscillator(project, id, &switches, rate)?,
                NodeKind::MidiCombiner => {
                    let mut feeds = inputs()
                        .flat_map(|c| gates[&c.from].iter().cloned().map(move |g| (c.input, g)))
                        .collect::<Vec<_>>();
                    feeds.sort_by_key(|(slot, n)| (n.pitch, n.start, *slot, n.parts[0].key.note));
                    merge(feeds)
                }
                NodeKind::Arpeggiator => {
                    let mut source = inputs()
                        .next()
                        .map(|c| gates[&c.from].clone())
                        .unwrap_or_default();
                    arpeggiate(project, id, &mut source)?;
                    source
                }
                _ => continue,
            };
            notes.sort_by_key(|g| (g.start, g.pitch));
            gates.insert(id, notes);
        }
        Ok(Self { gates })
    }

    pub fn preview(&self) -> BTreeMap<Id, Vec<MidiGate>> {
        self.gates
            .iter()
            .map(|(&id, notes)| {
                let preview = notes.iter().map(Gate::preview).collect();
                (id, preview)
            })
            .collect()
    }
}

fn oscillator(
    p: &Project,
    id: Id,
    switches: &[Time],
    rate: Option<u32>,
) -> Result<Vec<Gate>, EngineError> {
    let target = Target::Node(id, Param::VelocityScale);
    // Straight legacy timing stays musical. Curved velocities follow the
    // rounded attack frame shared by the device, audition and WAV export.
    let bend_rate = |time| {
        rate.filter(|_| {
            p.curve(target).is_some_and(|lane| {
                let at = lane.points.partition_point(|point| point.time <= time);
                at > 0 && at < lane.points.len() && lane.points[at - 1].bend != 0.
            })
        })
    };
    let mut notes = Vec::new();
    for placement in p.placements.iter().filter(|pl| pl.oscillator == id) {
        let pattern = p.pattern(placement.pattern).unwrap();
        let stop = placement
            .offset
            .checked_add(placement.duration.checked_mul(placement.rate)?)?;
        let position = |t: Time| {
            placement.start.checked_add(
                t.checked_sub(placement.offset)?
                    .checked_div(placement.rate)?,
            )
        };
        for note in &pattern.notes {
            if note.start < placement.offset || note.start >= stop {
                continue;
            }
            let start = position(note.start)?;
            if !p.audible(id, start) {
                continue;
            }
            let mut end = position(note.end().min(stop))?;
            let first = switches.partition_point(|&when| when <= start);
            for &when in &switches[first..] {
                if when >= end {
                    break;
                }
                if !p.audible(id, when) {
                    end = when;
                    break;
                }
            }
            let scale = crate::control_value_at(p, target, start, bend_rate(start)).unwrap();
            let velocity = scale_velocity(note.velocity, scale);
            let key = NoteKey {
                placement: placement.id,
                note: note.id,
                via: None,
            };
            let part = Contribution {
                key,
                start,
                end,
                velocity,
            };
            notes.push(Gate {
                pitch: note.pitch,
                velocity,
                start,
                end,
                parts: vec![part],
            });
        }
    }
    Ok(notes)
}

fn merge(feeds: Vec<(u8, Gate)>) -> Vec<Gate> {
    let mut out: Vec<Gate> = Vec::new();
    for (_, mut next) in feeds {
        if let Some(previous) = out.last_mut()
            && next.pitch == previous.pitch
            && next.start < previous.end
        {
            previous.end = previous.end.max(next.end);
            previous.parts.append(&mut next.parts);
        } else {
            out.push(next);
        }
    }
    // A MIDI fan-out can converge again. Do not duplicate the same contribution.
    for note in &mut out {
        if note.parts.len() > 1 {
            let mut seen = HashSet::new();
            note.parts.retain(|p| seen.insert(*p));
        }
    }
    out
}

fn arpeggiate(p: &Project, id: Id, notes: &mut [Gate]) -> Result<(), EngineError> {
    for group in notes.chunk_by_mut(|a, b| a.start == b.start) {
        let onset = group[0].start;
        if group.len() < 2 || p.value(Target::Node(id, Param::Bypass), onset) == Some(1.) {
            continue;
        }
        let shortest = group
            .iter()
            .map(|g| g.end)
            .min()
            .unwrap()
            .checked_sub(onset)?;
        let step = shortest.checked_div(Time::bars(group.len() as i64))?;
        if p.value(Target::Node(id, Param::Direction), onset) == Some(1.) {
            group.reverse();
        }
        let mut start = onset;
        for note in group {
            let end = start.checked_add(step)?;
            note.start = start;
            note.end = end;
            note.parts.retain_mut(|part| {
                part.key.via = Some(id);
                part.start = part.start.max(start);
                part.end = part.end.min(end);
                part.start < part.end
            });
            start = end;
        }
    }
    Ok(())
}

/// Maximum elementary MIDI transitions crossing one prepared 128-frame window.
pub const EVENT_BUDGET: usize = 4096;

pub(crate) fn check_density<T>(events: &[T], at: impl Fn(&T) -> u64) -> Result<(), EngineError> {
    if events
        .windows(EVENT_BUDGET + 1)
        .any(|window| at(&window[EVENT_BUDGET]) - at(&window[0]) < BLOCK as u64)
    {
        return Err(EngineError::Density {
            limit: EVENT_BUDGET,
        });
    }
    Ok(())
}

/// Check the periodic extension without unrolling loops or allocating per wrap.
/// The player releases remaining contributions after rendering the last frame.
pub(crate) fn check_loop_density(
    frames: &[u64],
    (start, end): (u64, u64),
    releases: usize,
) -> Result<(), EngineError> {
    let first = frames.partition_point(|&frame| frame < start);
    let last = frames.partition_point(|&frame| frame < end);
    let cycle = &frames[first..last];
    let count = cycle.len() + releases;
    if count == 0 {
        return Ok(());
    }
    let frame_at = |index: usize| {
        let frame = cycle.get(index % count).copied().unwrap_or(end - 1);
        u128::from(frame) + (index / count) as u128 * u128::from(end - start)
    };
    // At every possible starting phase, the 4097th event must fall outside
    // the same 128-frame window. Integer division includes all full cycles.
    if (0..count).any(|i| frame_at(i + EVENT_BUDGET) - frame_at(i) < BLOCK as u128) {
        return Err(EngineError::Density {
            limit: EVENT_BUDGET,
        });
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Event {
    /// Index in the logical MIDI stream, shared by every overlapping contribution.
    pub gate: usize,
    pub frame: u64,
    pub pitch: u8,
    /// Zero marks Note Off.
    pub velocity: u8,
    pub key: NoteKey,
    pub first: u64,
    pub end: u64,
}

#[derive(Clone, Default)]
pub(crate) struct Track {
    pub events: Vec<Event>,
    pub max_held: usize,
}

impl Track {
    pub fn prepare(gates: &[Gate], clock: Clock) -> Result<Self, EngineError> {
        let mut track = Self::default();
        for (index, gate) in gates.iter().enumerate() {
            let first = clock.at(gate.start)?;
            for contribution in &gate.parts {
                let frame = clock.at(contribution.start)?;
                let end = clock
                    .at(contribution.end)?
                    .max(frame.checked_add(1).ok_or(EngineError::Timing)?);
                let velocity = if frame == first {
                    gate.velocity
                } else {
                    contribution.velocity
                };
                let on = Event {
                    gate: index,
                    frame,
                    pitch: gate.pitch,
                    velocity,
                    key: contribution.key,
                    first,
                    end,
                };
                track.events.push(on);
                track.events.push(Event {
                    frame: end,
                    velocity: 0,
                    ..on
                });
            }
        }
        track
            .events
            .sort_by_key(|e| (e.frame, e.velocity > 0, e.pitch));
        check_density(&track.events, |event| event.frame)?;
        let mut held = 0;
        for event in &track.events {
            if event.velocity == 0 {
                held -= 1
            } else {
                held += 1
            }
            track.max_held = track.max_held.max(held);
        }
        Ok(track)
    }

    pub fn range(&self, start: u64, end: u64) -> &[Event] {
        let begin = self.events.partition_point(|event| event.frame < start);
        let count = self.events[begin..].partition_point(|event| event.frame < end);
        &self.events[begin..begin + count]
    }
}

pub(crate) fn scale_velocity(velocity: u8, scale: f64) -> u8 {
    (f64::from(velocity) * scale / 100.).round().clamp(1., 127.) as u8
}
