//! One live contribution tracker per logical MIDI stream. Instruments and the
//! workspace consume identical gate transitions, including during score swaps.
use super::{Fault, Window};
use crate::schedule::{Event, NoteKey, Track};
use std::collections::BTreeMap;

pub(super) struct Contributions {
    track: Track,
    by_note: BTreeMap<NoteKey, Candidates>,
    held: Held,
    // Only attacks delayed by arpeggiation can cross a live edit.
    deferred: Vec<Deferred>,
    generation: u64,
}

struct Deferred {
    index: usize,
    latest: u64,
}

#[derive(Default)]
struct Candidates {
    events: Vec<Candidate>,
    cursor: [usize; 2],
}

struct Candidate {
    index: usize,
    matched: u64,
}

impl Candidates {
    fn same_span(&self, track: &Track, previous: &Track, active: &Event) -> Option<usize> {
        let target = previous.intervals[active.interval];
        self.events
            .binary_search_by_key(&target, |c| track.intervals[track.events[c.index].interval])
            .ok()
    }
}

struct Held {
    notes: Vec<Event>,
    counts: [u32; 128],
}

impl Contributions {
    pub fn new(track: Track) -> Self {
        let mut by_note: BTreeMap<NoteKey, Candidates> = BTreeMap::new();
        let mut deferred = Vec::new();
        for (index, event) in track.events.iter().enumerate() {
            if event.velocity > 0 {
                by_note
                    .entry(event.key)
                    .or_default()
                    .events
                    .push(Candidate { index, matched: 0 });
                if event.onset < event.frame {
                    deferred.push(Deferred {
                        index,
                        latest: event.frame,
                    });
                }
            }
        }
        for slot in by_note.values_mut() {
            // Find unchanged intervals first. Prefer longer lifetimes among retimed candidates.
            slot.events
                .sort_by_key(|candidate| track.intervals[track.events[candidate.index].interval]);
        }
        deferred.sort_by_key(|d| track.events[d.index].onset);
        let mut latest = 0;
        for d in &mut deferred {
            latest = latest.max(d.latest);
            d.latest = latest;
        }
        // An already sounding pitch can survive a move to a later step.
        // Reserve room for simultaneous source attacks before those steps.
        let mut capacity = track.max_held;
        if !deferred.is_empty() {
            let mut attacks: Vec<_> = track
                .events
                .iter()
                .filter(|e| e.velocity > 0)
                .map(|e| e.onset)
                .collect();
            attacks.sort_unstable();
            let mut ended = 0;
            let mut releases = track.events.iter().filter(|e| e.velocity == 0).peekable();
            for (i, frame) in attacks.into_iter().enumerate() {
                while releases.next_if(|e| e.frame <= frame).is_some() {
                    ended += 1;
                }
                capacity = capacity.max(i + 1 - ended);
            }
        }
        let held = Held {
            notes: Vec::with_capacity(capacity),
            counts: [0; 128],
        };
        Self {
            track,
            by_note,
            held,
            deferred,
            generation: 1,
        }
    }

    pub fn active(&self) -> &[Event] {
        &self.held.notes
    }

    pub fn contains(&self, pitch: u8) -> bool {
        self.held.counts[pitch as usize] != 0
    }

    pub fn pitches(&self) -> impl Iterator<Item = u8> + '_ {
        (0..=127).filter(|&pitch| self.contains(pitch))
    }

    pub fn reset(&mut self) {
        self.held.notes.clear();
        self.held.counts.fill(0);
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn has_ended(&self, key: NoteKey, pitch: u8, at: u64) -> bool {
        self.by_note.get(&key).is_some_and(|c| {
            c.events.iter().any(|candidate| {
                let event = self.track.events[candidate.index];
                event.pitch == pitch && event.end <= at
            })
        })
    }

    pub fn pending(&self, source: diva_domain::Id, key: NoteKey, pitch: u8, from: u64) -> bool {
        self.by_note.get(&key).is_some_and(|c| {
            c.events.iter().any(|candidate| {
                let event = self.track.events[candidate.index];
                event.frame >= from
                    && event.suppressed != self.generation
                    && event.pitch == pitch
                    && self.track.delays[event.delays.0..event.delays.1]
                        .iter()
                        .any(|delay| {
                            delay.source == source && delay.input < from && from <= delay.step
                        })
            })
        })
    }

    pub fn adopt(
        &mut self,
        old: Option<&Self>,
        prior: &super::activity::Activity,
        from: u64,
        at: u64,
    ) -> Result<(), Fault> {
        self.reset();
        // Ask the processor that actually delayed this attack. A downstream
        // Splitter can still route it. A parallel processor cannot authorize it.
        let end = self
            .deferred
            .partition_point(|d| self.track.events[d.index].onset < at);
        for pending in self.deferred[..end]
            .iter()
            .rev()
            .take_while(|d| d.latest >= at)
        {
            let next = &mut self.track.events[pending.index];
            if next.frame >= at
                && !self.track.delays[next.delays.0..next.delays.1]
                    .iter()
                    .any(|delay| {
                        delay.input < at
                            && at <= delay.step
                            && prior.pending(delay.source, next.key, next.pitch, from)
                    })
            {
                next.suppressed = self.generation;
            }
        }
        let Some(old) = old else {
            return Ok(());
        };
        // Parallel paths can meet again at the same arpeggiator. Several
        // held contributions may then share a key but have different ends.
        // Match each new attack at most once, even after one path disappears.
        for active in old.active() {
            if let Some(slot) = self.by_note.get_mut(&active.key) {
                slot.cursor = [0; 2];
                // Reserve exact continuations before matching retimed paths. An
                // added direct copy cannot extend a shorter sounding step.
                if let Some(i) = slot.same_span(&self.track, &old.track, active) {
                    let candidate = &mut slot.events[i];
                    let next = self.track.events[candidate.index];
                    if next.pitch == active.pitch && next.frame < at && at < next.end {
                        candidate.matched = self.generation;
                        self.held.insert(Event {
                            display_start: active.display_start,
                            ..next
                        })?;
                    }
                }
            }
        }
        for active in old.active() {
            let Some(slot) = self.by_note.get_mut(&active.key) else {
                continue;
            };
            if slot
                .same_span(&self.track, &old.track, active)
                .is_some_and(|i| slot.events[i].matched == self.generation)
            {
                continue;
            }
            // Match a sounding step first. Only move to a future gate when
            // that attack was suppressed. A parallel pending step keeps its turn.
            'match_gate: for (pass, cursor) in slot.cursor.iter_mut().enumerate() {
                while let Some(candidate) = slot.events.get(*cursor) {
                    *cursor += 1;
                    if candidate.matched == self.generation {
                        continue;
                    }
                    let next = self.track.events[candidate.index];
                    if next.pitch != active.pitch || next.onset >= at || at >= next.end {
                        continue;
                    }
                    if (pass == 0 && next.frame < at)
                        || (pass == 1 && next.frame >= at && next.suppressed == self.generation)
                    {
                        self.held.insert(Event {
                            display_start: active.display_start,
                            ..next
                        })?;
                        break 'match_gate;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn advance(
        &mut self,
        window: Window,
        len: usize,
        mut emit: impl FnMut(Event),
    ) -> Result<(), Fault> {
        let start = window.start;
        // A stale attack never starts late. Catch up missed releases first.
        for i in (0..self.held.notes.len()).rev() {
            let event = self.held.notes[i];
            if event.end < start && self.held.remove_at(i) {
                emit(Event {
                    frame: start,
                    velocity: 0,
                    ..event
                });
            }
        }
        let events = self.track.range(start, start + len as u64);
        for boundary in events.chunk_by(|a, b| a.frame == b.frame) {
            // A rational intersection can round to a touching frame. A held
            // pitch also survives a newly unmuted earlier onset before a seek.
            let mut continuous = 0u128;
            for event in boundary {
                if event.velocity > 0
                    && event.suppressed != self.generation
                    && event.first < event.frame
                    && self.contains(event.pitch)
                {
                    continuous |= 1 << event.pitch;
                }
            }
            for &event in boundary {
                let tied = continuous & (1 << event.pitch) != 0;
                let changed = if event.velocity == 0 {
                    self.held.remove(event)
                } else {
                    event.suppressed != self.generation
                        && (tied || event.first >= window.since)
                        && self.held.insert(event)?
                };
                if changed && !tied {
                    emit(event);
                }
            }
        }
        Ok(())
    }
}

impl Held {
    fn insert(&mut self, event: Event) -> Result<bool, Fault> {
        if self.notes.len() == self.notes.capacity() {
            return Err(Fault::Overflow);
        }
        self.notes.push(event);
        let count = &mut self.counts[event.pitch as usize];
        *count += 1;
        Ok(*count == 1)
    }

    fn remove(&mut self, event: Event) -> bool {
        let Some(index) = self
            .notes
            .iter()
            .position(|active| active.key == event.key && active.end == event.end)
        else {
            return false;
        };
        self.remove_at(index)
    }

    fn remove_at(&mut self, index: usize) -> bool {
        let pitch = self.notes.swap_remove(index).pitch;
        let count = &mut self.counts[pitch as usize];
        *count -= 1;
        *count == 0
    }
}
