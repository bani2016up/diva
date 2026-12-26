//! Waveform choices shared by the LFO processor and its preview.
use crate::ModulationRange;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum LfoShape {
    #[default]
    Sine,
    Triangle,
    RisingSaw,
    FallingSaw,
    Square,
}

impl LfoShape {
    pub const ALL: [Self; 5] = [
        Self::Sine,
        Self::Triangle,
        Self::RisingSaw,
        Self::FallingSaw,
        Self::Square,
    ];
    pub const CHOICES: [&str; 5] = ["Sine", "Triangle", "Rising saw", "Falling saw", "Square"];

    pub fn from_control(value: f64) -> Self {
        Self::ALL[value as usize]
    }

    /// The phase is measured in cycles, with zero at the start of the waveform.
    pub fn sample(self, phase: f64, range: ModulationRange) -> f64 {
        let phase = phase.rem_euclid(1.);
        let bipolar = match self {
            Self::Sine => (std::f64::consts::TAU * phase).sin(),
            Self::Triangle => 1. - 4. * (phase - 0.5).abs(),
            Self::RisingSaw => 2. * phase - 1.,
            Self::FallingSaw => 1. - 2. * phase,
            Self::Square => {
                if phase < 0.5 {
                    1.
                } else {
                    -1.
                }
            }
        };
        match range {
            ModulationRange::Unipolar => (bipolar + 1.) * 0.5,
            ModulationRange::Bipolar => bipolar,
        }
    }
}

impl ModulationRange {
    pub fn lfo_polarity(value: f64) -> Self {
        if value == 0. {
            Self::Bipolar
        } else {
            Self::Unipolar
        }
    }
}
