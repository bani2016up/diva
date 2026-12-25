//! Dispatch logical gates and one temporary audition voice to an Instrument.
use super::{Fault, Parameters, Window, contributions::Contributions};
use crate::{Instrument, dsp::Frame, schedule::Track};
use diva_domain::Param;

pub(super) enum Voice {
    Sampler(Box<dyn Instrument>),
    Vst(Box<super::hosted::Hosted>),
}

impl Voice {
    pub fn reset(&mut self) {
        match self {
            Self::Sampler(sampler) => sampler.reset(),
            Self::Vst(plugin) => plugin.reset(),
        }
    }

    fn note_off(&mut self, offset: usize, pitch: u8) {
        match self {
            Self::Sampler(sampler) => sampler.note_off(pitch),
            Self::Vst(plugin) => plugin.note(offset, pitch, 0),
        }
    }

    fn note_on(
        &mut self,
        offset: usize,
        pitch: u8,
        velocity: u8,
        envelope: impl FnOnce() -> (f32, f32),
    ) {
        match self {
            Self::Sampler(sampler) => {
                let (attack, release) = envelope();
                sampler.note_on(pitch, velocity, attack, release);
            }
            Self::Vst(plugin) => plugin.note(offset, pitch, velocity),
        }
    }
}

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

    pub fn adopt(
        &mut self,
        old: &Self,
        previous: &super::activity::Activity,
        from: u64,
        at: u64,
        synth: &mut Voice,
    ) -> Result<(), Fault> {
        self.preview = old.preview;
        self.notes.adopt(Some(&old.notes), previous, from, at)?;
        for pitch in old.notes.pitches() {
            if !self.notes.contains(pitch) {
                synth.note_off(0, pitch);
            }
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        self.preview = None;
        self.notes.reset();
    }

    pub fn release(&mut self, synth: &mut Voice) {
        self.end_preview(synth);
        for pitch in self.notes.pitches() {
            synth.note_off(0, pitch)
        }
        self.reset();
    }

    pub fn preview(
        &mut self,
        synth: &mut Voice,
        pitch: u8,
        velocity: u8,
        attack: impl FnOnce() -> f32,
    ) -> bool {
        if self.notes.contains(pitch) {
            return false;
        }
        self.preview = Some(pitch);
        synth.note_on(0, pitch, velocity, || (attack(), 0.));
        true
    }

    pub fn end_preview(&mut self, synth: &mut Voice) {
        if let Some(pitch) = self.preview.take() {
            synth.note_off(0, pitch);
        }
    }

    pub fn render(
        &mut self,
        synth: &mut Voice,
        params: &Parameters,
        window: Window,
        out: &mut [Frame],
    ) -> Result<(), Fault> {
        let mut offset = 0;
        if window.moving {
            self.notes.advance(window, out.len(), |event| {
                let next = (event.frame - window.start) as usize;
                if next > offset
                    && let Voice::Sampler(sampler) = synth
                {
                    sampler.render(&mut out[offset..next]);
                    offset = next;
                }
                if event.velocity == 0 {
                    synth.note_off(next, event.pitch);
                } else {
                    if self.preview == Some(event.pitch) {
                        self.preview = None;
                        synth.note_off(next, event.pitch);
                    }
                    synth.note_on(next, event.pitch, event.velocity, || {
                        (
                            params.at(Param::Attack, event.frame) as f32,
                            params.at(Param::Release, event.frame) as f32,
                        )
                    });
                }
            })?;
        }
        if let Voice::Sampler(sampler) = synth {
            sampler.render(&mut out[offset..]);
        }
        Ok(())
    }
}
