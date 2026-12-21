use crate::{Id, Time};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Meter {
    pub beats: u8,
    pub denominator: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LoopRange {
    pub enabled: bool,
    pub start: Time,
    pub end: Time,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Major,
    Minor,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Locrian,
}

impl Mode {
    pub const ALL: [Self; 7] = [
        Self::Major,
        Self::Minor,
        Self::Dorian,
        Self::Phrygian,
        Self::Lydian,
        Self::Mixolydian,
        Self::Locrian,
    ];

    pub const fn intervals(self) -> &'static [u8] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Self::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Self::Locrian => &[0, 1, 3, 5, 6, 8, 10],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Scale {
    pub enabled: bool,
    pub root: u8,
    pub mode: Mode,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rhythm {
    Auto,
    Eighths,
    Sixteenths,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Metronome {
    pub enabled: bool,
    pub rhythm: Rhythm,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub pitch: u8,
    pub velocity: u8,
    pub start: Time,
    pub duration: Time,
}

impl Note {
    pub fn new(pitch: u8, start: Time, duration: Time, velocity: u8) -> Self {
        Self {
            id: Id::new(),
            pitch,
            start,
            duration,
            velocity,
        }
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub id: Id,
    pub name: String,
    pub length: Time,
    pub notes: Vec<Note>,
}

impl Pattern {
    pub fn new(name: impl Into<String>, length: Time) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            length,
            notes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub id: Id,
    pub oscillator: Id,
    pub pattern: Id,
    pub start: Time,
    pub duration: Time,
    pub offset: Time,
    pub rate: Time,
}

impl Placement {
    pub fn new(oscillator: Id, pattern: &Pattern, start: Time) -> Self {
        Self {
            id: Id::new(),
            oscillator,
            pattern: pattern.id,
            start,
            duration: pattern.length,
            offset: Time::ZERO,
            rate: Time::ONE,
        }
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub(crate) fn checked_source_end(&self) -> Result<Time, crate::TimeError> {
        self.offset
            .checked_add(self.duration.checked_mul(self.rate)?)
    }

    pub fn source_time(&self, time: Time) -> Time {
        self.offset + (time - self.start) * self.rate
    }
}

/// A musical window into a recording at its original speed. The source offset
/// is independent of the tempo, meter and output device sample rate.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioPlacement {
    pub id: Id,
    pub player: Id,
    pub recording: Id,
    pub start: Time,
    pub duration: Time,
    pub offset_nanos: u64,
    /// Exact net left trim since the last offset or clock change. Playback
    /// reads only offset_nanos. This preserves the rounding phase for edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trim_delta: Option<Time>,
}

impl AudioPlacement {
    pub fn new(player: Id, recording: Id, start: Time, duration: Time) -> Self {
        Self {
            id: Id::new(),
            player,
            recording,
            start,
            duration,
            offset_nanos: 0,
            trim_delta: None,
        }
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub fn offset_seconds(&self) -> f64 {
        self.offset_nanos as f64 / 1e9
    }
}

/// Common timeline geometry for selection, snapping and export across both row types.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlacementWindow {
    pub id: Id,
    pub node: Id,
    pub start: Time,
    pub duration: Time,
}

impl PlacementWindow {
    pub fn end(self) -> Time {
        self.start + self.duration
    }
}
