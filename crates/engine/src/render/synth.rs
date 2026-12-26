//! Factory sounds use sfizz's built-in oscillators. Each Instrument owns its
//! voices and controller history. The definitions contain no file references.
use super::{Parameters, Window};
use crate::{
    EngineError, Layout,
    dsp::Frame,
    sampler::{envelope_events, native::Synth},
};
use diva_domain::{ExpressionLane, Param, SynthPreset};
use std::path::Path;

const ATTACK: u8 = 73;
const RELEASE: u8 = 72;
const TIMBRE: [(Param, u8); 2] = [(Param::SynthCutoff, 74), (Param::SynthMotion, 76)];
const CONTROL_PERIOD: u64 = 32;

struct Definition {
    text: &'static str,
    regions: usize,
    layout: Layout,
}

fn definition(preset: SynthPreset) -> Definition {
    match preset {
        SynthPreset::CircuitBass => Definition {
            text: include_str!("synth/circuit-bass.sfz"),
            regions: 2,
            layout: Layout::Mono,
        },
        SynthPreset::PulseLead => Definition {
            text: include_str!("synth/pulse-lead.sfz"),
            regions: 2,
            layout: Layout::Stereo,
        },
        SynthPreset::DriftPad => Definition {
            text: include_str!("synth/drift-pad.sfz"),
            regions: 3,
            layout: Layout::Stereo,
        },
    }
}

pub(super) fn regions(preset: SynthPreset) -> usize {
    definition(preset).regions
}

pub struct PresetSynth {
    engine: Synth,
    layout: Layout,
    last: Option<[f32; 2]>,
}

impl PresetSynth {
    pub fn new(preset: SynthPreset, rate: u32) -> Result<Self, EngineError> {
        let Definition {
            text,
            regions,
            layout,
        } = definition(preset);
        let engine = Synth::load(Path::new(preset.label()), text, rate, regions)?;
        Ok(Self {
            engine,
            layout,
            last: None,
        })
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn active_voices(&self) -> u32 {
        self.engine.active_voices()
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8, attack: f64, release: f64) {
        self.engine.note_on(
            pitch,
            velocity,
            envelope_events([ATTACK, RELEASE], attack as f32, release as f32),
        );
    }

    pub fn note_off(&mut self, pitch: u8) {
        self.engine.note_off(pitch);
    }

    pub fn expression(&mut self, lane: ExpressionLane, value: u16) {
        self.engine.expression(lane, value);
    }

    pub fn reset(&mut self) {
        self.last = None;
        self.engine.reset();
    }

    pub(super) fn render(
        &mut self,
        out: &mut [Frame],
        params: &Parameters,
        window: Window,
        offset: usize,
    ) {
        // Keep controller sampling on the render clock, even when note
        // transitions or the device split blocks. sfizz smooths the targets.
        let phase = (window.rendered + offset as u64) % CONTROL_PERIOD;
        let first = ((CONTROL_PERIOD - phase) % CONTROL_PERIOD) as usize;
        if self.last.is_none() && first != 0 && !out.is_empty() {
            self.send_controls(0, params, window.at(offset));
        }
        for tick in (first..out.len()).step_by(CONTROL_PERIOD as usize) {
            self.send_controls(tick, params, window.at(offset + tick));
        }
        self.engine.render(out);
    }

    fn send_controls(&mut self, offset: usize, params: &Parameters, frame: u64) {
        let next = TIMBRE.map(|(key, _)| params.at(key, frame) as f32 / 100.);
        for (i, (_, cc)) in TIMBRE.into_iter().enumerate() {
            if self.last.is_none_or(|last| last[i] != next[i]) {
                self.engine.cc(offset, cc, next[i]);
            }
        }
        self.last = Some(next);
    }
}

pub fn inspect_synth(preset: SynthPreset, rate: u32) -> Result<(), EngineError> {
    PresetSynth::new(preset, rate).map(drop)
}
