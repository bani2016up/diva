use crate::{Division, Node, NodeKind, Param};
use serde::{Deserialize, Serialize};

/// Stable project and Library identities for Diva's built-in synthesizer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SynthPreset {
    CircuitBass,
    PulseLead,
    DriftPad,
}

impl SynthPreset {
    pub const ALL: [Self; 3] = [Self::CircuitBass, Self::PulseLead, Self::DriftPad];
    pub const TIMBRE: [Param; 2] = [Param::SynthCutoff, Param::SynthMotion];

    pub const fn id(self) -> &'static str {
        match self {
            Self::CircuitBass => "circuit-bass",
            Self::PulseLead => "pulse-lead",
            Self::DriftPad => "drift-pad",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::CircuitBass => "Circuit Bass",
            Self::PulseLead => "Pulse Lead",
            Self::DriftPad => "Drift Pad",
        }
    }

    pub const fn control_default(self, param: Param) -> Option<f64> {
        let values = match self {
            Self::CircuitBass => [11., 155., 51., 22.],
            Self::PulseLead => [23., 205., 63., 52.],
            Self::DriftPad => [430., 770., 52., 55.],
        };
        match param {
            Param::Attack => Some(values[0]),
            Param::Release => Some(values[1]),
            Param::SynthCutoff => Some(values[2]),
            Param::SynthMotion => Some(values[3]),
            _ => None,
        }
    }

    pub fn default_division(self, param: Param) -> Option<Division> {
        let [attack, release] = match self {
            Self::CircuitBass => [[1, 128], [1, 12]],
            Self::PulseLead => [[1, 96], [3, 32]],
            Self::DriftPad => [[3, 16], [3, 8]],
        };
        match param {
            Param::Attack => Some(Division::try_from(attack).expect("known division")),
            Param::Release => Some(Division::try_from(release).expect("known division")),
            _ => None,
        }
    }

    pub(crate) fn controls(self) -> impl Iterator<Item = (Param, f64)> {
        [Param::Attack, Param::Release]
            .into_iter()
            .chain(Self::TIMBRE)
            .map(move |param| (param, self.control_default(param).expect("preset control")))
    }
}

impl Node {
    pub fn synth(preset: SynthPreset, name: impl Into<String>, x: f64, y: f64) -> Self {
        let mut node = Self::new(NodeKind::Instrument, name, x, y);
        node.synth = Some(preset);
        for (param, value) in preset.controls() {
            node.controls.insert(param, value);
            if let Some(division) = preset.default_division(param) {
                node.sync.insert(param, division);
            }
        }
        node
    }
}
