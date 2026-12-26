//! Route pattern-local MIDI expression and resolve overlapping channel values.
use crate::{EngineError, clock::Clock};
use diva_domain::{ExpressionLane as Lane, Id, Project, Time};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Span {
    lane: Lane,
    start: Time,
    end: Time,
    written_at: Time,
    value: u16,
    placement: Id,
}

#[derive(Clone)]
struct Feed {
    source: Id,
    spans: Arc<[Span]>,
    channel: bool,
    pitches: u128,
}

#[derive(Default, Clone)]
pub(crate) struct Expression(Vec<Feed>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Change<T> {
    pub at: T,
    pub lane: Lane,
    pub value: u16,
}

impl Expression {
    pub fn oscillator(
        project: &Project,
        source: Id,
        switches: &[Time],
    ) -> Result<Self, EngineError> {
        let mut spans = Vec::new();
        for placement in project.placements.iter().filter(|p| p.oscillator == source) {
            let pattern = project
                .pattern(placement.pattern)
                .expect("validated pattern");
            if pattern.expression.is_empty() {
                continue;
            }
            let stop = placement
                .offset
                .checked_add(placement.duration.checked_mul(placement.rate)?)?;
            let position = |time: Time| {
                placement.start.checked_add(
                    time.checked_sub(placement.offset)?
                        .checked_div(placement.rate)?,
                )
            };
            let mut points = pattern.expression.clone();
            points.sort_unstable_by_key(|point| (point.lane, point.time));
            for lane in points.chunk_by(|a, b| a.lane == b.lane) {
                for (i, point) in lane.iter().enumerate() {
                    let start = point.time.max(placement.offset);
                    let end = lane.get(i + 1).map_or(stop, |next| next.time.min(stop));
                    if start >= end {
                        continue;
                    }
                    let (mut start, end) = (position(start)?, position(end)?);
                    let written_at = start;
                    let begin = switches.partition_point(|&time| time <= start);
                    let breaks = switches[begin..]
                        .iter()
                        .copied()
                        .take_while(|&time| time < end);
                    for next in breaks.chain(std::iter::once(end)) {
                        if project.audible(source, start) {
                            spans.push(Span {
                                lane: point.lane,
                                start,
                                end: next,
                                written_at,
                                value: point.value,
                                placement: placement.id,
                            });
                        }
                        start = next;
                    }
                }
            }
        }
        Ok(if spans.is_empty() {
            Self::default()
        } else {
            Self(vec![Feed {
                source,
                spans: spans.into(),
                channel: true,
                pitches: u128::MAX,
            }])
        })
    }

    pub fn split(&self, pitches: u128) -> Self {
        Self(
            self.0
                .iter()
                .filter_map(|feed| {
                    let pitches = feed.pitches & pitches;
                    (feed.channel || pitches != 0).then(|| Feed {
                        pitches,
                        ..feed.clone()
                    })
                })
                .collect(),
        )
    }

    /// The caller orders feeds by MIDI Combiner input priority.
    pub fn combine<'a>(inputs: impl IntoIterator<Item = &'a Self>) -> Self {
        let mut seen = BTreeMap::<Id, (bool, u128)>::new();
        let mut result = Vec::new();
        for feed in inputs.into_iter().flat_map(|input| &input.0) {
            let prior = seen.entry(feed.source).or_default();
            let channel = feed.channel && !prior.0;
            let pitches = feed.pitches & !prior.1;
            prior.0 |= channel;
            prior.1 |= pitches;
            if channel || pitches != 0 {
                result.push(Feed {
                    channel,
                    pitches,
                    ..feed.clone()
                });
            }
        }
        Self(result)
    }

    pub fn boundaries(&self) -> Vec<Change<Time>> {
        let mut lanes = BTreeMap::<Lane, Vec<Span>>::new();
        for feed in &self.0 {
            for span in feed.spans.iter() {
                let routed = match span.lane {
                    Lane::NotePressure(pitch) => feed.pitches & (1u128 << pitch) != 0,
                    _ => feed.channel,
                };
                if routed {
                    lanes.entry(span.lane).or_default().push(*span);
                }
            }
        }
        let mut changes = Vec::<Change<Time>>::new();
        for (lane, spans) in lanes {
            let mut edges = Vec::with_capacity(spans.len() * 2);
            for (index, span) in spans.iter().enumerate() {
                edges.extend([(span.start, true, index), (span.end, false, index)]);
            }
            edges.sort_unstable();
            // The latest authored value wins. Use the first routed feed on ties.
            let mut live = BTreeSet::new();
            let mut value = lane.neutral();
            let mut owner = None;
            for batch in edges.chunk_by(|a, b| a.0 == b.0) {
                let at = batch[0].0;
                for &(_, beginning, index) in batch {
                    let key = (spans[index].written_at, Reverse(index));
                    if beginning {
                        live.insert(key);
                    } else {
                        live.remove(&key);
                    }
                }
                let winner = live.last().map(|&(_, Reverse(index))| spans[index]);
                let next = winner.map_or(lane.neutral(), |span| span.value);
                let next_owner = winner.map(|span| span.placement);
                if lane == Lane::Sustain && value == 127 && next == 127 && next_owner != owner {
                    changes.push(Change { at, lane, value: 0 });
                    value = 0;
                }
                if value != next || (owner.is_none() && next_owner.is_some()) {
                    changes.push(Change {
                        at,
                        lane,
                        value: next,
                    });
                }
                value = next;
                owner = next_owner;
            }
        }
        changes.sort_by_key(|change| (change.at, change.lane));
        changes
    }
}

#[derive(Clone, Default)]
pub(crate) struct Prepared {
    events: Arc<[Change<u64>]>,
    lanes: Arc<BTreeMap<Lane, Vec<(u64, u16)>>>,
}

impl Prepared {
    pub fn new(expression: &Expression, clock: Clock) -> Result<Self, EngineError> {
        let mut lanes = BTreeMap::<Lane, Vec<(u64, u16)>>::new();
        let mut events = Vec::new();
        for change in expression.boundaries() {
            let at = clock.at(change.at)?;
            lanes
                .entry(change.lane)
                .or_default()
                .push((at, change.value));
            events.push(Change {
                at,
                lane: change.lane,
                value: change.value,
            });
        }

        events.sort_by_key(|event| (event.at, matches!(event.lane, Lane::NotePressure(_))));
        // Keep authored order within a lane. Channel data precedes note-ons;
        // the player emits pitch pressure after the voice exists.
        Ok(Self {
            events: events.into(),
            lanes: Arc::new(lanes),
        })
    }

    pub fn events(&self) -> &[Change<u64>] {
        &self.events
    }

    pub fn range(&self, start: u64, end: u64) -> &[Change<u64>] {
        let first = self.events.partition_point(|change| change.at < start);
        let last = self.events.partition_point(|change| change.at < end);
        &self.events[first..last]
    }

    pub fn before(&self, lane: Lane, frame: u64) -> Option<u16> {
        let changes = self.lanes.get(&lane)?;
        let index = changes.partition_point(|&(at, _)| at < frame);
        changes[..index].last().map(|&(_, value)| value)
    }

    pub fn lanes(&self) -> impl Iterator<Item = Lane> + '_ {
        self.lanes.keys().copied()
    }
}
