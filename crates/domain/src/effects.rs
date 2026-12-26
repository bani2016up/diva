//! Stable project identities and control ownership. Library order can change
//! independently of the append-only Splitter selector stored in automation.
use crate::{
    EqBand, Param, Target,
    delay::{DELAY, DIFFUSE_DELAY, LOFI_DELAY, RHYTHM_DELAY, TAPE_DELAY},
    multiband::MULTIBAND,
    pitch::{PITCH_SHIFTER, VOCAL_PITCH_SHIFTER},
    rhythm::{AUTO_PAN, TREMOLO},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy)]
enum Slot {
    Saved(usize),
    // Fixture slots never consume a permanent ID as the catalog grows.
    #[cfg(feature = "registry-fixtures")]
    Fixture(usize),
}

pub struct EffectInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub aliases: &'static str,
    pub description: &'static str,
    pub params: &'static [Param],
    /// None means standalone only, e.g. a processor requiring multiple inputs.
    selector: Option<Slot>,
    /// Reserve inexpensive processors in each Splitter. Prepare others on demand.
    pub warm: bool,
}

macro_rules! effect_parameters {
    ([$($param:ident),+ $(,)?]) => { &[$(Param::$param),+] };
    ($params:ident) => { $params };
}

macro_rules! catalog {
    ($($(#[$attr:meta])* $kind:ident, $id:literal, $name:literal, $category:literal,
        $aliases:literal, $description:literal, $slot:expr, $warm:literal,
        $params:tt;)*) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
        pub enum Effect {
            $($(#[$attr])* #[serde(rename=$id)] $kind,)*
        }
        impl Effect {
            pub const ALL: [Self; Self::COUNT] = [$($(#[$attr])* Self::$kind,)*];
            const COUNT: usize = [$($(#[$attr])* Self::$kind,)*].len();
            pub const fn info(self) -> &'static EffectInfo {
                match self {
                    $($(#[$attr])* Self::$kind => &EffectInfo{
                        id:$id, name:$name, category:$category, aliases:$aliases,
                        description:$description, selector:$slot, warm:$warm,
                        params:effect_parameters!($params),
                    },)*
                }
            }
        }
    };
}

catalog! {
    Eq, "eq", "EQ", "EQ & Filters", "equalizer equaliser tone bell notch shelf dynamic",
        "Shape frequency bands and control resonances dynamically.", Some(Slot::Saved(0)), true,
        [LowCut, HighShelf, ShelfFrequency, EqCutBypass, EqShelfBypass];
    AutoFilter, "auto-filter", "Auto Filter", "EQ & Filters", "resonant sweep lowpass highpass bandpass notch wah lfo envelope follower",
        "Sweeps a resonant cutoff with an LFO, Envelope Follower or automation.", Some(Slot::Saved(30)), false,
        [AutoFilterResponse, AutoFilterSlope, AutoFilterCutoff, AutoFilterResonance, AutoFilterDrive, AutoFilterBlend];
    Compressor, "compressor", "Compressor", "Dynamics", "comp compress",
        "Reduces the level above a threshold.", Some(Slot::Saved(3)), true,
        [Threshold, Ratio, CompressorAttack, CompressorRelease, CompressorKnee, CompressorResponse,
         CompressorMakeup, CompressorMix, SidechainHighPass, CompressorLookahead];
    Gate, "gate", "Gate", "Dynamics", "noise gate transparent cleanup sidechain",
        "Attenuates quiet passages with separate opening and closing levels.",
        Some(Slot::Saved(24)), false,
        [GateThreshold, GateHysteresis, GateRange, GateAttack, GateHold, GateRelease,
         GateHighPass, GateLowPass];
    DrumGate, "drum-gate", "Drum Gate", "Dynamics", "percussion transient spill bleed sidechain",
        "Shapes drum tails with a fast front-loaded opening response.",
        Some(Slot::Saved(25)), false,
        [DrumGateThreshold, DrumGateHysteresis, DrumGateRange, DrumGateAttack, DrumGateHold,
         DrumGateRelease, DrumGateHighPass, DrumGateLowPass];
    MultibandDynamics, "multiband-dynamics", "Multiband Dynamics", "Dynamics", "three band split crossover upward downward compressor",
        "Controls quiet and loud signals independently in three frequency bands.", Some(Slot::Saved(17)), false, MULTIBAND;
    Tremolo, "tremolo", "Tremolo", "Modulation", "amplitude modulation gain pulse chop",
        "Pulses the level of both channels together.", Some(Slot::Saved(27)), false, TREMOLO;
    AutoPan, "auto-pan", "Auto Pan", "Modulation", "autopan panner stereo motion balance",
        "Moves a signal rhythmically across the stereo field.", Some(Slot::Saved(28)), false, AUTO_PAN;
    Saturator, "saturator", "Saturator", "Distortion", "drive saturation dirt",
        "Shapes the signal with selectable distortion curves.", Some(Slot::Saved(4)), true,
        [Drive, SaturatorMix, SaturatorCurve, SaturatorOutput, SaturatorBass, SaturatorTreble,
            SaturatorBand, SaturatorCrossover, SaturatorLowDrive, SaturatorQuality];
    Bitcrusher, "bitcrusher", "Bitcrusher", "Distortion", "quantize digital sampler downsample alias lo-fi",
        "Reduces bit depth and holds samples at a lower rate.", Some(Slot::Saved(5)), false,
        [CrusherDepth, CrusherMix, CrusherHold, CrusherRate, CrusherPreFilter, CrusherPostFilter,
            CrusherDrive, CrusherTrim, CrusherJitter];
    GuitarAmp, "guitar-amp", "Guitar Amp", "Distortion", "electric preamp overdrive breakup",
        "Shapes a direct guitar with clean, edge of breakup or driven gain.", Some(Slot::Saved(15)), false,
        [GuitarAmpMode, GuitarAmpDrive, GuitarAmpTrim];
    GuitarCabinet, "guitar-cabinet", "Guitar Cabinet", "EQ & Filters", "cab speaker open back closed back",
        "Voices the amp output as an open-back or closed-back guitar speaker.", Some(Slot::Saved(16)), false,
        [GuitarCabinetVoicing, GuitarCabinetTrim];
    Flanger, "flanger", "Flanger", "Modulation", "classic flanging swept comb",
        "Sweeps a short delay against the dry input for a moving comb.", Some(Slot::Saved(22)), false,
        [FlangerBaseDelay, FlangerDepth, FlangerRate, FlangerStereoPhase,
         FlangerFeedback, FlangerMix, FlangerSweepMode, FlangerPosition];
    ThroughZeroFlanger, "through-zero-flanger", "Through-Zero Flanger", "Modulation", "tape flanging phase null cancellation comb",
        "Sweeps an inverted delay across the dry reference for tape-style cancellation.", Some(Slot::Saved(23)), false,
        [ThroughZeroFlangerBaseDelay, ThroughZeroFlangerDepth, ThroughZeroFlangerRate, ThroughZeroFlangerStereoPhase,
         ThroughZeroFlangerFeedback, ThroughZeroFlangerMix, ThroughZeroFlangerSweepMode, ThroughZeroFlangerPosition];
    Delay, "delay", "Delay", "Time & Space", "echo",
        "Repeats the signal as echoes.", Some(Slot::Saved(2)), false, DELAY;
    TapeDelay, "tape-delay", "Tape Delay", "Time & Space", "tape echo drive flutter",
        "Rounds and darkens each repeat with a driven feedback loop.", Some(Slot::Saved(7)), false, TAPE_DELAY;
    DiffuseDelay, "diffuse-delay", "Diffuse Delay", "Time & Space", "diffuse delay smeared ambient echo",
        "Spreads each repeat into a stereo cloud of reflections.", Some(Slot::Saved(8)), false, DIFFUSE_DELAY;
    RhythmDelay, "rhythm-delay", "Rhythm Delay", "Time & Space", "rhythm multi tap swing echo",
        "Adds weighted taps to each echo cycle.", Some(Slot::Saved(9)), false, RHYTHM_DELAY;
    LofiDelay, "lofi-delay", "Lo-Fi Delay", "Time & Space", "lo-fi lofi digital degraded echo",
        "Degrades each repeat with a lower clock rate and reduced resolution.", Some(Slot::Saved(10)), false, LOFI_DELAY;
    Reverb, "reverb", "Reverb", "Time & Space", "room hall",
        "Adds reflections and a decay tail.", Some(Slot::Saved(1)), false, [Decay, ReverbMix];
    ConvolutionReverb, "convolution-reverb", "Convolution Reverb", "Time & Space", "impulse response convolution ir space",
        "Recreates a space from a collected stereo or mono impulse response.", None, false,
        [ConvolutionPreDelay, ConvolutionMix, ConvolutionLowCut, ConvolutionHighCut, ConvolutionGain];
    FrequencyShifter, "frequency-shifter", "Frequency Shifter", "Modulation", "frequency shift hz single sideband inharmonic",
        "Moves partials by a signed frequency offset.", Some(Slot::Saved(29)), false,
        [ShiftHz, ShiftFine, ShiftStereo, ShiftFeedback, ShiftMix];
    Utility, "utility", "Utility", "Utility", "gain width stereo mid side polarity bass balance dc trim",
        "Routes channels and adjusts level, stereo image and mono compatibility.",
        Some(Slot::Saved(6)), false,
        [UtilityInvertLeft, UtilityInvertRight, UtilityChannel, UtilityMode, UtilityWidth,
         UtilityMidSide, UtilityMono, UtilityBassMono, UtilityCrossover, UtilityDc, UtilityGain,
         UtilityBalance, UtilityMute];
    ReverbRoom, "reverb-room", "Room Reverb", "Time & Space", "drums ambience reflections chamber",
        "A close space with prominent wall reflections.", Some(Slot::Saved(11)), false,
        [RoomDecay, RoomMix, RoomPreDelay, RoomSize, RoomReflections, RoomDiffusion, RoomLowDecay, RoomHighDecay, RoomModulation, RoomModRate, RoomWidth];
    ReverbHall, "reverb-hall", "Hall Reverb", "Time & Space", "hall concert acoustic",
        "A spacious hall with a gradual diffuse buildup.", Some(Slot::Saved(12)), false,
        [HallDecay, HallMix, HallPreDelay, HallSize, HallReflections, HallDiffusion, HallLowDecay, HallHighDecay, HallModulation, HallModRate, HallWidth];
    ReverbPlate, "reverb-plate", "Plate Reverb", "Time & Space", "plate vocals dense bright",
        "A dense bright tail with a quick onset.", Some(Slot::Saved(13)), false,
        [PlateDecay, PlateMix, PlatePreDelay, PlateSize, PlateReflections, PlateDiffusion, PlateLowDecay, PlateHighDecay, PlateModulation, PlateModRate, PlateWidth];
    ReverbModulated, "reverb-modulated", "Modulated Reverb", "Time & Space", "ambient pad space moving",
        "A wide, moving reverb with a long diffuse tail.", Some(Slot::Saved(14)), false,
        [ModulatedDecay, ModulatedMix, ModulatedPreDelay, ModulatedSize, ModulatedReflections, ModulatedDiffusion, ModulatedLowDecay, ModulatedHighDecay, ModulatedModulation, ModulatedModRate, ModulatedWidth];
    ChorusClassic, "chorus-classic", "Classic Chorus", "Modulation", "chorus stereo keys guitar widen doubling",
        "Adds compact stereo movement with two phase-offset delays.", Some(Slot::Saved(18)), false,
        [ClassicChorusRate, ClassicChorusDepth, ClassicChorusWidth, ClassicChorusMix, ClassicChorusLowCut];
    ChorusEnsemble, "chorus-ensemble", "Ensemble Chorus", "Modulation", "chorus three voice ensemble pad widen",
        "Widens sustained sounds with three independently phased voices.", Some(Slot::Saved(19)), false,
        [EnsembleChorusRate, EnsembleChorusDepth, EnsembleChorusWidth, EnsembleChorusMix, EnsembleChorusLowCut];
    PitchShifter, "pitch-shifter", "Pitch Shifter", "Pitch", "transpose semitones cents chords textures",
        "Transposes stereo audio at its original duration.", Some(Slot::Saved(20)), false, PITCH_SHIFTER;
    VocalPitchShifter, "vocal-pitch-shifter", "Vocal Pitch Shifter", "Pitch", "voice vocal transpose formants",
        "Shifts vocal pitch with optional formant preservation.", Some(Slot::Saved(21)), false, VOCAL_PITCH_SHIFTER;
    Phaser, "phaser", "Phaser", "Modulation", "vintage all-pass notch sweep",
        "Sweeps notches with four, eight or twelve all-pass stages.", Some(Slot::Saved(26)), false,
        [PhaserCenter, PhaserSpan, PhaserSweep, PhaserPosition, PhaserRate, PhaserStereo,
            PhaserStages, PhaserFeedback, PhaserBlend];
    Vocoder, "vocoder", "Vocoder", "Spectral", "voice robot speech formant carrier modulator",
        "Shapes a carrier with the spectral envelopes of a separate modulator.", None, false,
        [VocoderBands, VocoderShift, VocoderLow, VocoderHigh, VocoderAttack, VocoderRelease,
         VocoderLevel, VocoderMix, VocoderUnvoiced];
    #[cfg(feature="registry-fixtures")]
    Hollow, "hollow", "Hollow", "Flanger", "flanger negative",
        "Inverted comb with eleven frames of latency.", Some(Slot::Fixture(1)), false, [HollowDepth];
    #[cfg(feature="registry-fixtures")]
    Jet, "jet", "Jet", "Flanger", "flanger positive",
        "Positive moving comb.", Some(Slot::Fixture(2)), false, [JetDepth];
}

/// Named control roles shared by the four algorithmic spaces. The catalog
/// lists these keys in dial order for each space.
#[derive(Clone, Copy)]
pub struct ReverbKeys {
    pub decay: Param,
    pub mix: Param,
    pub pre_delay: Param,
    pub size: Param,
    pub reflections: Param,
    pub diffusion: Param,
    pub low_decay: Param,
    pub high_decay: Param,
    pub modulation: Param,
    pub mod_rate: Param,
    pub width: Param,
}

impl Effect {
    pub const fn reverb_keys(self) -> Option<ReverbKeys> {
        match self {
            Self::ReverbRoom | Self::ReverbHall | Self::ReverbPlate | Self::ReverbModulated => {
                let [
                    decay,
                    mix,
                    pre_delay,
                    size,
                    reflections,
                    diffusion,
                    low_decay,
                    high_decay,
                    modulation,
                    mod_rate,
                    width,
                ] = self.params()
                else {
                    unreachable!();
                };
                Some(ReverbKeys {
                    decay: *decay,
                    mix: *mix,
                    pre_delay: *pre_delay,
                    size: *size,
                    reflections: *reflections,
                    diffusion: *diffusion,
                    low_decay: *low_decay,
                    high_decay: *high_decay,
                    modulation: *modulation,
                    mod_rate: *mod_rate,
                    width: *width,
                })
            }
            _ => None,
        }
    }

    pub const fn params(self) -> &'static [Param] {
        self.info().params
    }

    pub const fn uses_sidechain(self) -> bool {
        matches!(self, Self::Compressor | Self::Vocoder) || self.is_gate()
    }

    pub const fn is_gate(self) -> bool {
        matches!(self, Self::Gate | Self::DrumGate)
    }

    pub const fn selector(self) -> Option<usize> {
        match self.info().selector {
            Some(Slot::Saved(index)) => Some(index),
            #[cfg(feature = "registry-fixtures")]
            Some(Slot::Fixture(from_end)) => Some(Self::SLOTS - from_end),
            None => None,
        }
    }

    pub fn owns(self, target: Target) -> bool {
        match target {
            Target::Node(_, key) => self.params().contains(&key),
            Target::Band(_, _, key) => self == Self::Eq && EqBand::PARAMS.contains(&key),
            Target::Connection(..) | Target::Layer(..) | Target::Vst3(..) => false,
        }
    }

    /// The catalog may interleave standalone effects. Every saved selector
    /// must occur exactly once, with no gaps or duplicate numbers.
    const SLOTS: usize = {
        let (mut count, mut i) = (0, 0);
        while i < Self::ALL.len() {
            if Self::ALL[i].info().selector.is_some() {
                count += 1;
            }
            i += 1;
        }
        count
    };
    /// Persistent selector order, independent of Library display order.
    pub const SPLITTER: [Self; Self::SLOTS] = {
        let mut table = [Self::Eq; Self::SLOTS];
        let mut used = [false; Self::SLOTS];
        let mut i = 0;
        while i < Self::ALL.len() {
            let effect = Self::ALL[i];
            if let Some(slot) = effect.selector() {
                assert!(
                    slot < Self::SLOTS && !used[slot],
                    "invalid Splitter selector"
                );
                table[slot] = effect;
                used[slot] = true;
            }
            i += 1;
        }
        table
    };
    pub(crate) const CHOICES: [&'static str; Self::SLOTS] = {
        let mut choices = [""; Self::SLOTS];
        let mut i = 0;
        while i < Self::SLOTS {
            choices[i] = Self::SPLITTER[i].info().name;
            i += 1;
        }
        choices
    };
    pub fn from_selector(index: usize) -> Option<Self> {
        Self::SPLITTER.get(index).copied()
    }

    /// Reject malformed unvalidated values before Rust can truncate a float to a slot.
    pub fn from_value(value: f64) -> Option<Self> {
        if !Param::Effect.spec().accepts(value) {
            return None;
        }
        Self::from_selector(value as usize)
    }
}

/// Add the fine offset and spread the two channels by the signed stereo amount.
pub fn frequency_shift_offsets(hz: f64, fine: f64, stereo: f64) -> [f64; 2] {
    let center = hz + fine;
    let spread = stereo / 2.;
    [center - spread, center + spread]
}

// Cargo can enable this domain feature through a sibling crate. Select extra
// arms here, alongside the enum, so mixed-feature builds remain exhaustive.
#[doc(hidden)]
#[macro_export]
#[cfg(feature = "registry-fixtures")]
macro_rules! effect_catalog {
    ($consumer:ident { $($base:tt)* } fixtures { $($extra:tt)* }) => {
        $consumer! { $($base)* $($extra)* }
    };
    (match ($value:expr) { $($base:tt)* } fixtures { $($extra:tt)* }) => {
        match $value { $($base)* $($extra)* }
    };
}

#[doc(hidden)]
#[macro_export]
#[cfg(not(feature = "registry-fixtures"))]
macro_rules! effect_catalog {
    ($consumer:ident { $($base:tt)* } fixtures { $($extra:tt)* }) => {
        $consumer! { $($base)* }
    };
    (match ($value:expr) { $($base:tt)* } fixtures { $($extra:tt)* }) => {
        match $value { $($base)* }
    };
}
