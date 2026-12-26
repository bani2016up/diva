//! An editable region and envelope on one immutable, collected recording.
use crate::Id;
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpulseResponse {
    pub recording: Id,
    pub start: u64,
    pub end: Option<u64>,
    /// Additional attenuation at the last retained frame. Zero preserves the capture.
    pub decay_db: f64,
}

impl ImpulseResponse {
    pub const MAX_SECONDS: u32 = 12;
    pub const MAX_DECAY_DB: f64 = 96.;

    pub fn new(recording: Id) -> Self {
        Self {
            recording,
            start: 0,
            end: None,
            decay_db: 0.,
        }
    }

    pub(crate) fn valid(self) -> bool {
        self.end.is_none_or(|end| end > self.start)
            && (0. ..=Self::MAX_DECAY_DB).contains(&self.decay_db)
    }

    pub fn region(self, frames: u64, rate: u32) -> Result<Range<u64>, &'static str> {
        let end = self.end.unwrap_or(frames);
        if !self.valid() || self.start >= end || end > frames || rate == 0 {
            return Err("Set the impulse response region within the recording.");
        }
        if end - self.start > u64::from(rate) * u64::from(Self::MAX_SECONDS) {
            return Err("Trim the impulse response to 12 seconds or less.");
        }
        Ok(self.start..end)
    }

    /// The extra envelope is linear in dB across the retained region.
    pub fn decay_gain(self, position: f64) -> f32 {
        10f64.powf(-self.decay_db * position.clamp(0., 1.) / 20.) as f32
    }
}
