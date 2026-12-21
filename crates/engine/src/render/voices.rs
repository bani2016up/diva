//! Live Note On/Off contributions for a single Instrument. Event lists and storage
//! are allocated on the control side. State is private to the active renderer.
use super::{Fault, Parameters, Window};
use crate::{
    Instrument,
    dsp::Frame,
    schedule::{Event, NoteKey, Track},
};
use diva_domain::Param;
use std::collections::BTreeMap;

pub(super) struct Part {
    track: Track,
    by_note: BTreeMap<NoteKey, Vec<Event>>,
    held: Held,
    preview: Option<u8>,
}

struct Held {
    notes: Vec<Event>,
    counts: [u32; 128],
}

impl Part {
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
            preview: None,
        }
    }

    pub fn adopt(&mut self, old: &Self, at: u64, synth: &mut dyn Instrument) -> Result<(), Fault> {
        self.preview = old.preview;
        for active in &old.held.notes {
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
        for (pitch, (&before, &after)) in old.held.counts.iter().zip(&self.held.counts).enumerate()
        {
            if before > 0 && after == 0 {
                synth.note_off(pitch as u8)
            }
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        self.preview = None;
        self.held.notes.clear();
        self.held.counts.fill(0);
    }

    pub fn release(&mut self, synth: &mut dyn Instrument) {
        self.end_preview(synth);
        for (pitch, &count) in self.held.counts.iter().enumerate() {
            if count != 0 {
                synth.note_off(pitch as u8)
            }
        }
        self.reset();
    }

    pub fn preview(&mut self, synth: &mut dyn Instrument, pitch: u8, velocity: u8, attack: f32) {
        if self.held.counts[pitch as usize] == 0 {
            self.preview = Some(pitch);
            synth.note_on(pitch, velocity, attack, 0.);
        }
    }

    pub fn end_preview(&mut self, synth: &mut dyn Instrument) {
        if let Some(pitch) = self.preview.take() {
            synth.note_off(pitch);
        }
    }

    pub fn render(
        &mut self,
        synth: &mut dyn Instrument,
        params: &Parameters,
        window: Window,
        out: &mut [Frame],
    ) -> Result<(), Fault> {
        let mut offset = 0;
        if window.moving {
            let start = window.start;
            // A stale attack never starts late. Catch up missed releases first.
            self.held.expire(start, synth);
            let events = self.track.range(start, start + out.len() as u64);
            for boundary in events.chunk_by(|a, b| a.frame == b.frame) {
                let next = (boundary[0].frame - start) as usize;
                if next > offset {
                    synth.render(&mut out[offset..next]);
                    offset = next;
                }
                // A rational intersection can round to a touching frame. Keep the
                // voice in this case, even as the last previous contribution ends.
                let mut continuous = 0u128;
                for event in boundary {
                    if event.velocity > 0
                        && event.first < event.frame
                        && event.first >= window.since
                        && self.held.counts[event.pitch as usize] != 0
                    {
                        continuous |= 1 << event.pitch;
                    }
                }
                for &event in boundary {
                    let tied = continuous & (1 << event.pitch) != 0;
                    if event.velocity == 0 {
                        self.held.remove(event, synth, tied);
                    } else if event.first >= window.since && self.held.insert(event)? && !tied {
                        if self.preview == Some(event.pitch) {
                            self.preview = None;
                            synth.note_off(event.pitch);
                        }
                        synth.note_on(
                            event.pitch,
                            event.velocity,
                            params.at(Param::Attack, event.frame) as f32,
                            params.at(Param::Release, event.frame) as f32,
                        );
                    }
                }
            }
        }
        synth.render(&mut out[offset..]);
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
    fn remove(&mut self, event: Event, synth: &mut dyn Instrument, tied: bool) {
        if let Some(index) = self
            .notes
            .iter()
            .position(|active| active.key == event.key && active.end == event.end)
        {
            self.remove_at(index, synth, tied);
        }
    }
    fn remove_at(&mut self, index: usize, synth: &mut dyn Instrument, tied: bool) {
        let pitch = self.notes.swap_remove(index).pitch;
        let count = &mut self.counts[pitch as usize];
        *count -= 1;
        if *count == 0 && !tied {
            synth.note_off(pitch)
        }
    }
    fn expire(&mut self, start: u64, synth: &mut dyn Instrument) {
        for i in (0..self.notes.len()).rev() {
            if self.notes[i].end < start {
                self.remove_at(i, synth, false)
            }
        }
    }
}
