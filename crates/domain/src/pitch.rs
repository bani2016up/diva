use crate::{Effect, Param};

pub(crate) const PITCH_SHIFTER: &[Param] =
    &[Param::PitchSemitones, Param::PitchCents, Param::PitchWet];
pub(crate) const VOCAL_PITCH_SHIFTER: &[Param] = &[
    Param::VocalPitchSemitones,
    Param::VocalPitchCents,
    Param::VocalPitchWet,
    Param::VocalPitchFormants,
];

#[derive(Clone, Copy)]
pub struct PitchParameters {
    pub semitones: Param,
    pub cents: Param,
    pub wet: Param,
    pub formants: Option<Param>,
}

impl Effect {
    pub const fn pitch_parameters(self) -> Option<PitchParameters> {
        match self {
            Self::PitchShifter => Some(PitchParameters {
                semitones: Param::PitchSemitones,
                cents: Param::PitchCents,
                wet: Param::PitchWet,
                formants: None,
            }),
            Self::VocalPitchShifter => Some(PitchParameters {
                semitones: Param::VocalPitchSemitones,
                cents: Param::VocalPitchCents,
                wet: Param::VocalPitchWet,
                formants: Some(Param::VocalPitchFormants),
            }),
            _ => None,
        }
    }
}
