//! Dispatch logical gates and one temporary audition voice to an Instrument.
use super::{Fault, Parameters, Window, contributions::Contributions};
use crate::{Instrument, dsp::Frame, schedule::Track};
use diva_domain::Param;

pub(super) struct Part {
    notes: Contributions,
    preview: Option<u8>,
}

impl Part {
    pub fn new(track: Track) -> Self {
        Self {
            notes: Contributions::new(track),
            preview: None,
        }
    }

    pub fn adopt(&mut self, old: &Self, at: u64, synth: &mut dyn Instrument) -> Result<(), Fault> {
        self.preview = old.preview;
        self.notes.adopt(&old.notes, at)?;
        for pitch in old.notes.pitches() {
            if !self.notes.contains(pitch) {
                synth.note_off(pitch);
            }
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        self.preview = None;
        self.notes.reset();
    }

    pub fn release(&mut self, synth: &mut dyn Instrument) {
        self.end_preview(synth);
        for pitch in self.notes.pitches() {
            synth.note_off(pitch)
        }
        self.reset();
    }

    pub fn preview(
        &mut self,
        synth: &mut dyn Instrument,
        pitch: u8,
        velocity: u8,
        params: &Parameters,
        frame: u64,
    ) -> bool {
        if self.notes.contains(pitch) {
            return false;
        }
        let started = synth.note_on_with_layers(
            pitch,
            velocity,
            params.at(Param::Attack, frame),
            0.,
            &|index, key| params.layer(index, key, frame),
        );
        self.preview = started.then_some(pitch);
        started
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
            self.notes.advance(window, out.len(), |event| {
                let next = (event.frame - window.start) as usize;
                if next > offset {
                    synth.render(&mut out[offset..next]);
                    offset = next;
                }
                if event.velocity == 0 {
                    synth.note_off(event.pitch);
                } else {
                    if self.preview == Some(event.pitch) {
                        self.preview = None;
                        synth.note_off(event.pitch);
                    }
                    synth.note_on_with_layers(
                        event.pitch,
                        event.velocity,
                        params.at(Param::Attack, event.frame),
                        params.at(Param::Release, event.frame),
                        &|index, key| params.layer(index, key, event.frame),
                    );
                }
            })?;
        }
        synth.render(&mut out[offset..]);
        Ok(())
    }
}
