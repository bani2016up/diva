//! Shared delay control roles. Each effect retains independent saved settings.
use crate::{Effect, Param};

#[derive(Clone, Copy)]
pub struct DelayParameters {
    pub time: Param,
    pub feedback: Param,
    pub mix: Param,
    pub stereo: Param,
    pub right_time: Param,
    pub transition: Param,
    pub low_cut: Param,
    pub high_cut: Param,
    pub mod_depth: Param,
    pub mod_rate: Param,
    pub character: Option<Param>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum DelayStereo {
    Linked,
    Dual,
    PingPong,
}

impl DelayStereo {
    pub(crate) const CHOICES: &[&str] = &["Linked", "Dual", "Ping-Pong"];

    pub fn from_value(value: f64) -> Self {
        match value {
            1. => Self::Dual,
            2. => Self::PingPong,
            _ => Self::Linked,
        }
    }
}

#[derive(Clone, Copy)]
pub enum DelayTransition {
    Jump,
    Fade,
    Repitch,
}

impl DelayTransition {
    pub(crate) const CHOICES: &[&str] = &["Jump", "Fade", "Repitch"];

    pub fn from_value(value: f64) -> Self {
        match value {
            1. => Self::Fade,
            2. => Self::Repitch,
            _ => Self::Jump,
        }
    }
}

pub(crate) const RHYTHM_CHOICES: &[&str] = &["Even", "Skip", "Swing"];

/// Relative time and gain of each tap in one cycle. The final tap
/// closes the cycle and supplies the feedback.
pub fn delay_pattern(value: f64) -> &'static [(f64, f32)] {
    match value {
        1. => &[(0.375, 0.28), (0.875, 0.22), (1., 0.5)],
        2. => &[(1. / 3., 0.27), (0.5, 0.17), (5. / 6., 0.12), (1., 0.44)],
        _ => &[(0.25, 0.25), (0.5, 0.21), (0.75, 0.16), (1., 0.38)],
    }
}

pub(crate) const DELAY: &[Param] = &[
    Param::Time,
    Param::Feedback,
    Param::DelayMix,
    Param::DelayStereo,
    Param::DelayRightTime,
    Param::DelayTransition,
    Param::DelayLowCut,
    Param::DelayHighCut,
    Param::DelayModDepth,
    Param::DelayModRate,
];
pub(crate) const TAPE_DELAY: &[Param] = &[
    Param::TapeDelayTime,
    Param::TapeDelayFeedback,
    Param::TapeDelayMix,
    Param::TapeDelayStereo,
    Param::TapeDelayRightTime,
    Param::TapeDelayTransition,
    Param::TapeDelayLowCut,
    Param::TapeDelayHighCut,
    Param::TapeDelayModDepth,
    Param::TapeDelayModRate,
    Param::TapeDelayDrive,
];
pub(crate) const DIFFUSE_DELAY: &[Param] = &[
    Param::DiffuseDelayTime,
    Param::DiffuseDelayFeedback,
    Param::DiffuseDelayMix,
    Param::DiffuseDelayStereo,
    Param::DiffuseDelayRightTime,
    Param::DiffuseDelayTransition,
    Param::DiffuseDelayLowCut,
    Param::DiffuseDelayHighCut,
    Param::DiffuseDelayModDepth,
    Param::DiffuseDelayModRate,
    Param::DiffuseDelayDiffusion,
];
pub(crate) const RHYTHM_DELAY: &[Param] = &[
    Param::RhythmDelayTime,
    Param::RhythmDelayFeedback,
    Param::RhythmDelayMix,
    Param::RhythmDelayStereo,
    Param::RhythmDelayRightTime,
    Param::RhythmDelayTransition,
    Param::RhythmDelayLowCut,
    Param::RhythmDelayHighCut,
    Param::RhythmDelayModDepth,
    Param::RhythmDelayModRate,
    Param::RhythmDelayPattern,
];
pub(crate) const LOFI_DELAY: &[Param] = &[
    Param::LofiDelayTime,
    Param::LofiDelayFeedback,
    Param::LofiDelayMix,
    Param::LofiDelayStereo,
    Param::LofiDelayRightTime,
    Param::LofiDelayTransition,
    Param::LofiDelayLowCut,
    Param::LofiDelayHighCut,
    Param::LofiDelayModDepth,
    Param::LofiDelayModRate,
    Param::LofiDelayWear,
];

impl Effect {
    pub const fn delay_parameters(self) -> Option<DelayParameters> {
        match self {
            Self::Delay
            | Self::TapeDelay
            | Self::DiffuseDelay
            | Self::RhythmDelay
            | Self::LofiDelay => {}
            _ => return None,
        }
        let params = self.params();
        Some(DelayParameters {
            time: params[0],
            feedback: params[1],
            mix: params[2],
            stereo: params[3],
            right_time: params[4],
            transition: params[5],
            low_cut: params[6],
            high_cut: params[7],
            mod_depth: params[8],
            mod_rate: params[9],
            character: if params.len() > 10 {
                Some(params[10])
            } else {
                None
            },
        })
    }
}

impl Param {
    /// Time reads use the transport clock's exact rounding at half frames.
    pub const fn is_delay_time(self) -> bool {
        matches!(
            self,
            Self::Time
                | Self::DelayRightTime
                | Self::TapeDelayTime
                | Self::TapeDelayRightTime
                | Self::DiffuseDelayTime
                | Self::DiffuseDelayRightTime
                | Self::RhythmDelayTime
                | Self::RhythmDelayRightTime
                | Self::LofiDelayTime
                | Self::LofiDelayRightTime
        )
    }

    pub(crate) const fn is_delay_mod_rate(self) -> bool {
        matches!(
            self,
            Self::DelayModRate
                | Self::TapeDelayModRate
                | Self::DiffuseDelayModRate
                | Self::RhythmDelayModRate
                | Self::LofiDelayModRate
        )
    }

    pub const fn is_delay_cut(self) -> bool {
        matches!(
            self,
            Self::DelayLowCut
                | Self::DelayHighCut
                | Self::TapeDelayLowCut
                | Self::TapeDelayHighCut
                | Self::DiffuseDelayLowCut
                | Self::DiffuseDelayHighCut
                | Self::RhythmDelayLowCut
                | Self::RhythmDelayHighCut
                | Self::LofiDelayLowCut
                | Self::LofiDelayHighCut
        )
    }
}
