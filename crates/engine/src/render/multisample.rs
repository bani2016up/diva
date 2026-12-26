//! An editable Sampler uses the same prepared stereo buffers as recording
//! placements. Each voice refers to a layer by slot and owns its phase and ADSR.
use super::{Frame, Recordings, recordings::Recording};
use crate::{EngineError, Instrument, Layout, dsp::amplitude};
use diva_domain::{ExpressionLane, Param, SampleLayer, SamplerMap};
use std::{collections::VecDeque, sync::Arc};

const VOICES: usize = 64;

struct Layer {
    mapping: SampleLayer,
    source: Arc<Recording>,
    highlight: u32,
}

impl Layer {
    /// Skip the head already mixed into the seam. A large upward
    /// transposition can advance across more than one cycle at once.
    fn wrap(&self, frame: u64) -> u64 {
        if let Some(r) = self.mapping.loop_range
            && frame >= r.end
        {
            let start = r.start + r.crossfade;
            return start + (frame - r.end) % (r.end - start);
        }
        frame
    }

    fn sample(&self, frame: u64) -> Frame {
        let tail = self.source.samples[frame as usize];
        if let Some(r) = self.mapping.loop_range
            && frame >= r.end - r.crossfade
        {
            let i = frame - (r.end - r.crossfade);
            let head = self.source.samples[(r.start + i) as usize];
            // Exclude both endpoints so even a one-frame overlap mixes both sides.
            return mix(tail, head, (i + 1) as f32 / (r.crossfade + 1) as f32);
        }
        tail
    }
}

fn mix(a: Frame, b: Frame, t: f32) -> Frame {
    std::array::from_fn(|i| a[i] * (1. - t) + b[i] * t)
}

/// Advance by the pitch-adjusted native rate over the device rate. Keep
/// their integer ratio intact across every output frame and loop wrap.
struct Phase {
    whole: u64,
    increment: u64,
    period: u64,
    remainder: u64,
}

impl Phase {
    fn new(native_rate: u32, output_rate: u32, semitones: f64) -> Self {
        let mut phase = Self {
            whole: 0,
            increment: 0,
            period: u64::from(output_rate) * (1 << 31),
            remainder: 0,
        };
        phase.retune(native_rate, output_rate, semitones);
        phase
    }

    fn retune(&mut self, native_rate: u32, output_rate: u32, semitones: f64) {
        let frequency = f64::from(native_rate) * (semitones / 12.).exp2();
        let rate = u64::from(output_rate);
        let whole = frequency as u64 / rate;
        // Scale the residual frequency once at onset. With 31 fractional
        // bits, two periods at any u32 output rate still fit in a u64.
        const SCALE: u64 = 1 << 31;
        let residual = frequency - (whole * rate) as f64;
        self.whole = whole;
        self.increment = (residual * SCALE as f64).round() as u64;
    }

    fn advance(&mut self) -> u64 {
        self.remainder += self.increment;
        if self.remainder >= self.period {
            self.remainder -= self.period;
            self.whole + 1
        } else {
            self.whole
        }
    }
}

struct Voice {
    layer: usize,
    pitch: u8,
    frame: u64,
    phase: Phase,
    semitones: f64,
    gain: f32,
    age: u64,
    attack: u64,
    decay: u64,
    sustain: f32,
    release: u64,
    released_from: Option<f32>,
}

impl Voice {
    fn level(&self) -> f32 {
        if let Some(level) = self.released_from {
            return level * (1. - self.age as f32 / self.release as f32);
        }
        if self.age < self.attack {
            return self.age as f32 / self.attack as f32;
        }
        let decay = self.age - self.attack;
        if decay < self.decay {
            return 1. + (self.sustain - 1.) * (decay as f32 / self.decay as f32);
        }
        self.sustain
    }

    fn render(&mut self, layer: &Layer, out: &mut [Frame]) -> bool {
        for dest in out {
            let a = layer.sample(self.frame);
            let sample = if self.phase.remainder == 0 {
                a
            } else {
                let b = layer.sample(layer.wrap(self.frame + 1).min(layer.mapping.end - 1));
                mix(
                    a,
                    b,
                    (self.phase.remainder as f64 / self.phase.period as f64) as f32,
                )
            };
            let gain = self.gain * self.level();
            for c in 0..2 {
                dest[c] += sample[c] * gain;
            }
            self.age += 1;
            self.frame = layer.wrap(self.frame + self.phase.advance());
            if self.frame >= layer.mapping.end
                || (self.released_from.is_some() && self.age >= self.release)
            {
                return false;
            }
        }
        true
    }
}

pub(super) struct Multisample {
    layers: Box<[Layer]>,
    // In onset order. Stealing the oldest held voice never shifts a full pool.
    voices: VecDeque<Voice>,
    releasing: usize,
    starts: u64,
    rate: u32,
    bend: f64,
}

impl Multisample {
    pub fn new(map: &SamplerMap, recordings: &Recordings, rate: u32) -> Result<Self, EngineError> {
        let layers = map
            .layers
            .iter()
            .map(|mapping| {
                Ok(Layer {
                    source: recordings.source(mapping.recording)?,
                    highlight: 0,
                    mapping: mapping.clone(),
                })
            })
            .collect::<Result<_, EngineError>>()?;
        Ok(Self {
            layers,
            voices: VecDeque::with_capacity(VOICES),
            releasing: 0,
            starts: 0,
            rate,
            bend: 0.,
        })
    }

    fn trigger(
        &mut self,
        pitch: u8,
        velocity: u8,
        attack: f64,
        release: f64,
        controls: Option<&dyn Fn(usize, Param) -> f64>,
    ) -> bool {
        let mut started = false;
        let frames = |ms: f64| (ms * f64::from(self.rate) / 1000.).round() as u64;
        for (index, layer) in self.layers.iter_mut().enumerate() {
            let m = &layer.mapping;
            if !m.matches(pitch, velocity) {
                continue;
            }
            // Latch starts even if the whole hold fits inside a device callback.
            self.starts |= 1 << index;
            layer.highlight = self.rate / 8;
            let value = |key| controls.map_or_else(|| m.controls[&key], |read| read(index, key));
            let semitones = f64::from(pitch) - f64::from(m.root) + value(Param::Tune) / 100.;
            if self.voices.len() == VOICES {
                if self.releasing == 0 {
                    self.voices.pop_front();
                } else {
                    let oldest = self
                        .voices
                        .iter()
                        .position(|v| v.released_from.is_some())
                        .expect("counted release");
                    self.voices.remove(oldest);
                    self.releasing -= 1;
                }
            }
            started = true;
            self.voices.push_back(Voice {
                layer: index,
                pitch,
                frame: m.start,
                phase: Phase::new(layer.source.rate, self.rate, semitones + self.bend),
                semitones,
                gain: f32::from(velocity) / 127. * amplitude(value(Param::LayerGain)),
                age: 0,
                attack: frames(attack),
                decay: frames(value(Param::AmpDecay)),
                sustain: (value(Param::Sustain) / 100.) as f32,
                release: frames(release),
                released_from: None,
            });
        }
        started
    }
}

impl Instrument for Multisample {
    fn layout(&self) -> Layout {
        Layout::Stereo
    }
    fn note_on(&mut self, pitch: u8, velocity: u8, attack: f32, release: f32) {
        self.trigger(pitch, velocity, f64::from(attack), f64::from(release), None);
    }
    fn note_on_with_layers(
        &mut self,
        pitch: u8,
        velocity: u8,
        attack: f64,
        release: f64,
        controls: &dyn Fn(usize, Param) -> f64,
    ) -> bool {
        self.trigger(pitch, velocity, attack, release, Some(controls))
    }
    fn note_off(&mut self, pitch: u8) {
        self.voices.retain_mut(|v| {
            if v.pitch != pitch || v.released_from.is_some() {
                return true;
            }
            if v.release == 0 {
                return false;
            }
            self.releasing += 1;
            v.released_from = Some(v.level());
            v.age = 0;
            true
        });
    }
    fn expression(&mut self, lane: ExpressionLane, value: u16) {
        if lane == ExpressionLane::PitchBend {
            self.bend = 2. * ExpressionLane::bend(value);
            for voice in &mut self.voices {
                voice.phase.retune(
                    self.layers[voice.layer].source.rate,
                    self.rate,
                    voice.semitones + self.bend,
                );
            }
        }
    }
    fn render(&mut self, out: &mut [Frame]) {
        out.fill([0.; 2]);
        for layer in &mut self.layers {
            layer.highlight = layer.highlight.saturating_sub(out.len() as u32);
        }
        self.voices.retain_mut(|voice| {
            let alive = voice.render(&self.layers[voice.layer], out);
            if !alive && voice.released_from.is_some() {
                self.releasing -= 1;
            }
            alive
        });
    }
    fn active_voices(&self) -> u32 {
        self.voices.len() as u32
    }
    fn take_layer_activity(&mut self) -> Option<(u64, u64)> {
        let mut active = 0;
        for (index, layer) in self.layers.iter().enumerate() {
            if layer.highlight > 0 {
                active |= 1 << index;
            }
        }
        for voice in &self.voices {
            active |= 1 << voice.layer;
        }
        Some((active, std::mem::take(&mut self.starts)))
    }
    fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.highlight = 0;
        }
        self.voices.clear();
        self.releasing = 0;
        self.starts = 0;
        self.bend = 0.;
    }
}
