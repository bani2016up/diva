//! EQ shape indices and parameter keys are part of saved song-time automation.
use crate::{Controls, Id, Param};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EqShape {
    HighShelf,
    Bell,
    LowShelf,
    LowCut,
    HighCut,
    Notch,
}

impl EqShape {
    pub const ALL: [Self; 6] = [
        Self::HighShelf,
        Self::Bell,
        Self::LowShelf,
        Self::LowCut,
        Self::HighCut,
        Self::Notch,
    ];
    pub const NAMES: [&'static str; 6] = [
        "High shelf",
        "Bell",
        "Low shelf",
        "Low cut",
        "High cut",
        "Notch",
    ];

    pub fn from_value(value: f64) -> Option<Self> {
        Param::EqShape
            .spec()
            .accepts(value)
            .then(|| Self::ALL[value as usize])
    }

    pub const fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub const fn has_gain(self) -> bool {
        matches!(self, Self::Bell | Self::LowShelf | Self::HighShelf)
    }

    pub const fn is_cut(self) -> bool {
        matches!(self, Self::LowCut | Self::HighCut)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub id: Id,
    #[serde(deserialize_with = "read_band_controls")]
    pub controls: Controls,
}

impl EqBand {
    pub const PARAMS: &'static [Param] = &[
        Param::Frequency,
        Param::Gain,
        Param::EqQ,
        Param::EqShape,
        Param::EqRange,
        Param::EqThreshold,
        Param::EqSlope,
        Param::Bypass,
    ];

    pub(crate) fn defaults() -> Controls {
        Self::PARAMS
            .iter()
            .map(|&p| (p, p.spec().default))
            .collect()
    }

    pub fn new(shape: EqShape, frequency: f64, gain: f64) -> Self {
        let mut band = Self::default();
        band.controls.insert(Param::EqShape, shape as u8 as f64);
        band.controls.insert(Param::Frequency, frequency);
        band.controls.insert(Param::Gain, gain);
        band
    }
}

impl Default for EqBand {
    fn default() -> Self {
        Self {
            id: Id::new(),
            controls: Self::defaults(),
        }
    }
}

// Only the complete schema-1 pair denotes an older shelf. Leave malformed
// controls in place so normal project validation still rejects them.
fn read_band_controls<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Controls, D::Error> {
    let mut controls = Controls::deserialize(d)?;
    if controls.len() == 2
        && controls.contains_key(&Param::Frequency)
        && controls.contains_key(&Param::Gain)
    {
        for &key in &EqBand::PARAMS[2..] {
            controls.insert(key, key.spec().default);
        }
    }
    Ok(controls)
}
