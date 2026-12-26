//! Dispatch logical gates and one temporary audition voice to an Instrument.
use super::{Fault, Parameters, Window, contributions::Contributions};
use crate::{BLOCK, Instrument, dsp::Frame, schedule::Track};
use diva_domain::{Param, Time};

pub(super) enum Voice {
    Sampler(Box<dyn Instrument>),
    Synth(Box<super::synth::PresetSynth>),
    Vst(Box<super::hosted::Hosted>),
}

impl Voice {
    pub fn reset(&mut self) {
        match self {
            Self::Sampler(sampler) => sampler.reset(),
            Self::Synth(synth) => synth.reset(),
            Self::Vst(plugin) => plugin.reset(),
        }
    }

    fn note_off(&mut self, offset: usize, pitch: u8) {
        match self {
            Self::Sampler(sampler) => sampler.note_off(pitch),
            Self::Synth(synth) => synth.note_off(pitch),
            Self::Vst(plugin) => plugin.note(offset, pitch, 0),
        }
    }

    fn note_on(
        &mut self,
        offset: usize,
        pitch: u8,
        velocity: u8,
        params: &Parameters,
        frame: u64,
        preview: bool,
    ) -> bool {
        match self {
            Self::Sampler(sampler) => {
                let release = if preview {
                    0.
                } else {
                    params.at(Param::Release, frame)
                };
                sampler.note_on_with_layers(
                    pitch,
                    velocity,
                    params.at(Param::Attack, frame),
                    release,
                    &|index, key| params.layer(index, key, frame),
                )
            }
            Self::Synth(synth) => {
                synth.note_on(
                    pitch,
                    velocity,
                    params.at(Param::Attack, frame),
                    if preview {
                        0.
                    } else {
                        params.at(Param::Release, frame)
                    },
                );
                true
            }
            Self::Vst(plugin) => {
                plugin.note(offset, pitch, velocity);
                true
            }
        }
    }

    fn render_audio(
        &mut self,
        out: &mut [Frame],
        params: &Parameters,
        window: Window,
        offset: usize,
    ) {
        match self {
            Self::Sampler(sampler) => sampler.render(out),
            Self::Synth(synth) => synth.render(out, params, window, offset),
            Self::Vst(_) => (),
        }
    }
}

pub(super) struct Part {
    notes: Contributions,
    preview: Option<u8>,
    // Retain the exact bar position only for actual live Instrument attacks.
    // Two paths can round to the same input frame on different sides of a switch.
    onsets: Box<[Time]>,
    pub attacks: Option<Box<[Time; BLOCK]>>,
}

impl Part {
    pub fn new(track: Track, onsets: Box<[Time]>) -> Self {
        Self {
            notes: Contributions::new(track),
            preview: None,
            attacks: (!onsets.is_empty()).then(|| Box::new([Time::ZERO; BLOCK])),
            onsets,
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
        params: &Parameters,
        frame: u64,
    ) -> bool {
        if self.notes.contains(pitch) {
            return false;
        }
        let started = synth.note_on(0, pitch, velocity, params, frame, true);
        self.preview = started.then_some(pitch);
        started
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
        if let Some(attacks) = &mut self.attacks {
            attacks[..out.len()].fill(Time::ZERO);
        }
        if window.moving {
            self.notes.advance(window, out.len(), |event| {
                let next = (event.frame - window.start) as usize;
                if next > offset {
                    synth.render_audio(&mut out[offset..next], params, window, offset);
                    offset = next;
                }
                if event.velocity == 0 {
                    synth.note_off(next, event.pitch);
                } else {
                    if let Some(attacks) = &mut self.attacks
                        && event.frame == event.first
                    {
                        attacks[next] = attacks[next].max(self.onsets[event.gate]);
                    }
                    if self.preview == Some(event.pitch) {
                        self.preview = None;
                        synth.note_off(next, event.pitch);
                    }
                    synth.note_on(
                        next,
                        event.pitch,
                        event.velocity,
                        params,
                        event.frame,
                        false,
                    );
                }
            })?;
        }
        synth.render_audio(&mut out[offset..], params, window, offset);
        Ok(())
    }
}
