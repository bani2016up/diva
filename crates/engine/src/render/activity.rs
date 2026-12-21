//! A MIDI display publishes one logical gate per held pitch and source.
//! The mutable contribution trackers are private to the renderer.
use super::{Fault, Window, contributions::Contributions};
use crate::{
    EngineError, MidiGate,
    clock::Clock,
    schedule::{Event, Sequence, Track},
};
use diva_domain::Id;
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Stream {
    source: Id,
    gates: Vec<MidiGate>,
    // Zero means silent. A pitch can span several contributing notes and
    // sub-frame gates, so its release need not reference the winning onset.
    active: [AtomicUsize; 128],
}

impl Stream {
    fn publish(&self, event: Event) {
        let marker = if event.velocity == 0 {
            0
        } else {
            event.gate + 1
        };
        self.active[event.pitch as usize].store(marker, Relaxed);
    }

    fn snapshot(&self) -> Vec<MidiGate> {
        let mut held: Vec<_> = self
            .active
            .iter()
            .filter_map(|index| index.load(Relaxed).checked_sub(1).map(|i| self.gates[i]))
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
    pub fn frames(&self) -> impl Iterator<Item = u64> + '_ {
        self.notes
            .iter()
            .flat_map(Contributions::events)
            .map(|e| e.frame)
    }

    pub fn new(sequence: &Sequence, clock: Clock) -> Result<Self, EngineError> {
        let mut streams = Vec::new();
        let mut notes = Vec::new();
        for (&source, gates) in &sequence.gates {
            notes.push(Contributions::new(Track::prepare(gates, clock)?));
            streams.push(Stream {
                source,
                gates: gates.iter().map(|g| g.preview()).collect(),
                active: [const { AtomicUsize::new(0) }; 128],
            });
        }
        Ok(Self {
            screen: Arc::new(MidiScreen { streams }),
            notes,
        })
    }

    pub fn screen(&self) -> Arc<MidiScreen> {
        Arc::clone(&self.screen)
    }

    pub fn observe(&mut self, window: Window, len: usize) -> Result<(), Fault> {
        for (stream, notes) in self.screen.streams.iter().zip(&mut self.notes) {
            notes.advance(window, len, |event| stream.publish(event))?;
        }
        Ok(())
    }

    pub fn adopt(&mut self, previous: &Self, at: u64) -> Result<(), Fault> {
        // Matching topologies enumerate the same MIDI sources in stable ID order.
        for ((stream, next), old) in self
            .screen
            .streams
            .iter()
            .zip(&mut self.notes)
            .zip(&previous.notes)
        {
            next.adopt(old, at)?;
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
