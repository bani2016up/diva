//! Musical durations are fractions of a whole note, independent of bars and meter.
use crate::Param;
use serde::{Deserialize, Serialize};

/// Persist the fraction itself. Menu order and display aliases can change independently.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "[u8; 2]")]
pub struct Division(u8, u8);

impl Division {
    /// Ordered by increasing period, including dotted and triplet durations.
    pub const ALL: &'static [Self] = &[
        Self(1, 128),
        Self(1, 96),
        Self(1, 64),
        Self(1, 48),
        Self(3, 128),
        Self(1, 32),
        Self(1, 24),
        Self(3, 64),
        Self(1, 16),
        Self(1, 12),
        Self(3, 32),
        Self(1, 8),
        Self(1, 6),
        Self(3, 16),
        Self(1, 4),
        Self(1, 3),
        Self(3, 8),
        Self(1, 2),
        Self(2, 3),
        Self(3, 4),
        Self(1, 1),
    ];

    pub fn parts(self) -> (u8, u8) {
        (self.0, self.1)
    }

    /// The scalar representation used by the shared automation editor.
    pub fn fraction(self) -> f64 {
        f64::from(self.0) / f64::from(self.1)
    }

    pub fn from_fraction(value: f64) -> Option<Self> {
        Self::ALL.iter().copied().find(|d| d.fraction() == value)
    }

    pub fn seconds(self, bpm: f64) -> f64 {
        240. * f64::from(self.0) / (bpm * f64::from(self.1))
    }
}

impl TryFrom<[u8; 2]> for Division {
    type Error = &'static str;

    fn try_from([num, den]: [u8; 2]) -> Result<Self, Self::Error> {
        let d = Self(num, den);
        Self::ALL
            .contains(&d)
            .then_some(d)
            .ok_or("Unsupported note division")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingUnit {
    Milliseconds,
    Seconds,
    /// Repetition rate only. Pitch and filter frequencies have no timing specification.
    Hertz,
}

impl TimingUnit {
    /// One cycle per period for a rate. Free values are already in processor units.
    pub fn resolve(self, division: Option<Division>, free: f64, bpm: f64) -> f64 {
        let Some(division) = division else {
            return free;
        };
        let period = division.seconds(bpm);
        match self {
            Self::Milliseconds => period * 1000.,
            Self::Seconds => period,
            Self::Hertz => period.recip(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingSpec {
    pub unit: TimingUnit,
    pub default: Division,
}

impl Param {
    /// Opt in by musical role. Both the editor and score compiler use this registry.
    pub const fn timing(self) -> Option<TimingSpec> {
        use TimingUnit::*;
        let (unit, default) = match self {
            Self::Attack => (Milliseconds, Division(1, 48)),
            Self::Release => (Milliseconds, Division(1, 3)),
            Self::Time => (Milliseconds, Division(1, 4)),
            Self::Decay => (Seconds, Division(3, 4)),
            _ => return None,
        };
        Some(TimingSpec { unit, default })
    }

    /// Resolve a stored base, automation point or override at project tempo.
    pub fn physical(self, raw: f64, synced: bool, bpm: f64) -> Option<f64> {
        if !synced {
            return Some(raw);
        }
        let division = Division::from_fraction(raw)?;
        Some(self.timing()?.unit.resolve(Some(division), raw, bpm))
    }
}
