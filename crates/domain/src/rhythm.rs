use crate::{Effect, Param};

/// The processors expose the same roles with separate saved targets.
#[derive(Clone, Copy)]
pub struct RhythmParameters {
    pub rate: Param,
    pub depth: Param,
    pub waveform: Param,
    pub smoothness: Param,
    pub phase: Param,
    pub restart: Param,
}

impl RhythmParameters {
    pub const fn all(self) -> [Param; 6] {
        [
            self.rate,
            self.depth,
            self.waveform,
            self.smoothness,
            self.phase,
            self.restart,
        ]
    }
}

const TREMOLO_KEYS: RhythmParameters = RhythmParameters {
    rate: Param::TremoloRate,
    depth: Param::TremoloDepth,
    waveform: Param::TremoloWaveform,
    smoothness: Param::TremoloSmoothness,
    phase: Param::TremoloPhase,
    restart: Param::TremoloRestart,
};

const AUTO_PAN_KEYS: RhythmParameters = RhythmParameters {
    rate: Param::AutoPanRate,
    depth: Param::AutoPanDepth,
    waveform: Param::AutoPanWaveform,
    smoothness: Param::AutoPanSmoothness,
    phase: Param::AutoPanPhase,
    restart: Param::AutoPanRestart,
};

pub(crate) const TREMOLO: &[Param] = &TREMOLO_KEYS.all();
pub(crate) const AUTO_PAN: &[Param] = &AUTO_PAN_KEYS.all();

impl Effect {
    pub const fn rhythm_parameters(self) -> Option<RhythmParameters> {
        match self {
            Self::Tremolo => Some(TREMOLO_KEYS),
            Self::AutoPan => Some(AUTO_PAN_KEYS),
            _ => None,
        }
    }

    pub const fn rhythm_partner(self) -> Option<Self> {
        match self {
            Self::Tremolo => Some(Self::AutoPan),
            Self::AutoPan => Some(Self::Tremolo),
            _ => None,
        }
    }
}
