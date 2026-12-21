//! One live contribution tracker per logical MIDI stream. Instruments and the
//! workspace consume identical gate transitions, including during score swaps.
use super::{Fault, Window};
use crate::schedule::{Event, NoteKey, Track};
use std::collections::BTreeMap;

pub(super) struct Contributions {
    track: Track,
    by_note: BTreeMap<NoteKey, Vec<Event>>,
    held: Held,
}

struct Held {
    notes: Vec<Event>,
    counts: [u32; 128],
}

impl Contributions {
    pub fn new(track: Track) -> Self {
        let mut by_note: BTreeMap<NoteKey, Vec<Event>> = BTreeMap::new();
        for event in &track.events {
            if event.velocity > 0 {
                by_note.entry(event.key).or_default().push(*event)
            }
        }
        let held = Held {
            notes: Vec::with_capacity(track.max_held),
            counts: [0; 128],
        };
        Self {
            track,
            by_note,
            held,
        }
    }

    pub fn events(&self) -> &[Event] {
        &self.track.events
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
    }

    pub fn adopt(&mut self, old: &Self, at: u64) -> Result<(), Fault> {
        for active in old.active() {
            let Some(events) = self.by_note.get(&active.key) else {
                continue;
            };
            if let Some(&next) = events
                .iter()
                .find(|e| e.pitch == active.pitch && e.frame < at && at < e.end)
            {
                self.held.insert(next)?;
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
                if event.velocity > 0 && event.first < event.frame && self.contains(event.pitch) {
                    continuous |= 1 << event.pitch;
                }
            }
            for &event in boundary {
                let tied = continuous & (1 << event.pitch) != 0;
                let changed = if event.velocity == 0 {
                    self.held.remove(event)
                } else {
                    (tied || event.first >= window.since) && self.held.insert(event)?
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
