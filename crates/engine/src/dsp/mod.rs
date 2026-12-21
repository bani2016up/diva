//! Stereo built-ins share one sample processor between the live graph, offline render and preview.
mod delay;
mod eq;
mod preview;
mod reverb;
use crate::Layout;
pub(crate) use delay::{DelayLine, alignment};
use diva_domain::{Effect, Param};
pub use preview::{SplitPreview, SplitPreviewSettings, splitter_preview};

pub(crate) type Frame = [f32; 2];

pub(crate) fn amplitude(db: f64) -> f32 {
    if db == 0. {
        1.
    } else {
        10f64.powf(db / 20.) as f32
    }
}

pub(crate) fn balance([l, r]: Frame, layout: Layout, pan: f64) -> Frame {
    let angle = std::f64::consts::PI / 200.;
    match layout {
        Layout::Mono => {
            let (right, left) = ((pan + 100.) * angle * 0.5).sin_cos();
            [l * left as f32, l * right as f32]
        }
        Layout::Stereo if pan == 0. => [l, r],
        Layout::Stereo if pan > 0. => [l * (pan * angle).cos() as f32, r],
        Layout::Stereo => [l, r * (pan * angle).cos() as f32],
    }
}

fn mix(dry: Frame, wet: Frame, amount: f32) -> Frame {
    [
        dry[0] * (1. - amount) + amount * wet[0],
        dry[1] * (1. - amount) + amount * wet[1],
    ]
}

/// Live lanes and the synthetic preview read the same named inputs. Band slots
/// belong to one prepared graph. Only setup resolves project identities.
pub(crate) trait EffectValues: Copy {
    fn value(self, key: Param) -> f64;
    fn band(self, index: usize, key: Param) -> f64;
}

// A real output can run at the same sample rate as the synthetic comparison.
#[derive(Clone, Copy)]
enum RenderRate {
    Audio(u32),
    Preview,
}

impl RenderRate {
    fn hz(self) -> u32 {
        match self {
            Self::Audio(rate) => rate,
            Self::Preview => 8000,
        }
    }
}

enum Processor {
    Eq(eq::Eq),
    Delay(DelayLine<Frame>),
    Reverb(Box<reverb::Room>),
    Compressor {
        envelope: f32,
        attack: f32,
        release: f32,
    },
    Saturator,
}

pub(crate) struct EffectUnit {
    processor: Processor,
    rate: f64,
    bypass: bool,
}

impl EffectUnit {
    pub fn new(effect: Effect, rate: u32, bands: usize) -> Self {
        Self::prepare(effect, RenderRate::Audio(rate), bands)
    }

    fn prepare(effect: Effect, output: RenderRate, bands: usize) -> Self {
        let rate = output.hz();
        let time_constant = |seconds: f32| 1. - (-1. / (rate as f32 * seconds)).exp();
        let processor = match effect {
            Effect::Eq => Processor::Eq(eq::Eq::new(output, bands)),
            Effect::Reverb => Processor::Reverb(Box::new(reverb::Room::new(rate))),
            Effect::Delay => {
                // A whole note at 40 BPM needs six seconds even on an inactive Splitter.
                let frames = (f64::from(rate) * Param::Time.spec().max / 1000.).ceil();
                Processor::Delay(DelayLine::new(frames as usize))
            }
            Effect::Compressor => Processor::Compressor {
                envelope: 0.,
                attack: time_constant(0.002),
                release: time_constant(0.080),
            },
            Effect::Saturator => Processor::Saturator,
        };
        Self {
            processor,
            rate: rate.into(),
            bypass: false,
        }
    }

    pub fn latency(&self) -> usize {
        0
    }

    pub fn reset(&mut self) {
        match &mut self.processor {
            Processor::Eq(eq) => eq.reset(),
            Processor::Delay(line) => line.reset(),
            Processor::Reverb(room) => room.reset(),
            Processor::Compressor { envelope, .. } => *envelope = 0.,
            Processor::Saturator => (),
        }
    }

    pub fn process(&mut self, input: Frame, controls: impl EffectValues, bypass: bool) -> Frame {
        if bypass != self.bypass {
            self.reset();
            self.bypass = bypass;
        }
        if bypass {
            return input;
        }
        match &mut self.processor {
            Processor::Eq(eq) => eq.process(input, controls),
            Processor::Reverb(room) => room.process(
                input,
                [
                    controls.value(Param::Decay),
                    controls.value(Param::ReverbMix),
                ],
            ),
            Processor::Delay(line) => {
                let ms = controls.value(Param::Time);
                let feedback = controls.value(Param::Feedback);
                let delay = (self.rate * ms / 1000.).round() as usize;
                let echo = line.tap(delay);
                let coeff = (feedback / 100.) as f32;
                line.push([input[0] + coeff * echo[0], input[1] + coeff * echo[1]]);
                echo
            }
            Processor::Compressor {
                envelope,
                attack,
                release,
            } => {
                let db = controls.value(Param::Threshold);
                let ratio = controls.value(Param::Ratio);
                let peak = input[0].abs().max(input[1].abs());
                let coefficient = if peak > *envelope { *attack } else { *release };
                *envelope += coefficient * (peak - *envelope);
                let threshold = amplitude(db);
                if *envelope <= threshold {
                    return input;
                }
                let gain = (*envelope / threshold).powf(1. / ratio as f32 - 1.);
                input.map(|v| v * gain)
            }
            Processor::Saturator => {
                let drive = controls.value(Param::Drive);
                let amount = controls.value(Param::SaturatorMix);
                let gain = amplitude(drive);
                mix(
                    input,
                    input.map(|v| (v * gain).tanh()),
                    (amount / 100.) as f32,
                )
            }
        }
    }
}

pub(crate) struct Splitter {
    effects: [EffectUnit; 5],
    current: Option<Effect>,
    alignment: DelayLine<Frame>,
}

impl Splitter {
    pub fn new(rate: u32, bands: usize) -> Self {
        Self::prepare(RenderRate::Audio(rate), bands)
    }

    fn prepare(output: RenderRate, bands: usize) -> Self {
        let effects = Effect::ALL.map(|kind| EffectUnit::prepare(kind, output, bands));
        let latency = effects
            .iter()
            .map(EffectUnit::latency)
            .max()
            .unwrap_or_default();
        Self {
            effects,
            current: None,
            alignment: DelayLine::new(latency),
        }
    }
    pub fn latency(&self) -> usize {
        self.alignment.len()
    }
    pub fn reset(&mut self) {
        self.current = None;
        self.alignment.reset();
    }
    pub fn process(
        &mut self,
        input: Frame,
        kind: Effect,
        controls: impl EffectValues,
        bypass: bool,
    ) -> (Frame, Frame) {
        let fx = &mut self.effects[kind as usize];
        if self.current != Some(kind) {
            fx.reset();
            self.alignment.reset();
            self.current = Some(kind);
        }
        let a = fx.process(input, controls, bypass);
        let x = self.alignment.delay(input, fx.latency());
        (a, [x[0] - a[0], x[1] - a[1]])
    }
}
