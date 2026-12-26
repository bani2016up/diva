//! Shared Chorus parameter roles and voice geometry for the renderer and editor.
use crate::{Effect, Param};
use std::f64::consts::TAU;

#[derive(Clone, Copy)]
pub struct ChorusVoice {
    pub delay_ms: f64,
    pub phase_cycles: f64,
}

#[derive(Clone, Copy)]
pub struct ChorusParameters {
    pub rate: Param,
    pub depth: Param,
    pub width: Param,
    pub mix: Param,
    pub low_cut: Param,
    pub voices: &'static [ChorusVoice],
    pub max_excursion_ms: f64,
}

impl ChorusParameters {
    /// A fast fixed-rate sweep is capped at 2.4% of one sample per sample.
    pub fn excursion_ms(self, rate_hz: f64, depth_percent: f64) -> f64 {
        let requested = self.max_excursion_ms * depth_percent / 100.;
        requested.min(24. / (TAU * rate_hz))
    }
}

const CLASSIC: &[ChorusVoice] = &[
    ChorusVoice {
        delay_ms: 12.,
        phase_cycles: 0.,
    },
    ChorusVoice {
        delay_ms: 14.,
        phase_cycles: 0.5,
    },
];
const ENSEMBLE: &[ChorusVoice] = &[
    ChorusVoice {
        delay_ms: 16.,
        phase_cycles: 0.,
    },
    ChorusVoice {
        delay_ms: 23.,
        phase_cycles: 1. / 3.,
    },
    ChorusVoice {
        delay_ms: 30.,
        phase_cycles: 2. / 3.,
    },
];

impl Effect {
    pub const fn chorus_parameters(self) -> Option<ChorusParameters> {
        let (voices, max_excursion_ms) = match self {
            Self::ChorusClassic => (CLASSIC, 4.),
            Self::ChorusEnsemble => (ENSEMBLE, 5.),
            _ => return None,
        };
        let &[rate, depth, width, mix, low_cut] = self.params() else {
            unreachable!();
        };
        Some(ChorusParameters {
            rate,
            depth,
            width,
            mix,
            low_cut,
            voices,
            max_excursion_ms,
        })
    }
}
