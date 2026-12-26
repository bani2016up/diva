//! Fixed band roles are stable automation and monitoring identities.
use crate::{Id, Param};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MultibandBand {
    Low,
    Mid,
    High,
}

#[derive(Clone, Copy)]
pub struct MultibandParameters {
    pub up_threshold: Param,
    pub up_ratio: Param,
    pub down_threshold: Param,
    pub down_ratio: Param,
    pub attack: Param,
    pub release: Param,
    pub gain: Param,
    pub bypass: Param,
}

impl MultibandBand {
    pub const ALL: [Self; 3] = [Self::Low, Self::Mid, Self::High];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Mid => "Mid",
            Self::High => "High",
        }
    }

    /// The listen target names a fixed role on this effect. No project band is created.
    pub const fn listen_id(self) -> Id {
        Id::fixed(self as u128 + 1)
    }

    pub const fn parameters(self) -> MultibandParameters {
        match self {
            Self::Low => MultibandParameters {
                up_threshold: Param::MultibandLowUpThreshold,
                up_ratio: Param::MultibandLowUpRatio,
                down_threshold: Param::MultibandLowDownThreshold,
                down_ratio: Param::MultibandLowDownRatio,
                attack: Param::MultibandLowAttack,
                release: Param::MultibandLowRelease,
                gain: Param::MultibandLowGain,
                bypass: Param::MultibandLowBypass,
            },
            Self::Mid => MultibandParameters {
                up_threshold: Param::MultibandMidUpThreshold,
                up_ratio: Param::MultibandMidUpRatio,
                down_threshold: Param::MultibandMidDownThreshold,
                down_ratio: Param::MultibandMidDownRatio,
                attack: Param::MultibandMidAttack,
                release: Param::MultibandMidRelease,
                gain: Param::MultibandMidGain,
                bypass: Param::MultibandMidBypass,
            },
            Self::High => MultibandParameters {
                up_threshold: Param::MultibandHighUpThreshold,
                up_ratio: Param::MultibandHighUpRatio,
                down_threshold: Param::MultibandHighDownThreshold,
                down_ratio: Param::MultibandHighDownRatio,
                attack: Param::MultibandHighAttack,
                release: Param::MultibandHighRelease,
                gain: Param::MultibandHighGain,
                bypass: Param::MultibandHighBypass,
            },
        }
    }
}

pub(crate) const MULTIBAND: &[Param] = &[
    Param::MultibandLowerCrossover,
    Param::MultibandUpperCrossover,
    Param::MultibandLowUpThreshold,
    Param::MultibandLowUpRatio,
    Param::MultibandLowDownThreshold,
    Param::MultibandLowDownRatio,
    Param::MultibandLowAttack,
    Param::MultibandLowRelease,
    Param::MultibandLowGain,
    Param::MultibandLowBypass,
    Param::MultibandMidUpThreshold,
    Param::MultibandMidUpRatio,
    Param::MultibandMidDownThreshold,
    Param::MultibandMidDownRatio,
    Param::MultibandMidAttack,
    Param::MultibandMidRelease,
    Param::MultibandMidGain,
    Param::MultibandMidBypass,
    Param::MultibandHighUpThreshold,
    Param::MultibandHighUpRatio,
    Param::MultibandHighDownThreshold,
    Param::MultibandHighDownRatio,
    Param::MultibandHighAttack,
    Param::MultibandHighRelease,
    Param::MultibandHighGain,
    Param::MultibandHighBypass,
];

impl Param {
    pub fn multiband_band(self) -> Option<MultibandBand> {
        MultibandBand::ALL.into_iter().find(|band| {
            let p = band.parameters();
            [
                p.up_threshold,
                p.up_ratio,
                p.down_threshold,
                p.down_ratio,
                p.attack,
                p.release,
                p.gain,
                p.bypass,
            ]
            .contains(&self)
        })
    }

    pub const fn is_multiband_crossover(self) -> bool {
        matches!(
            self,
            Self::MultibandLowerCrossover | Self::MultibandUpperCrossover
        )
    }

    pub const fn is_multiband_output(self) -> bool {
        matches!(
            self,
            Self::MultibandLowGain | Self::MultibandMidGain | Self::MultibandHighGain
        )
    }
}
