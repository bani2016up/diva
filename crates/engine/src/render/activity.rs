//! A MIDI display publishes one logical gate per held pitch and source.
//! The mutable contribution trackers are private to the renderer.
use super::{Fault, Window, contributions::Contributions};
use crate::{
    MidiGate,
    schedule::{Event, Sequence, Track},
};
use diva_domain::Id;
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{
        AtomicU64, AtomicUsize,
        Ordering::{Acquire, Relaxed, Release},
    },
};

struct Stream {
    source: Id,
    gates: Vec<MidiGate>,
    // Zero means silent. A pitch can span several contributing notes and
    // sub-frame gates, so its release need not reference the winning onset.
    active: [AtomicUsize; 128],
    starts: [AtomicU64; 128],
}

impl Stream {
    fn publish(&self, event: Event) {
        let marker = if event.velocity == 0 {
            0
        } else {
            self.starts[event.pitch as usize].store(event.display_start.to_bits(), Relaxed);
            event.gate + 1
        };
        self.active[event.pitch as usize].store(marker, Release);
    }

    fn snapshot(&self) -> Vec<MidiGate> {
        let mut held: Vec<_> = self
            .active
            .iter()
            .enumerate()
            .filter_map(|(pitch, index)| {
                let i = index.load(Acquire).checked_sub(1)?;
                Some(MidiGate {
                    start: f64::from_bits(self.starts[pitch].load(Relaxed)),
                    ..self.gates[i]
                })
            })
            .collect();
        held.sort_unstable_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        held
    }
}

#[derive(Default)]
pub(crate) struct MidiScreen {
    streams: Vec<Stream>,
}

impl MidiScreen {
    pub fn snapshot(&self) -> BTreeMap<Id, Vec<MidiGate>> {
        self.streams
            .iter()
            .map(|stream| (stream.source, stream.snapshot()))
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Activity {
    screen: Arc<MidiScreen>,
    notes: Vec<Contributions>,
}

impl Activity {
    pub fn new(sequence: &Sequence, tracks: BTreeMap<Id, Track>) -> Self {
        let mut streams = Vec::new();
        let mut notes = Vec::new();
        for (source, track) in tracks {
            let gates = &sequence.gates[&source];
            notes.push(Contributions::new(track));
            streams.push(Stream {
                source,
                gates: gates.iter().map(|g| g.preview()).collect(),
                active: [const { AtomicUsize::new(0) }; 128],
                starts: [const { AtomicU64::new(0) }; 128],
            });
        }
        Self {
            screen: Arc::new(MidiScreen { streams }),
            notes,
        }
    }

    pub fn screen(&self) -> Arc<MidiScreen> {
        Arc::clone(&self.screen)
    }

    pub fn pending(&self, source: Id, key: crate::schedule::NoteKey, pitch: u8, from: u64) -> bool {
        self.screen
            .streams
            .binary_search_by_key(&source, |s| s.source)
            .is_ok_and(|index| self.notes[index].pending(source, key, pitch, from))
    }

    pub fn observe(&mut self, window: Window, len: usize) -> Result<(), Fault> {
        for (stream, notes) in self.screen.streams.iter().zip(&mut self.notes) {
            notes.advance(window, len, |event| stream.publish(event))?;
        }
        Ok(())
    }

    pub fn adopt(&mut self, previous: &Self, from: u64, at: u64) -> Result<(), Fault> {
        // Unwired MIDI groups may appear or disappear without changing cables.
        // Merge the sorted stream IDs without allocating on the audio thread.
        let mut old = previous
            .screen
            .streams
            .iter()
            .zip(&previous.notes)
            .peekable();
        for (stream, next) in self.screen.streams.iter().zip(&mut self.notes) {
            while old.peek().is_some_and(|(s, _)| s.source < stream.source) {
                old.next();
            }
            let notes = old
                .next_if(|(s, _)| s.source == stream.source)
                .map(|(_, notes)| notes);
            next.adopt(notes, previous, from, at)?;
            for &event in next.active() {
                stream.publish(event);
            }
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        for (stream, notes) in self.screen.streams.iter().zip(&mut self.notes) {
            for event in notes.active() {
                stream.active[event.pitch as usize].store(0, Relaxed);
            }
            notes.reset();
        }
    }
}
