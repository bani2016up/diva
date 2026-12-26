//! Stereo built-ins share one sample processor between the live graph, offline render and preview.
mod biquad;
mod delay;
mod eq;
mod preview;
mod reverb_space;
mod rhythm;
mod splitter;
use crate::Layout;
pub(crate) use delay::{DelayLine, alignment};
use diva_domain::{Effect, Param};
pub use guitar_amp::guitar_amp_transfer;
pub use multiband::MultibandReading;
pub use preview::{SplitPreview, SplitPreviewSettings, splitter_preview};
pub(crate) use rhythm::RhythmTiming;
pub use rhythm::rhythm_gains;
pub use saturator::{SaturatorReading, saturator_transfer};
pub(crate) use splitter::{SplitChange, Splitter, split_choices};

pub(crate) type Frame = [f32; 2];

pub(crate) fn amplitude(db: f64) -> f32 {
    if db == 0. {
        1.
    } else {
        10f64.powf(db / 20.) as f32
    }
}

pub(crate) fn parameter_gain(key: Param, db: f64) -> f32 {
    if key == Param::UtilityGain && db == key.spec().min {
        0.
    } else {
        amplitude(db)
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

    fn rhythm_timing(self) -> RhythmTiming {
        RhythmTiming::default()
    }

    fn gain(self, key: Param) -> f32 {
        parameter_gain(key, self.value(key))
    }

    /// A fixed monitor uses None. Repeated bands use their prepared index.
    fn listening_to_band(self, _band: Option<usize>) -> bool {
        false
    }

    /// Offer an isolated sample while returning normal audio to the graph.
    fn monitor(self, _sample: Frame) {}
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

// Generate exhaustive, statically dispatched processors from one entry per
// module. EQ also needs the render mode and the ordered count of shelf bands.
macro_rules! processors {
    ($($kind:ident => $module:ident,)*) => {
        $(mod $module;)*

        enum Processor {
            Eq(eq::Eq),
            Delay(Box<delay::Processor>),
            ReverbSpace(Box<reverb_space::Processor>),
            Rhythm(Box<rhythm::Processor>),
            $($kind(Box<$module::Processor>),)*
        }

        pub(crate) fn technical_latency(effect: Effect, rate: u32) -> usize {
            match effect {
                Effect::Eq
                | Effect::Delay | Effect::TapeDelay | Effect::DiffuseDelay | Effect::RhythmDelay | Effect::LofiDelay
                | Effect::ReverbRoom | Effect::ReverbHall | Effect::ReverbPlate | Effect::ReverbModulated
                | Effect::Tremolo | Effect::AutoPan => 0,
                $(Effect::$kind => $module::Processor::latency(rate),)*
            }
        }

        impl Processor {
            fn prepare(effect: Effect, output: RenderRate, bands: usize) -> Self {
                match effect {
                    Effect::Eq => Self::Eq(eq::Eq::new(output, bands)),
                    Effect::Delay | Effect::TapeDelay | Effect::DiffuseDelay | Effect::RhythmDelay | Effect::LofiDelay => Self::Delay(Box::new(delay::Processor::new(effect, output.hz()))),
                    Effect::ReverbRoom | Effect::ReverbHall | Effect::ReverbPlate | Effect::ReverbModulated => {
                        Self::ReverbSpace(Box::new(reverb_space::Processor::new(effect, output.hz())))
                    }
                    Effect::Tremolo | Effect::AutoPan => Self::Rhythm(Box::new(rhythm::Processor::new(output.hz()))),
                    $(Effect::$kind => Self::$kind(Box::new($module::Processor::new(output.hz()))),)*
                }
            }

            fn reset(&mut self) {
                match self {
                    Self::Eq(eq) => eq.reset(),
                    Self::Delay(unit) => unit.reset(),
                    Self::ReverbSpace(unit) => unit.reset(),
                    Self::Rhythm(unit) => unit.reset(),
                    $(Self::$kind(unit) => unit.reset(),)*
                }
            }

            fn process(&mut self, kind: Effect, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
                match self {
                    Self::Eq(eq) => eq.process(input, controls),
                    Self::Delay(unit) => unit.process(input, aligned, controls),
                    Self::ReverbSpace(unit) => unit.process(input, aligned, controls),
                    Self::Rhythm(unit) => unit.process(kind, input, controls),
                    $(Self::$kind(unit) => unit.process(input, aligned, controls),)*
                }
            }
        }
    };
}

diva_domain::effect_catalog! {
    processors {
        Reverb => reverb,
        Compressor => compressor,
        Saturator => saturator,
        Bitcrusher => bitcrusher,
        GuitarAmp => guitar_amp,
        GuitarCabinet => guitar_cabinet,
        Utility => utility,
        MultibandDynamics => multiband,
    } fixtures {
        Jet => jet,
        Hollow => hollow,
    }
}

pub(crate) struct EffectUnit {
    pub(crate) kind: Effect,
    processor: Processor,
    dry: DelayLine<Frame>,
    bypass: bool,
}

impl EffectUnit {
    pub fn new(effect: Effect, rate: u32, bands: usize) -> Self {
        Self::prepare(effect, RenderRate::Audio(rate), bands)
    }

    fn prepare(effect: Effect, output: RenderRate, bands: usize) -> Self {
        Self {
            kind: effect,
            processor: Processor::prepare(effect, output, bands),
            dry: DelayLine::new(technical_latency(effect, output.hz())),
            bypass: false,
        }
    }

    pub fn latency(&self) -> usize {
        self.dry.len()
    }

    pub fn saturator(&self) -> Option<SaturatorReading> {
        match &self.processor {
            Processor::Saturator(unit) if !self.bypass => unit.reading(),
            _ => None,
        }
    }

    pub fn multiband(&self) -> Option<MultibandReading> {
        match &self.processor {
            Processor::MultibandDynamics(unit) if !self.bypass => Some(unit.reading()),
            _ => None,
        }
    }

    pub fn reset(&mut self) {
        self.dry.reset();
        self.reset_wet();
    }

    pub(crate) fn reset_on_loop(&mut self) {
        if self.kind.rhythm_parameters().is_none() {
            self.reset();
        }
    }

    pub(crate) fn reset_wet_on_loop(&mut self) {
        if self.kind.rhythm_parameters().is_none() {
            self.reset_wet();
        }
    }

    pub(crate) fn reset_wet(&mut self) {
        self.processor.reset();
    }

    pub fn process(&mut self, input: Frame, controls: impl EffectValues, bypass: bool) -> Frame {
        let aligned = self.dry.delay(input, self.latency());
        self.process_aligned(input, aligned, controls, bypass)
    }

    fn process_aligned(
        &mut self,
        input: Frame,
        aligned: Frame,
        controls: impl EffectValues,
        bypass: bool,
    ) -> Frame {
        // Preserve the filter history while bypassed so re-entry fills
        // the existing alignment window without a crossover reset.
        if bypass && let Processor::MultibandDynamics(unit) = &mut self.processor {
            self.bypass = true;
            return unit.bypass(input, aligned, controls);
        }
        let rhythmic = matches!(self.processor, Processor::Rhythm(_));
        if bypass != self.bypass {
            if !rhythmic && !matches!(self.processor, Processor::MultibandDynamics(_)) {
                self.reset_wet();
            }
            self.bypass = bypass;
        }
        // Keep the modulation clock advancing under bypass so enabling it
        // again resumes on the same beat.
        if bypass && !rhythmic {
            return aligned;
        }
        let wet = self.processor.process(self.kind, input, aligned, controls);
        if bypass { aligned } else { wet }
    }
}
