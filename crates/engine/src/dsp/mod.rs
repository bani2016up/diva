//! Stereo built-ins share one sample processor between the live graph, offline render and preview.
mod biquad;
mod chorus;
pub(crate) mod convolution;
mod delay;
mod eq;
mod flanger;
mod gate;
pub(crate) mod master_limiter;
mod pitch_shifter;
mod preview;
mod reverb_space;
mod rhythm;
mod splitter;
pub(crate) mod true_peak;
mod vocoder;
use crate::Layout;
pub use auto_filter::AutoFilterResponse;
pub use compressor::compressor_output_db;
pub(crate) use compressor::{compressor_lookahead, lookahead_frames};
pub(crate) use delay::{DelayLine, alignment};
use diva_domain::{Effect, Param};
pub(crate) use eq::EqChange;
pub use eq::EqResponse;
pub use gate::{GateReading, GateState};
pub use guitar_amp::guitar_amp_transfer;
pub use multiband::MultibandReading;
pub use phaser::PhaserResponse;
pub use pitch_shifter::pitch_shifter_latency;
pub use preview::{SplitPreview, SplitPreviewSettings, splitter_preview};
pub(crate) use rhythm::RhythmTiming;
pub use rhythm::rhythm_gains;
pub use saturator::{SaturatorReading, saturator_transfer};
pub(crate) use splitter::{SplitChange, Splitter, split_choices};
pub(crate) use vocoder::MAX_BANDS as VOCODER_MAX_BANDS;
pub use vocoder::VocoderReading;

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
    (keyed { $($keyed:ident => $keyed_module:ident,)* } $($kind:ident => $module:ident,)*) => {
        $(mod $keyed_module;)*
        $(mod $module;)*

        enum Processor {
            Eq(Box<eq::Eq>),
            Gate(Box<gate::Processor>),
            ConvolutionReverb(Box<convolution::Processor>),
            Vocoder(Box<vocoder::Processor>),
            $($keyed(Box<$keyed_module::Processor>),)*
            Delay(Box<delay::Processor>),
            Flanger(Box<flanger::Processor>),
            ReverbSpace(Box<reverb_space::Processor>),
            Chorus(Box<chorus::Processor>),
            PitchShifter(Box<pitch_shifter::Processor>),
            Rhythm(Box<rhythm::Processor>),
            $($kind(Box<$module::Processor>),)*
        }

        pub(crate) fn technical_latency(effect: Effect, rate: u32, lookahead: usize) -> usize {
            match effect {
                Effect::Eq | Effect::Gate | Effect::DrumGate | Effect::Vocoder
                | Effect::Delay | Effect::TapeDelay | Effect::DiffuseDelay | Effect::RhythmDelay | Effect::LofiDelay
                | Effect::ReverbRoom | Effect::ReverbHall | Effect::ReverbPlate | Effect::ReverbModulated
                | Effect::ChorusClassic | Effect::ChorusEnsemble | Effect::Tremolo | Effect::AutoPan => 0,
                $(Effect::$keyed => lookahead,)*
                Effect::PitchShifter | Effect::VocalPitchShifter => pitch_shifter_latency(rate),
                Effect::ConvolutionReverb => convolution::Processor::latency(rate),
                Effect::Flanger | Effect::ThroughZeroFlanger => flanger::Processor::latency(effect, rate),
                $(Effect::$kind => $module::Processor::latency(rate),)*
            }
        }

        impl Processor {
            fn prepare(effect: Effect, output: RenderRate, bands: usize, latency: usize) -> Self {
                match effect {
                    Effect::Eq => Self::Eq(Box::new(eq::Eq::new(output, bands))),
                    Effect::Gate | Effect::DrumGate => {
                        Self::Gate(Box::new(gate::Processor::new(effect, output.hz())))
                    }
                    Effect::ConvolutionReverb => Self::ConvolutionReverb(Box::new(convolution::Processor::new(output.hz()))),
                    Effect::Vocoder => Self::Vocoder(Box::new(vocoder::Processor::new(output.hz()))),
                    $(Effect::$keyed => Self::$keyed(Box::new($keyed_module::Processor::new(output.hz(), latency))),)*
                    Effect::Delay | Effect::TapeDelay | Effect::DiffuseDelay | Effect::RhythmDelay | Effect::LofiDelay => Self::Delay(Box::new(delay::Processor::new(effect, output.hz()))),
                    Effect::ReverbRoom | Effect::ReverbHall | Effect::ReverbPlate | Effect::ReverbModulated => {
                        Self::ReverbSpace(Box::new(reverb_space::Processor::new(effect, output.hz())))
                    }
                    Effect::ChorusClassic | Effect::ChorusEnsemble => {
                        Self::Chorus(Box::new(chorus::Processor::new(effect, output.hz())))
                    }
                    Effect::PitchShifter | Effect::VocalPitchShifter => Self::PitchShifter(Box::new(
                        pitch_shifter::Processor::new(effect.pitch_parameters().unwrap(), output.hz()),
                    )),
                    Effect::Flanger | Effect::ThroughZeroFlanger => {
                        Self::Flanger(Box::new(flanger::Processor::new(effect, output.hz())))
                    }
                    Effect::Tremolo | Effect::AutoPan => Self::Rhythm(Box::new(rhythm::Processor::new(output.hz()))),
                    $(Effect::$kind => Self::$kind(Box::new($module::Processor::new(output.hz()))),)*
                }
            }

            fn reset(&mut self) {
                match self {
                    Self::Eq(eq) => eq.reset(),
                    Self::Gate(gate) => gate.reset(),
                    Self::ConvolutionReverb(unit) => unit.reset(),
                    Self::Vocoder(unit) => unit.reset(),
                    $(Self::$keyed(unit) => unit.reset(),)*
                    Self::Delay(unit) => unit.reset(),
                    Self::Flanger(unit) => unit.reset(),
                    Self::ReverbSpace(unit) => unit.reset(),
                    Self::Chorus(unit) => unit.reset(),
                    Self::PitchShifter(unit) => unit.reset(),
                    Self::Rhythm(unit) => unit.reset(),
                    $(Self::$kind(unit) => unit.reset(),)*
                }
            }

            fn process(&mut self, kind: Effect, input: Frame, aligned: Frame, sidechain: Option<Frame>, controls: impl EffectValues) -> Frame {
                match self {
                    Self::Eq(eq) => eq.process(input, controls),
                    Self::Gate(gate) => gate.process(input, sidechain, controls),
                    Self::ConvolutionReverb(unit) => unit.process(input, aligned, controls),
                    Self::Vocoder(unit) => unit.process(aligned, sidechain, controls),
                    $(Self::$keyed(unit) => unit.process(input, aligned, sidechain, controls),)*
                    Self::Delay(unit) => unit.process(input, aligned, controls),
                    Self::Flanger(unit) => unit.process(input, aligned, controls),
                    Self::ReverbSpace(unit) => unit.process(input, aligned, controls),
                    Self::Chorus(unit) => unit.process(input, aligned, controls),
                    Self::PitchShifter(unit) => unit.process(input, aligned, controls),
                    Self::Rhythm(unit) => unit.process(kind, input, controls),
                    $(Self::$kind(unit) => unit.process(input, aligned, controls),)*
                }
            }
        }
    };
}

diva_domain::effect_catalog! {
    processors {
        keyed { Compressor => compressor, }
        Reverb => reverb,
        Saturator => saturator,
        Bitcrusher => bitcrusher,
        GuitarAmp => guitar_amp,
        GuitarCabinet => guitar_cabinet,
        Utility => utility,
        MultibandDynamics => multiband,
        Phaser => phaser,
        FrequencyShifter => frequency_shifter,
        AutoFilter => auto_filter,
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

// Delayed dry samples may already carry the first frames of the next cycle.
// Keep their matching wet history in both inserts and Splitter processors.
fn preserve_wet_on_wrap(kind: Effect) -> bool {
    // Impulse responses keep their arrivals and decay across the loop boundary.
    kind.pitch_parameters().is_some()
        || kind.rhythm_parameters().is_some()
        || matches!(
            kind,
            Effect::ThroughZeroFlanger | Effect::ConvolutionReverb | Effect::FrequencyShifter
        )
}

impl EffectUnit {
    pub fn new(effect: Effect, rate: u32, bands: usize) -> Self {
        Self::with_lookahead(effect, rate, bands, 0)
    }

    pub fn with_lookahead(effect: Effect, rate: u32, bands: usize, lookahead: usize) -> Self {
        Self::prepare(effect, RenderRate::Audio(rate), bands, lookahead)
    }

    fn prepare(effect: Effect, output: RenderRate, bands: usize, lookahead: usize) -> Self {
        let latency = technical_latency(effect, output.hz(), lookahead);
        Self {
            kind: effect,
            processor: Processor::prepare(effect, output, bands, latency),
            dry: DelayLine::new(latency),
            bypass: false,
        }
    }

    pub fn update_eq(&mut self, change: &mut EqChange) {
        if let Processor::Eq(eq) = &mut self.processor {
            eq.update(change);
        }
    }

    pub fn eq_movement(&self, index: usize) -> f64 {
        match &self.processor {
            Processor::Eq(eq) => eq.movement(index),
            _ => 0.,
        }
    }

    pub fn capture_impulse(
        rate: u32,
        binding: diva_domain::ImpulseResponse,
        asset: &diva_domain::Asset,
        path: &std::path::Path,
        limits: convolution::Memory,
    ) -> Result<Self, crate::EngineError> {
        let response = convolution::Processor::capture(rate, binding, asset, path, limits)?;
        Ok(Self {
            kind: Effect::ConvolutionReverb,
            processor: Processor::ConvolutionReverb(Box::new(response)),
            dry: DelayLine::new(technical_latency(Effect::ConvolutionReverb, rate, 0)),
            bypass: false,
        })
    }

    pub fn convolution_memory(&self) -> usize {
        match &self.processor {
            Processor::ConvolutionReverb(unit) => unit.memory(),
            _ => 0,
        }
    }

    pub fn convolution_tail(&self, delay_ms: f64) -> usize {
        match &self.processor {
            Processor::ConvolutionReverb(unit) => unit.tail(delay_ms),
            _ => 0,
        }
    }

    pub fn impulse_audition(&self) -> bool {
        matches!(&self.processor, Processor::ConvolutionReverb(unit) if unit.has_response())
    }

    pub fn audition_response(&self, from: usize, out: &mut [Frame]) -> (usize, bool) {
        match &self.processor {
            Processor::ConvolutionReverb(unit) => unit.audition(from, out),
            _ => (0, true),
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

    pub fn auto_filter(&self) -> Option<AutoFilterResponse> {
        match &self.processor {
            Processor::AutoFilter(unit) if !self.bypass => unit.response(),
            _ => None,
        }
    }

    pub fn multiband(&self) -> Option<MultibandReading> {
        match &self.processor {
            Processor::MultibandDynamics(unit) if !self.bypass => Some(unit.reading()),
            _ => None,
        }
    }

    pub fn vocoder(&self) -> Option<VocoderReading> {
        match &self.processor {
            Processor::Vocoder(unit) if !self.bypass => unit.reading(),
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

    pub(crate) fn reset_wet(&mut self) {
        self.processor.reset();
    }

    #[cfg(test)]
    pub fn process(&mut self, input: Frame, controls: impl EffectValues, bypass: bool) -> Frame {
        self.process_keyed(input, None, controls, bypass)
    }

    pub fn process_keyed(
        &mut self,
        input: Frame,
        sidechain: Option<Frame>,
        controls: impl EffectValues,
        bypass: bool,
    ) -> Frame {
        let aligned = self.dry.delay(input, self.latency());
        self.process_aligned(input, aligned, sidechain, controls, bypass)
    }

    pub fn gate(&self) -> Option<GateReading> {
        match &self.processor {
            Processor::Gate(gate) if !self.bypass => Some(gate.reading()),
            _ => None,
        }
    }

    pub fn compressor_gain(&self) -> Option<f32> {
        match &self.processor {
            Processor::Compressor(compressor) if !self.bypass => Some(compressor.gain()),
            _ => None,
        }
    }

    pub(crate) fn wrap_wet(&mut self) {
        if !preserve_wet_on_wrap(self.kind) {
            self.reset_wet();
        }
    }

    fn process_aligned(
        &mut self,
        input: Frame,
        aligned: Frame,
        sidechain: Option<Frame>,
        controls: impl EffectValues,
        bypass: bool,
    ) -> Frame {
        // Preserve the filter history while bypassed so re-entry fills
        // the existing alignment window without a crossover reset.
        if self.kind.pitch_parameters().is_some() {
            // Keep the windows primed while bypass sounds the aligned dry route.
            self.bypass = bypass;
            let wet = self
                .processor
                .process(self.kind, input, aligned, sidechain, controls);
            return if bypass { aligned } else { wet };
        }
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
        if self.kind == Effect::Vocoder && controls.listening_to_band(None) {
            controls.monitor(aligned);
        }
        // Keep the modulation clock advancing under bypass so enabling it
        // again resumes on the same beat.
        if bypass && !rhythmic {
            return aligned;
        }
        let wet = self
            .processor
            .process(self.kind, input, aligned, sidechain, controls);
        if bypass { aligned } else { wet }
    }
}
