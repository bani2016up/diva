use crate::{Id, Time};
use serde::{Deserialize, Serialize};

/// Stable keys for exposed musical controls. Distinct mixes keep each Splitter preset independent.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Param {
    VelocityScale,
    LfoRate,
    LfoPhase,
    LfoShape,
    LfoPolarity,
    Mute,
    Solo,
    Direction,
    ArpStyle,
    ArpRate,
    ArpGate,
    ArpHold,
    ArpDistance,
    ArpUnit,
    ArpSteps,
    ArpFollowScale,
    ArpRoot,
    ArpScale,
    ArpOffset,
    ArpGroove,
    ArpGrooveAmount,
    ArpRetrigger,
    ArpInterval,
    ArpRepeats,
    ArpVelocity,
    ArpTarget,
    ArpDecay,
    ArpVelocityReset,
    Bypass,
    Volume,
    Pan,
    Attack,
    Release,
    Send,
    Depth,
    #[cfg(feature = "registry-fixtures")]
    FixtureLevel,
    Tap,
    LowCut,
    HighShelf,
    ShelfFrequency,
    Decay,
    ReverbMix,
    ConvolutionPreDelay,
    ConvolutionMix,
    ConvolutionLowCut,
    ConvolutionHighCut,
    ConvolutionGain,
    Time,
    Feedback,
    FollowerSensitivity,
    FollowerAttack,
    FollowerRelease,
    FollowerPolarity,
    Threshold,
    Ratio,
    CompressorAttack,
    CompressorRelease,
    CompressorKnee,
    CompressorResponse,
    CompressorMakeup,
    CompressorMix,
    SidechainHighPass,
    CompressorLookahead,
    Drive,
    SaturatorMix,
    CrusherDepth,
    CrusherMix,
    CrusherHold,
    CrusherRate,
    CrusherPreFilter,
    CrusherPostFilter,
    CrusherDrive,
    CrusherTrim,
    CrusherJitter,
    GuitarAmpMode,
    GuitarAmpDrive,
    GuitarAmpTrim,
    GuitarCabinetVoicing,
    GuitarCabinetTrim,
    #[cfg(feature = "registry-fixtures")]
    JetDepth,
    #[cfg(feature = "registry-fixtures")]
    HollowDepth,
    Effect,
    Frequency,
    Gain,
    EqCutBypass,
    EqShelfBypass,
    EqShape,
    EqSlope,
    EqQ,
    EqRange,
    EqThreshold,
    Limiter,
    LimiterDrive,
    LimiterCeiling,
    LimiterRelease,
    SaturatorCurve,
    SaturatorOutput,
    SaturatorBass,
    SaturatorTreble,
    SaturatorBand,
    SaturatorCrossover,
    SaturatorLowDrive,
    SaturatorQuality,
    UtilityInvertLeft,
    UtilityInvertRight,
    UtilityChannel,
    UtilityMode,
    UtilityWidth,
    UtilityMidSide,
    UtilityMono,
    UtilityBassMono,
    UtilityCrossover,
    UtilityDc,
    UtilityGain,
    UtilityBalance,
    UtilityMute,
    Tune,
    LayerGain,
    AmpDecay,
    Sustain,
    Vst3Normalized,
    DelayMix,
    DelayStereo,
    DelayRightTime,
    DelayTransition,
    DelayLowCut,
    DelayHighCut,
    DelayModDepth,
    DelayModRate,
    TapeDelayTime,
    TapeDelayFeedback,
    TapeDelayMix,
    TapeDelayStereo,
    TapeDelayRightTime,
    TapeDelayTransition,
    TapeDelayLowCut,
    TapeDelayHighCut,
    TapeDelayModDepth,
    TapeDelayModRate,
    TapeDelayDrive,
    DiffuseDelayTime,
    DiffuseDelayFeedback,
    DiffuseDelayMix,
    DiffuseDelayStereo,
    DiffuseDelayRightTime,
    DiffuseDelayTransition,
    DiffuseDelayLowCut,
    DiffuseDelayHighCut,
    DiffuseDelayModDepth,
    DiffuseDelayModRate,
    DiffuseDelayDiffusion,
    RhythmDelayTime,
    RhythmDelayFeedback,
    RhythmDelayMix,
    RhythmDelayStereo,
    RhythmDelayRightTime,
    RhythmDelayTransition,
    RhythmDelayLowCut,
    RhythmDelayHighCut,
    RhythmDelayModDepth,
    RhythmDelayModRate,
    RhythmDelayPattern,
    LofiDelayTime,
    LofiDelayFeedback,
    LofiDelayMix,
    LofiDelayStereo,
    LofiDelayRightTime,
    LofiDelayTransition,
    LofiDelayLowCut,
    LofiDelayHighCut,
    LofiDelayModDepth,
    LofiDelayModRate,
    LofiDelayWear,
    RoomDecay,
    RoomMix,
    RoomPreDelay,
    RoomSize,
    RoomReflections,
    RoomDiffusion,
    RoomLowDecay,
    RoomHighDecay,
    RoomModulation,
    RoomModRate,
    RoomWidth,
    HallDecay,
    HallMix,
    HallPreDelay,
    HallSize,
    HallReflections,
    HallDiffusion,
    HallLowDecay,
    HallHighDecay,
    HallModulation,
    HallModRate,
    HallWidth,
    PlateDecay,
    PlateMix,
    PlatePreDelay,
    PlateSize,
    PlateReflections,
    PlateDiffusion,
    PlateLowDecay,
    PlateHighDecay,
    PlateModulation,
    PlateModRate,
    PlateWidth,
    ModulatedDecay,
    ModulatedMix,
    ModulatedPreDelay,
    ModulatedSize,
    ModulatedReflections,
    ModulatedDiffusion,
    ModulatedLowDecay,
    ModulatedHighDecay,
    ModulatedModulation,
    ModulatedModRate,
    ModulatedWidth,
    SynthCutoff,
    SynthMotion,
    FlangerBaseDelay,
    FlangerDepth,
    FlangerRate,
    FlangerStereoPhase,
    FlangerFeedback,
    FlangerMix,
    FlangerSweepMode,
    FlangerPosition,
    ThroughZeroFlangerBaseDelay,
    ThroughZeroFlangerDepth,
    ThroughZeroFlangerRate,
    ThroughZeroFlangerStereoPhase,
    ThroughZeroFlangerFeedback,
    ThroughZeroFlangerMix,
    ThroughZeroFlangerSweepMode,
    ThroughZeroFlangerPosition,
    MultibandLowerCrossover,
    MultibandUpperCrossover,
    MultibandLowUpThreshold,
    MultibandLowUpRatio,
    MultibandLowDownThreshold,
    MultibandLowDownRatio,
    MultibandLowAttack,
    MultibandLowRelease,
    MultibandLowGain,
    MultibandLowBypass,
    MultibandMidUpThreshold,
    MultibandMidUpRatio,
    MultibandMidDownThreshold,
    MultibandMidDownRatio,
    MultibandMidAttack,
    MultibandMidRelease,
    MultibandMidGain,
    MultibandMidBypass,
    MultibandHighUpThreshold,
    MultibandHighUpRatio,
    MultibandHighDownThreshold,
    MultibandHighDownRatio,
    MultibandHighAttack,
    MultibandHighRelease,
    MultibandHighGain,
    MultibandHighBypass,
    ClassicChorusRate,
    ClassicChorusDepth,
    ClassicChorusWidth,
    ClassicChorusMix,
    ClassicChorusLowCut,
    EnsembleChorusRate,
    EnsembleChorusDepth,
    EnsembleChorusWidth,
    EnsembleChorusMix,
    EnsembleChorusLowCut,
    PitchSemitones,
    PitchCents,
    PitchWet,
    VocalPitchSemitones,
    VocalPitchCents,
    VocalPitchWet,
    VocalPitchFormants,
    VocoderBands,
    VocoderShift,
    VocoderLow,
    VocoderHigh,
    VocoderAttack,
    VocoderRelease,
    VocoderLevel,
    VocoderMix,
    VocoderUnvoiced,
    GateThreshold,
    GateHysteresis,
    GateRange,
    GateAttack,
    GateHold,
    GateRelease,
    GateHighPass,
    GateLowPass,
    DrumGateThreshold,
    DrumGateHysteresis,
    DrumGateRange,
    DrumGateAttack,
    DrumGateHold,
    DrumGateRelease,
    DrumGateHighPass,
    DrumGateLowPass,
    PhaserCenter,
    PhaserSpan,
    PhaserSweep,
    PhaserPosition,
    PhaserRate,
    PhaserStereo,
    PhaserStages,
    PhaserFeedback,
    PhaserBlend,
    TremoloRate,
    TremoloDepth,
    TremoloWaveform,
    TremoloSmoothness,
    TremoloPhase,
    TremoloRestart,
    AutoPanRate,
    AutoPanDepth,
    AutoPanWaveform,
    AutoPanSmoothness,
    AutoPanPhase,
    AutoPanRestart,
    ShiftHz,
    ShiftFine,
    ShiftStereo,
    ShiftFeedback,
    ShiftMix,
    AutoFilterResponse,
    AutoFilterSlope,
    AutoFilterCutoff,
    AutoFilterResonance,
    AutoFilterDrive,
    AutoFilterBlend,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub name: &'static str,
    pub units: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub precision: u8,
    pub choices: &'static [&'static str],
}

impl Spec {
    const fn range(
        name: &'static str,
        units: &'static str,
        min: f64,
        max: f64,
        default: f64,
        precision: u8,
    ) -> Self {
        Self {
            name,
            units,
            min,
            max,
            default,
            precision,
            choices: &[],
        }
    }

    const fn discrete(name: &'static str, choices: &'static [&'static str]) -> Self {
        Self {
            choices,
            ..Self::range(name, "", 0., choices.len() as f64 - 1., 0., 0)
        }
    }

    /// Apply a sum of signed full-span offsets once, in processor units.
    pub fn modulated(self, base: f64, offset: f64) -> f64 {
        (base + (self.max - self.min) * offset).clamp(self.min, self.max)
    }

    pub fn accepts(self, value: f64) -> bool {
        (self.min..=self.max).contains(&value) && (self.choices.is_empty() || value.fract() == 0.)
    }
}

impl Param {
    pub const fn spec(self) -> Spec {
        match self {
            Self::Tune => Spec::range("Tune", "ct", -2400., 2400., 0., 0),
            Self::LayerGain => Spec::range("Gain", "dB", -48., 12., 0., 1),
            Self::AmpDecay => Spec::range("Decay", "ms", 0., 6000., 100., 0),
            Self::SynthCutoff => Spec::range("Cutoff", "%", 0., 100., 51., 0),
            Self::SynthMotion => Spec::range("Motion", "%", 0., 100., 22., 0),
            Self::Sustain => Spec::range("Sustain", "%", 0., 100., 100., 0),
            Self::VocoderBands => Spec {
                default: 2.,
                ..Spec::discrete("Bands", &["8", "12", "16", "24"])
            },
            Self::VocoderShift => Spec::range("Shift", "st", -12., 12., 0., 1),
            Self::VocoderLow => Spec::range("Low", "Hz", 60., 800., 100., 0),
            Self::VocoderHigh => Spec::range("High", "Hz", 1600., 18000., 8000., 0),
            Self::VocoderAttack => Spec::range("Attack", "ms", 0.1, 6000., 8., 1),
            Self::VocoderRelease => Spec::range("Release", "ms", 1., 6000., 60., 1),
            Self::VocoderLevel => Spec::range("Level", "dB", -36., 24., 0., 1),
            Self::VocoderMix => Spec::range("Mix", "%", 0., 100., 100., 0),
            Self::VocoderUnvoiced => Spec::range("Unvoiced", "%", 0., 100., 25., 0),
            Self::VelocityScale => Spec::range("Velocity scale", "%", 1., 150., 100., 0),
            Self::LfoRate => Spec::range("Rate", "Hz", 0.01, 128., 2., 2),
            Self::LfoPhase => Spec::range("Phase offset", "°", 0., 360., 0., 0),
            Self::LfoShape => Spec::discrete("Waveform", &crate::LfoShape::CHOICES),
            Self::LfoPolarity => Spec::discrete("Polarity", &["Bipolar", "Unipolar"]),
            Self::Mute => Spec::discrete("Mute", &["Off", "On"]),
            Self::Solo => Spec::discrete("Solo", &["Off", "On"]),
            Self::Direction => Spec::discrete("Direction", &["Up", "Down"]),
            Self::ArpStyle => Spec::discrete("Style", crate::ArpeggioStyle::NAMES),
            Self::ArpRate => Spec::range("Rate", "ms", 1., 6000., 250., 0),
            Self::ArpGate => Spec::range("Gate", "%", 1., 200., 100., 0),
            Self::ArpHold => Spec::discrete("Hold", &["Off", "On"]),
            Self::ArpDistance => Spec::range("Distance", "", -48., 48., 12., 0),
            Self::ArpUnit => Spec::discrete("Unit", &["Semitones", "Octaves", "Scale degrees"]),
            Self::ArpSteps => Spec::range("Steps", "", 0., 8., 0., 0),
            Self::ArpFollowScale => Spec::discrete("Project scale", &["Off", "On"]),
            Self::ArpRoot => Spec::discrete(
                "Root",
                &[
                    "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
                ],
            ),
            Self::ArpScale => Spec::discrete(
                "Scale",
                &[
                    "Major",
                    "Minor",
                    "Dorian",
                    "Phrygian",
                    "Lydian",
                    "Mixolydian",
                    "Locrian",
                ],
            ),
            Self::ArpOffset => Spec::range("Offset", "", 0., 127., 0., 0),
            Self::ArpGroove => {
                const GROOVES: &[&str] = &[
                    crate::Groove::Straight.label(),
                    crate::Groove::Swing.label(),
                    crate::Groove::PushPull.label(),
                ];
                Spec::discrete("Groove", GROOVES)
            }
            Self::ArpGrooveAmount => Spec::range("Amount", "%", 0., 100., 100., 0),
            Self::ArpRetrigger => Spec::discrete("Retrigger", &["Off", "Note", "Beat"]),
            Self::ArpInterval => Spec::discrete(
                "Interval",
                &[
                    "1 bar", "2 bars", "4 bars", "8 bars", "1/32", "1/16", "1/12", "1/8", "1/6",
                    "1/4", "1/3", "1/2", "1/1",
                ],
            ),
            Self::ArpRepeats => Spec::range("Repeats", "", 0., 64., 0., 0),
            Self::ArpVelocity => Spec::discrete("Velocity", &["Off", "On"]),
            Self::ArpTarget => Spec::range("Target", "", 0., 127., 64., 0),
            Self::ArpDecay => Spec::range("Decay", "ms", 1., 60000., 1000., 0),
            Self::ArpVelocityReset => Spec::discrete("Reset velocity", &["Off", "On"]),
            Self::Bypass => Spec::discrete("Bypass", &["Off", "On"]),
            Self::Volume => Spec::range("Volume", "dB", -30., 6., 0., 1),
            Self::Pan => Spec::range("Pan", "", -100., 100., 0., 0),
            Self::Attack => Spec::range("Attack", "ms", 0., 6000., 40., 0),
            Self::Release => Spec::range("Release", "ms", 0., 6000., 640., 0),
            Self::Depth => Spec::range("Depth", "", -1., 1., 0.25, 3),
            #[cfg(feature = "registry-fixtures")]
            Self::FixtureLevel => Spec::range("Level", "", -1., 1., 1., 3),
            Self::Send => Spec::range("Send", "dB", -48., 12., 0., 1),
            Self::Tap => Spec::discrete("Tap", &["Post", "Pre"]),
            Self::LowCut => Spec::range("Low cut", "Hz", 20., 500., 86., 0),
            Self::HighShelf => Spec::range("High shelf", "dB", -9., 9., 3., 1),
            Self::ShelfFrequency => Spec::range("Shelf freq", "Hz", 20., 10000., 5000., 0),
            Self::Frequency => Spec::range("Frequency", "Hz", 20., 20000., 1000., 0),
            Self::EqCutBypass => Spec::discrete("Cut bypass", &["Off", "On"]),
            Self::EqShelfBypass => Spec::discrete("Shelf bypass", &["Off", "On"]),
            Self::EqShape => Spec::discrete("Shape", &crate::EqShape::NAMES),
            Self::EqSlope => Spec::discrete(
                "Slope",
                &["12 dB/oct", "24 dB/oct", "36 dB/oct", "48 dB/oct"],
            ),
            Self::EqQ => Spec::range("Q", "", 0.1, 40., std::f64::consts::FRAC_1_SQRT_2, 2),
            Self::EqRange => Spec::range("Range", "dB", -18., 18., 0., 1),
            Self::EqThreshold => Spec::range("Threshold", "dB", -72., 0., -24., 1),
            Self::Gain => Spec::range("Gain", "dB", -9., 9., 0., 1),
            Self::Decay => Spec::range("Decay", "s", 0.001, 8., 2.4, 3),
            Self::ConvolutionPreDelay => Spec::range("Pre-delay", "ms", 0., 6000., 0., 1),
            Self::ConvolutionMix => Spec::range("Mix", "%", 0., 100., 38., 0),
            Self::ConvolutionLowCut => Spec::range("Low cut", "Hz", 0., 1200., 0., 0),
            Self::ConvolutionHighCut => Spec::range("High cut", "Hz", 0., 24000., 0., 0),
            Self::ConvolutionGain => Spec::range("Wet gain", "dB", -36., 12., 0., 1),
            Self::ReverbMix => Spec::range("Mix", "%", 0., 100., 38., 0),
            Self::Time
            | Self::TapeDelayTime
            | Self::DiffuseDelayTime
            | Self::RhythmDelayTime
            | Self::LofiDelayTime => Spec::range("Time", "ms", 1., 6000., 324., 0),
            Self::Feedback
            | Self::TapeDelayFeedback
            | Self::DiffuseDelayFeedback
            | Self::RhythmDelayFeedback
            | Self::LofiDelayFeedback => Spec::range("Feedback", "%", 0., 95., 42., 0),
            Self::DelayMix
            | Self::TapeDelayMix
            | Self::DiffuseDelayMix
            | Self::RhythmDelayMix
            | Self::LofiDelayMix => Spec::range("Mix", "%", 0., 100., 100., 0),
            Self::DelayStereo
            | Self::TapeDelayStereo
            | Self::DiffuseDelayStereo
            | Self::RhythmDelayStereo
            | Self::LofiDelayStereo => Spec::discrete("Stereo", crate::DelayStereo::CHOICES),
            Self::DelayRightTime
            | Self::TapeDelayRightTime
            | Self::DiffuseDelayRightTime
            | Self::RhythmDelayRightTime
            | Self::LofiDelayRightTime => Spec::range("Right time", "ms", 1., 6000., 324., 0),
            Self::DelayTransition => Spec {
                default: 0.,
                ..Spec::discrete("Time move", crate::DelayTransition::CHOICES)
            },
            Self::DiffuseDelayTransition
            | Self::RhythmDelayTransition
            | Self::LofiDelayTransition => Spec {
                default: 1.,
                ..Spec::discrete("Time move", crate::DelayTransition::CHOICES)
            },
            Self::TapeDelayTransition => Spec {
                default: 2.,
                ..Spec::discrete("Time move", crate::DelayTransition::CHOICES)
            },
            Self::DelayLowCut
            | Self::TapeDelayLowCut
            | Self::DiffuseDelayLowCut
            | Self::RhythmDelayLowCut
            | Self::LofiDelayLowCut => Spec::range("Low cut", "Hz", 0., 4000., 0., 0),
            Self::DelayHighCut
            | Self::TapeDelayHighCut
            | Self::DiffuseDelayHighCut
            | Self::RhythmDelayHighCut
            | Self::LofiDelayHighCut => Spec::range("High cut", "Hz", 0., 20_000., 0., 0),
            Self::DelayModDepth
            | Self::TapeDelayModDepth
            | Self::DiffuseDelayModDepth
            | Self::RhythmDelayModDepth
            | Self::LofiDelayModDepth => Spec::range("Mod depth", "%", 0., 100., 0., 1),
            Self::DelayModRate
            | Self::TapeDelayModRate
            | Self::DiffuseDelayModRate
            | Self::RhythmDelayModRate
            | Self::LofiDelayModRate => Spec::range("Mod rate", "Hz", 0.1, 128., 0.8, 2),
            Self::TapeDelayDrive => Spec::range("Drive", "dB", 0., 18., 6., 1),
            Self::DiffuseDelayDiffusion => Spec::range("Diffusion", "%", 0., 100., 75., 0),
            Self::RhythmDelayPattern => Spec::discrete("Pattern", crate::delay::RHYTHM_CHOICES),
            Self::LofiDelayWear => Spec::range("Wear", "%", 0., 100., 58., 0),
            Self::FlangerBaseDelay | Self::ThroughZeroFlangerBaseDelay => {
                Spec::range("Base delay", "ms", 0.25, 96., 6., 2)
            }
            Self::FlangerDepth => Spec::range("Sweep depth", "%", 0., 100., 85., 1),
            Self::ThroughZeroFlangerDepth => Spec::range("Sweep depth", "%", 0., 100., 100., 1),
            Self::FlangerRate | Self::ThroughZeroFlangerRate => {
                Spec::range("Rate", "Hz", 0.05, 128., 0.5, 2)
            }
            Self::FlangerStereoPhase => Spec::range("Stereo phase", "°", -180., 180., 45., 0),
            Self::ThroughZeroFlangerStereoPhase => {
                Spec::range("Stereo phase", "°", -180., 180., 0., 0)
            }
            Self::FlangerFeedback | Self::ThroughZeroFlangerFeedback => {
                Spec::range("Feedback", "%", -90., 90., 0., 1)
            }
            Self::FlangerMix | Self::ThroughZeroFlangerMix => {
                Spec::range("Dry/Wet", "%", 0., 100., 50., 1)
            }
            Self::FlangerSweepMode | Self::ThroughZeroFlangerSweepMode => {
                Spec::discrete("Sweep source", &["LFO", "Manual"])
            }
            Self::FlangerPosition | Self::ThroughZeroFlangerPosition => {
                Spec::range("Sweep position", "%", -100., 100., 0., 1)
            }
            Self::PhaserCenter => Spec::range("Center", "Hz", 80., 8000., 750., 0),
            Self::PhaserSpan => Spec::range("Span", "oct", 0., 6., 3., 1),
            Self::PhaserSweep => Spec::discrete("Sweep", &["Auto", "Manual"]),
            Self::PhaserPosition => Spec::range("Position", "%", 0., 100., 50., 0),
            Self::PhaserRate => Spec::range("Rate", "Hz", 0.02, 128., 0.5, 2),
            Self::PhaserStereo => Spec::range("Stereo", "°", -180., 180., 60., 0),
            Self::PhaserStages => Spec::discrete("Stages", &["4", "8", "12"]),
            Self::PhaserFeedback => Spec::range("Feedback", "%", -80., 80., 0., 0),
            Self::PhaserBlend => Spec::range("Blend", "%", 0., 100., 50., 0),
            Self::TremoloRate | Self::AutoPanRate => {
                Spec::range("Rate", "Hz", 1. / 6., 128., 2., 2)
            }
            Self::TremoloDepth | Self::AutoPanDepth => Spec::range("Depth", "%", 0., 100., 65., 0),
            Self::TremoloWaveform | Self::AutoPanWaveform => {
                Spec::discrete("Waveform", &["Sine", "Triangle", "Square", "Saw"])
            }
            Self::TremoloSmoothness | Self::AutoPanSmoothness => {
                Spec::range("Smoothness", "%", 0., 100., 12., 0)
            }
            Self::TremoloPhase | Self::AutoPanPhase => Spec::range("Phase", "°", 0., 360., 0., 0),
            Self::TremoloRestart | Self::AutoPanRestart => {
                Spec::discrete("Restart", &["Transport", "Continuous"])
            }
            Self::AutoFilterResponse => {
                Spec::discrete("Response", &["Low-pass", "High-pass", "Band-pass", "Notch"])
            }
            Self::AutoFilterSlope => Spec::discrete("Slope", &["2 poles", "4 poles"]),
            Self::AutoFilterCutoff => Spec::range("Cutoff", "Hz", 20., 18_000., 1200., 0),
            Self::AutoFilterResonance => Spec::range("Resonance", "%", 0., 100., 0., 0),
            Self::AutoFilterDrive => Spec::range("Drive", "dB", 0., 24., 0., 1),
            Self::AutoFilterBlend => Spec::range("Blend", "%", 0., 100., 100., 0),
            Self::MultibandLowerCrossover => Spec::range("Low crossover", "Hz", 60., 600., 180., 0),
            Self::MultibandUpperCrossover => {
                Spec::range("High crossover", "Hz", 700., 12_000., 2400., 0)
            }
            Self::MultibandLowUpThreshold
            | Self::MultibandMidUpThreshold
            | Self::MultibandHighUpThreshold => {
                Spec::range("Up threshold", "dB", -72., 0., -42., 1)
            }
            Self::MultibandLowUpRatio | Self::MultibandMidUpRatio | Self::MultibandHighUpRatio => {
                Spec::range("Up ratio", ":1", 1., 12., 1., 1)
            }
            Self::MultibandLowDownThreshold
            | Self::MultibandMidDownThreshold
            | Self::MultibandHighDownThreshold => {
                Spec::range("Down threshold", "dB", -72., 0., -18., 1)
            }
            Self::MultibandLowDownRatio
            | Self::MultibandMidDownRatio
            | Self::MultibandHighDownRatio => Spec::range("Down ratio", ":1", 1., 12., 1., 1),
            Self::MultibandLowAttack | Self::MultibandMidAttack | Self::MultibandHighAttack => {
                Spec::range("Attack", "ms", 0.1, 6000., 16., 1)
            }
            Self::MultibandLowRelease | Self::MultibandMidRelease | Self::MultibandHighRelease => {
                Spec::range("Release", "ms", 0.1, 6000., 125., 1)
            }
            Self::MultibandLowGain | Self::MultibandMidGain | Self::MultibandHighGain => {
                Spec::range("Output", "dB", -12., 12., 0., 1)
            }
            Self::MultibandLowBypass | Self::MultibandMidBypass | Self::MultibandHighBypass => {
                Spec::discrete("Bypass", &["Off", "On"])
            }
            Self::PitchSemitones | Self::VocalPitchSemitones => {
                Spec::range("Semitones", "st", -24., 24., 0., 1)
            }
            Self::PitchCents | Self::VocalPitchCents => {
                Spec::range("Cents", "ct", -100., 100., 0., 0)
            }
            Self::PitchWet | Self::VocalPitchWet => Spec::range("Wet", "%", 0., 100., 100., 0),
            Self::VocalPitchFormants => Spec {
                default: 1.,
                ..Spec::discrete("Formants", &["Shift", "Preserve"])
            },
            Self::FollowerSensitivity => Spec::range("Sensitivity", "dB", -24., 36., 0., 1),
            Self::FollowerAttack => Spec::range("Attack", "ms", 0., 6000., 12., 1),
            Self::FollowerRelease => Spec::range("Release", "ms", 0., 6000., 110., 1),
            Self::FollowerPolarity => Spec::discrete("Output range", &["Unipolar", "Bipolar"]),
            Self::ShiftHz => Spec::range("Shift", "Hz", -2000., 2000., 50., 2),
            Self::ShiftFine => Spec::range("Fine", "Hz", -10., 10., 0., 2),
            Self::ShiftStereo => Spec::range("Stereo", "Hz", -100., 100., 0., 2),
            Self::ShiftFeedback => Spec::range("Feedback", "%", 0., 85., 0., 1),
            Self::ShiftMix => Spec::range("Dry/Wet", "%", 0., 100., 100., 0),
            Self::Threshold => Spec::range("Threshold", "dB", -48., 0., -18., 1),
            Self::Ratio => Spec::range("Ratio", ":1", 1., 10., 3., 1),
            Self::GateThreshold | Self::DrumGateThreshold => {
                Spec::range("Threshold", "dB", -80., 0., -36., 1)
            }
            Self::GateHysteresis | Self::DrumGateHysteresis => {
                Spec::range("Hysteresis", "dB", 0., 24., 6., 1)
            }
            Self::GateRange | Self::DrumGateRange => Spec::range("Range", "dB", -90., 0., -48., 1),
            Self::GateAttack | Self::DrumGateAttack => {
                Spec::range("Attack", "ms", 0., 6000., 15., 2)
            }
            Self::GateHold | Self::DrumGateHold => Spec::range("Hold", "ms", 0., 6000., 30., 1),
            Self::GateRelease | Self::DrumGateRelease => {
                Spec::range("Release", "ms", 0., 6000., 80., 1)
            }
            Self::GateHighPass | Self::DrumGateHighPass => {
                Spec::range("Detector HP", "Hz", 0., 4000., 0., 0)
            }
            Self::GateLowPass | Self::DrumGateLowPass => {
                Spec::range("Detector LP", "Hz", 0., 20000., 0., 0)
            }
            Self::CompressorAttack => Spec::range("Attack", "ms", 0.05, 6000., 2., 2),
            Self::CompressorRelease => Spec::range("Release", "ms", 1., 6000., 80., 1),
            Self::CompressorKnee => Spec::range("Knee", "dB", 0., 24., 0., 1),
            Self::CompressorResponse => {
                Spec::discrete("Response", &["Peak", "RMS", "Level", "Bus", "Progressive"])
            }
            Self::CompressorMakeup => Spec::range("Makeup", "dB", -12., 24., 0., 1),
            Self::CompressorMix => Spec::range("Mix", "%", 0., 100., 100., 0),
            Self::SidechainHighPass => Spec::range("Detector HP", "Hz", 0., 2000., 0., 0),
            Self::CompressorLookahead => {
                Spec::discrete("Lookahead", &["Off", "1 ms", "3 ms", "10 ms"])
            }
            Self::Drive => Spec::range("Drive", "dB", 0., 24., 6., 1),
            Self::SaturatorMix => Spec::range("Mix", "%", 0., 100., 67., 0),
            Self::SaturatorCurve => {
                Spec::discrete("Curve", &["Tanh", "Soft", "Hard", "Tube", "Tape", "Fold"])
            }
            Self::SaturatorOutput => Spec::range("Output", "dB", -36., 12., 0., 1),
            Self::SaturatorBass => Spec::range("Bass", "dB", -9., 9., 0., 1),
            Self::SaturatorTreble => Spec::range("Treble", "dB", -9., 9., 0., 1),
            Self::SaturatorBand => Spec::discrete("Band", &["Full", "Low", "High", "Split"]),
            Self::SaturatorCrossover => Spec::range("Crossover", "Hz", 60., 4000., 300., 0),
            Self::SaturatorLowDrive => Spec::range("Low drive", "dB", -24., 24., 0., 1),
            Self::SaturatorQuality => Spec::discrete("Quality", &["Direct", "AA"]),
            Self::CrusherDepth => Spec {
                default: 8.,
                ..Spec::discrete(
                    "Bit depth",
                    &[
                        "Off", "1 bit", "2 bits", "3 bits", "4 bits", "5 bits", "6 bits", "7 bits",
                        "8 bits", "9 bits", "10 bits", "11 bits", "12 bits", "13 bits", "14 bits",
                        "15 bits", "16 bits", "17 bits", "18 bits", "19 bits", "20 bits",
                        "21 bits", "22 bits", "23 bits", "24 bits",
                    ],
                )
            },
            Self::CrusherMix => Spec::range("Mix", "%", 0., 100., 100., 0),
            Self::CrusherHold => Spec::discrete("Hold", &["Off", "On"]),
            Self::CrusherRate => Spec::range("Hold rate", "Hz", 0.1, 384_000., 8_000., 3),
            Self::CrusherPreFilter => Spec::range("Pre filter", "Hz", 0., 24_000., 0., 0),
            Self::CrusherPostFilter => Spec::range("Post filter", "Hz", 0., 24_000., 0., 0),
            Self::CrusherDrive => Spec::range("Drive", "dB", 0., 24., 0., 1),
            Self::CrusherTrim => Spec::range("Trim", "dB", -24., 12., 0., 1),
            Self::CrusherJitter => Spec::range("Jitter", "%", 0., 25., 0., 1),
            Self::GuitarAmpMode => Spec::discrete("Mode", &["Clean", "Edge of breakup", "Driven"]),
            Self::GuitarAmpDrive => Spec::range("Drive", "dB", -12., 18., 0., 1),
            Self::GuitarAmpTrim | Self::GuitarCabinetTrim => {
                Spec::range("Trim", "dB", -18., 12., 0., 1)
            }
            Self::GuitarCabinetVoicing => Spec::discrete("Voicing", &["Open back", "Closed back"]),
            Self::UtilityInvertLeft => Spec::discrete("Invert left", &["Off", "On"]),
            Self::UtilityInvertRight => Spec::discrete("Invert right", &["Off", "On"]),
            Self::UtilityChannel => Spec::discrete("Channel", &["Stereo", "Left", "Right", "Swap"]),
            Self::UtilityMode => Spec::discrete("Image mode", &["Width", "Mid/Side"]),
            Self::UtilityWidth => Spec::range("Width", "%", 0., 400., 100., 0),
            Self::UtilityMidSide => Spec::range("Mid/Side", "%", -100., 100., 0., 0),
            Self::UtilityMono => Spec::discrete("Mono", &["Off", "On"]),
            Self::UtilityBassMono => Spec::discrete("Bass Mono", &["Off", "On"]),
            Self::UtilityCrossover => Spec::range("Crossover", "Hz", 50., 500., 120., 0),
            Self::UtilityDc => Spec::discrete("DC filter", &["Off", "On"]),
            Self::UtilityGain => Spec::range("Gain", "dB", -100., 35., 0., 1),
            Self::UtilityBalance => Spec::range("Balance", "", -100., 100., 0., 0),
            Self::UtilityMute => Spec::discrete("Mute", &["Off", "On"]),
            #[cfg(feature = "registry-fixtures")]
            Self::JetDepth | Self::HollowDepth => Spec::range("Depth", "%", 0., 100., 50., 0),
            Self::RoomDecay => Spec::range("Decay", "s", 0.001, 12., 0.55, 3),
            Self::HallDecay => Spec::range("Decay", "s", 0.001, 12., 2.8, 3),
            Self::PlateDecay => Spec::range("Decay", "s", 0.001, 12., 1.75, 3),
            Self::ModulatedDecay => Spec::range("Decay", "s", 0.001, 12., 5.4, 3),
            Self::RoomMix => Spec::range("Mix", "%", 0., 100., 24., 0),
            Self::HallMix => Spec::range("Mix", "%", 0., 100., 29., 0),
            Self::PlateMix => Spec::range("Mix", "%", 0., 100., 25., 0),
            Self::ModulatedMix => Spec::range("Mix", "%", 0., 100., 33., 0),
            Self::RoomPreDelay => Spec::range("Pre-delay", "ms", 0., 6000., 0., 1),
            Self::HallPreDelay => Spec::range("Pre-delay", "ms", 0., 6000., 11., 1),
            Self::PlatePreDelay => Spec::range("Pre-delay", "ms", 0., 6000., 16., 1),
            Self::ModulatedPreDelay => Spec::range("Pre-delay", "ms", 0., 6000., 29., 1),
            Self::RoomSize => Spec::range("Size", "%", 50., 180., 85., 0),
            Self::HallSize => Spec::range("Size", "%", 50., 180., 115., 0),
            Self::PlateSize => Spec::range("Size", "%", 50., 180., 92., 0),
            Self::ModulatedSize => Spec::range("Size", "%", 50., 180., 125., 0),
            Self::RoomReflections => Spec::range("Reflections", "%", 0., 100., 72., 0),
            Self::HallReflections => Spec::range("Reflections", "%", 0., 100., 27., 0),
            Self::PlateReflections => Spec::range("Reflections", "%", 0., 100., 7., 0),
            Self::ModulatedReflections => Spec::range("Reflections", "%", 0., 100., 13., 0),
            Self::RoomDiffusion => Spec::range("Diffusion", "%", 0., 100., 42., 0),
            Self::HallDiffusion => Spec::range("Diffusion", "%", 0., 100., 72., 0),
            Self::PlateDiffusion => Spec::range("Diffusion", "%", 0., 100., 88., 0),
            Self::ModulatedDiffusion => Spec::range("Diffusion", "%", 0., 100., 83., 0),
            Self::RoomLowDecay => Spec::range("Low decay", "%", 25., 150., 100., 0),
            Self::HallLowDecay => Spec::range("Low decay", "%", 25., 150., 120., 0),
            Self::PlateLowDecay => Spec::range("Low decay", "%", 25., 150., 80., 0),
            Self::ModulatedLowDecay => Spec::range("Low decay", "%", 25., 150., 110., 0),
            Self::RoomHighDecay => Spec::range("High decay", "%", 10., 100., 54., 0),
            Self::HallHighDecay => Spec::range("High decay", "%", 10., 100., 60., 0),
            Self::PlateHighDecay => Spec::range("High decay", "%", 10., 100., 82., 0),
            Self::ModulatedHighDecay => Spec::range("High decay", "%", 10., 100., 57., 0),
            Self::RoomModulation => Spec::range("Modulation", "%", 0., 100., 8., 0),
            Self::HallModulation => Spec::range("Modulation", "%", 0., 100., 9., 0),
            Self::PlateModulation => Spec::range("Modulation", "%", 0., 100., 12., 0),
            Self::ModulatedModulation => Spec::range("Modulation", "%", 0., 100., 62., 0),
            Self::RoomModRate => Spec::range("Mod rate", "Hz", 0.1, 128., 0.57, 2),
            Self::HallModRate => Spec::range("Mod rate", "Hz", 0.1, 128., 0.38, 2),
            Self::PlateModRate => Spec::range("Mod rate", "Hz", 0.1, 128., 0.74, 2),
            Self::ModulatedModRate => Spec::range("Mod rate", "Hz", 0.1, 128., 0.31, 2),
            Self::RoomWidth => Spec::range("Width", "%", 0., 150., 78., 0),
            Self::HallWidth => Spec::range("Width", "%", 0., 150., 100., 0),
            Self::PlateWidth => Spec::range("Width", "%", 0., 150., 105., 0),
            Self::ModulatedWidth => Spec::range("Width", "%", 0., 150., 130., 0),
            Self::ClassicChorusRate | Self::EnsembleChorusRate => {
                Spec::range("Rate", "Hz", 0.1, 128., 0.5, 2)
            }
            Self::ClassicChorusDepth | Self::EnsembleChorusDepth => {
                Spec::range("Depth", "%", 0., 100., 65., 0)
            }
            Self::ClassicChorusWidth => Spec::range("Width", "%", 0., 150., 75., 0),
            Self::EnsembleChorusWidth => Spec::range("Width", "%", 0., 150., 135., 0),
            Self::ClassicChorusMix | Self::EnsembleChorusMix => {
                Spec::range("Mix", "%", 0., 100., 35., 0)
            }
            Self::ClassicChorusLowCut | Self::EnsembleChorusLowCut => {
                Spec::range("Low cut", "Hz", 0., 1000., 110., 0)
            }
            Self::Effect => Spec::discrete("Effect", &crate::Effect::CHOICES),
            Self::Limiter => Spec::discrete("Limiter", &["Off", "On", "Bypass"]),
            Self::LimiterDrive => Spec::range("Drive", "dB", 0., 24., 0., 1),
            Self::LimiterCeiling => Spec::range("Ceiling", "dBTP", -12., 0., -1., 1),
            Self::LimiterRelease => Spec::range("Release", "ms", 5., 6000., 125., 0),
            Self::Vst3Normalized => Spec::range("VST3 parameter", "", 0., 1., 0., 3),
        }
    }

    pub const fn stepped(self) -> bool {
        !self.spec().choices.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    Node(Id, Param),
    Connection(Id, Param),
    /// The node owns the band. Its position and frequency are never part of the key.
    Band(Id, Id, Param),
    Layer(Id, Id, Param),
    /// A native parameter ID is scoped to the node that owns the VST3 instance.
    Vst3(Id, u32),
}

impl Target {
    pub fn owner(self) -> Id {
        match self {
            Self::Node(id, _)
            | Self::Connection(id, _)
            | Self::Band(id, _, _)
            | Self::Layer(id, _, _)
            | Self::Vst3(id, _) => id,
        }
    }

    pub fn param(self) -> Param {
        match self {
            Self::Node(_, key)
            | Self::Connection(_, key)
            | Self::Band(_, _, key)
            | Self::Layer(_, _, key) => key,
            Self::Vst3(..) => Param::Vst3Normalized,
        }
    }
}

/// Portable metadata for a parameter that the project has seen. Retain the
/// last binding when the installation or its parameter is unavailable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VstParameter {
    pub name: String,
    pub units: String,
    /// Number of intervals between the inclusive normalized endpoints.
    pub steps: u32,
    pub automatable: bool,
    #[serde(default)]
    pub default: f64,
    pub value: f64,
}

impl VstParameter {
    pub fn snap(value: f64, steps: u32) -> f64 {
        if steps == 0 {
            value
        } else {
            let steps = f64::from(steps);
            (value * steps).round() / steps
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: Id,
    pub time: Time,
    pub value: f64,
    /// Shape of the segment from this point to the next. Zero means linear.
    #[serde(default, skip_serializing_if = "is_linear")]
    pub bend: f64,
    /// Original rounding anchors for the untouched part of a clipped ramp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Box<SegmentSource>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SegmentSource {
    pub start: Time,
    pub end: Time,
    pub from: f64,
    pub to: f64,
    pub bend: f64,
}

impl SegmentSource {
    // Restrict the original rational curve to a subinterval and normalize it.
    pub(crate) fn shape(&self, start: Time, end: Time) -> f64 {
        let a = Point::fraction(self.start, self.end, start);
        let b = Point::fraction(self.start, self.end, end);
        (self.bend * (b - a) / (1. + 0.8 * self.bend * (a + b - 1.))).clamp(-1., 1.)
    }

    pub(crate) fn matches(&self, a: &Point, b: &Point) -> bool {
        let value = |p: &Point| {
            Point::interpolate(
                self.from,
                self.to,
                self.bend,
                Point::fraction(self.start, self.end, p.time),
            )
        };
        let near = |x: f64, y: f64| (x - y).abs() <= 1e-10 * (1. + x.abs().max(y.abs()));
        self.start <= a.time
            && a.time < b.time
            && b.time <= self.end
            && near(value(a), a.value)
            && near(value(b), b.value)
            && near(self.shape(a.time, b.time), a.bend)
    }
}

fn is_linear(bend: &f64) -> bool {
    *bend == 0.
}

impl Point {
    /// A bounded rational easing in parameter units. Both extremes retain
    /// finite slope and have a midpoint at 10% or 90% of the transition.
    pub fn interpolate(a: f64, b: f64, bend: f64, fraction: f64) -> f64 {
        let u = fraction.clamp(0., 1.);
        let t = if bend == 0. {
            u
        } else {
            let k = 0.8 * bend;
            u * (1. + k) / (1. + k * (2. * u - 1.))
        };
        a + (b - a) * t
    }

    pub(crate) fn fraction(start: Time, end: Time, time: Time) -> f64 {
        // Subtract before converting to avoid losing tiny intervals late in a song.
        let delta = |t: Time| {
            let n = t.num() as i128 * start.den() as i128 - start.num() as i128 * t.den() as i128;
            n as f64 / t.den() as f64
        };
        (delta(time) / delta(end)).clamp(0., 1.)
    }

    pub fn new(time: Time, value: f64) -> Self {
        Self {
            id: Id::new(),
            time,
            value,
            bend: 0.,
            source: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub id: Id,
    pub target: Target,
    pub base: f64,
    pub points: Vec<Point>,
    pub visible: bool,
    /// None means active automation. A manual override never alters the base or the points.
    pub override_value: Option<f64>,
    /// Base and points are whole-note fractions in Sync, physical values otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synced: bool,
    /// Switching the linked control's mode affects only its manual override.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub override_synced: bool,
    /// The step count at authoring time. An updated plug-in cannot reshape
    /// existing points or change which parameter they address.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub vst_steps: u32,
}

fn is_zero(steps: &u32) -> bool {
    *steps == 0
}

impl Curve {
    pub fn new(target: Target, base: f64) -> Self {
        Self {
            id: Id::new(),
            target,
            base,
            points: vec![Point::new(Time::ZERO, base)],
            visible: true,
            override_value: None,
            synced: false,
            override_synced: false,
            vst_steps: 0,
        }
    }

    pub(crate) fn discard_changed_sources(&mut self) {
        for i in 0..self.points.len() {
            let p = &self.points[i];
            if let Some(source) = &p.source
                && self
                    .points
                    .get(i + 1)
                    .is_none_or(|end| !source.matches(p, end))
            {
                self.points[i].source = None;
            }
        }
    }

    pub fn stepped(&self) -> bool {
        self.synced || self.target.param().stepped() || self.vst_steps > 0
    }

    /// Evaluate in the active control's native units. Project::value resolves physical units.
    pub fn value(&self, time: Time) -> f64 {
        self.override_value
            .unwrap_or_else(|| self.automated_value(time))
    }

    pub fn automated_value(&self, time: Time) -> f64 {
        let next = self.points.partition_point(|p| p.time <= time);
        match self.points.split_at(next) {
            ([], []) => self.base,
            ([], [first, ..]) => first.value,
            ([.., last], []) => last.value,
            ([.., a], [b, ..]) => {
                if self.stepped() {
                    return a.value;
                }
                Point::interpolate(
                    a.value,
                    b.value,
                    a.bend,
                    Point::fraction(a.time, b.time, time),
                )
            }
        }
    }
}
