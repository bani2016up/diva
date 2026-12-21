//! MIDI previews need real held notes after a seek or a live edit. The editor
//! reads small atomic flags beside immutable gate data, never the live graph.
use super::Window;
use crate::{
    EngineError, MidiGate,
    clock::Clock,
    schedule::{NoteKey, Sequence},
};
use diva_domain::Id;
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

struct Marker {
    source: Id,
    gate: MidiGate,
    active: AtomicBool,
    keys: Vec<NoteKey>,
    start: u64,
    end: u64,
}

#[derive(Default)]
pub(crate) struct MidiScreen {
    markers: Vec<Marker>,
    sources: Vec<Id>,
}

impl MidiScreen {
    pub fn snapshot(&self) -> BTreeMap<Id, Vec<MidiGate>> {
        let mut view: BTreeMap<_, _> = self.sources.iter().map(|&id| (id, Vec::new())).collect();
        for marker in &self.markers {
            if marker.active.load(Relaxed) {
                view.get_mut(&marker.source).unwrap().push(marker.gate);
            }
        }
        view
    }
}

#[derive(Default)]
pub(super) struct Activity {
    screen: Arc<MidiScreen>,
    events: Vec<(u64, bool, usize)>,
    by_note: BTreeMap<(Id, NoteKey), Vec<usize>>,
    held: Vec<usize>,
}

impl Activity {
    pub fn frames(&self) -> impl Iterator<Item = u64> + '_ {
        self.events.iter().map(|event| event.0)
    }
    pub fn new(sequence: &Sequence, clock: Clock) -> Result<Self, EngineError> {
        let mut markers = Vec::new();
        let mut events = Vec::new();
        let mut by_note: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (&source, gates) in &sequence.gates {
            for note in gates {
                let idx = markers.len();
                let start = clock.at(note.start)?;
                let end = clock
                    .at(note.end)?
                    .max(start.checked_add(1).ok_or(EngineError::Timing)?);
                let keys: Vec<_> = note.keys().collect();
                for &key in &keys {
                    by_note.entry((source, key)).or_default().push(idx);
                }
                markers.push(Marker {
                    source,
                    gate: note.preview(),
                    active: AtomicBool::new(false),
                    keys,
                    start,
                    end,
                });
                events.push((start, true, idx));
                events.push((end, false, idx));
            }
        }
        events.sort_unstable();
        let held = Vec::with_capacity(markers.len());
        let screen = Arc::new(MidiScreen {
            markers,
            sources: sequence.gates.keys().copied().collect(),
        });
        Ok(Self {
            screen,
            events,
            by_note,
            held,
        })
    }

    pub fn screen(&self) -> Arc<MidiScreen> {
        Arc::clone(&self.screen)
    }

    fn enter(&mut self, idx: usize) {
        if !self.screen.markers[idx].active.swap(true, Relaxed) {
            self.held.push(idx);
        }
    }

    pub fn observe(&mut self, window: Window, len: usize) {
        let begin = self.events.partition_point(|e| e.0 < window.start);
        for i in begin..self.events.len() {
            let (time, on, idx) = self.events[i];
            if time >= window.start + len as u64 {
                break;
            }
            if on {
                self.enter(idx)
            } else if let Some(slot) = self.held.iter().position(|&n| n == idx) {
                self.screen.markers[idx].active.store(false, Relaxed);
                self.held.swap_remove(slot);
            }
        }
    }

    pub fn adopt(&mut self, previous: &Self, at: u64) {
        for &idx in &previous.held {
            let old = &previous.screen.markers[idx];
            for &key in &old.keys {
                let Some(candidates) = self.by_note.get(&(old.source, key)) else {
                    continue;
                };
                if let Some(&next) = candidates.iter().find(|&&i| {
                    let marker = &self.screen.markers[i];
                    marker.gate.pitch == old.gate.pitch && marker.start < at && at < marker.end
                }) {
                    self.enter(next);
                    break;
                }
            }
        }
    }

    pub fn reset(&mut self) {
        for idx in self.held.drain(..) {
            self.screen.markers[idx].active.store(false, Relaxed)
        }
    }
}
