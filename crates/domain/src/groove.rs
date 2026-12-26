//! Original rhythmic templates shared by pattern editing and MIDI processors.
use crate::{Meter, Note, Time, TimeError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Groove {
    #[default]
    Straight,
    Swing,
    PushPull,
}

// Timing in twelfths of a subdivision and velocity in MIDI units.
type Step = (i16, i16);
const SWING: &[Step] = &[(0, 0), (4, -10)];
const PUSH_PULL: &[Step] = &[(0, 0), (-2, 8), (2, -6), (1, 5)];

struct Interval {
    left: Step,
    right: Step,
    steps_per_bar: i128,
    // Fraction inside this interval, using the original Time denominator.
    remainder: i128,
}

impl Groove {
    pub const ALL: [Self; 3] = [Self::Straight, Self::Swing, Self::PushPull];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Straight => "Straight",
            Self::Swing => "Swing",
            Self::PushPull => "Push & Pull",
        }
    }

    fn interval(self, time: Time, meter: Meter) -> Option<Interval> {
        let (division, steps) = match self {
            Self::Straight => return None,
            Self::Swing => (8, SWING),
            Self::PushPull => (16, PUSH_PULL),
        };
        let count =
            (usize::from(meter.beats) * division).checked_div(usize::from(meter.denominator))?;
        let den = i128::from(time.den());
        let phase = i128::from(time.num().rem_euclid(time.den())) * count as i128;
        let index = (phase / den) as usize;
        Some(Interval {
            left: steps[index % steps.len()],
            // A partial cycle must still end on the next bar's unshifted downbeat.
            right: if index + 1 == count {
                steps[0]
            } else {
                steps[(index + 1) % steps.len()]
            },
            steps_per_bar: count as i128,
            remainder: phase % den,
        })
    }

    /// Interpolate between adjacent template positions. The mapping is strictly
    /// increasing, including off-grid times and the last step of an odd meter.
    pub fn position(self, time: Time, meter: Meter, amount: u8) -> Result<Time, TimeError> {
        if amount == 0 {
            return Ok(time);
        }
        let Some(cell) = self.interval(time, meter) else {
            return Ok(time);
        };
        let den = i128::from(time.den());
        let shift = i128::from(cell.left.0) * (den - cell.remainder)
            + i128::from(cell.right.0) * cell.remainder;
        // Scale once in i128 to keep intermediate denominators out of Time.
        // Each i64 term is multiplied by at most 255 × 16 × 12 × 100.
        let scale = cell.steps_per_bar * 12 * 100;
        Time::reduce(
            i128::from(time.num()) * scale + shift * i128::from(amount.min(100)),
            den * scale,
        )
    }

    /// Read the nearest accent at the straight onset. Ties use the earlier step.
    pub fn velocity(self, time: Time, meter: Meter, amount: u8, velocity: u8) -> u8 {
        let Some(cell) = self.interval(time, meter) else {
            return velocity;
        };
        let accent = if 2 * cell.remainder <= i128::from(time.den()) {
            cell.left.1
        } else {
            cell.right.1
        };
        let delta = accent * i16::from(amount.min(100));
        let rounded = (delta + delta.signum() * 50) / 100;
        (i16::from(velocity) + rounded).clamp(1, 127) as u8
    }

    /// Warp both ends of each gate from the same unedited take. EditNotes
    /// validates the result against the pattern boundary and unselected notes.
    pub fn notes(self, source: &[Note], meter: Meter, amount: u8) -> Result<Vec<Note>, TimeError> {
        source
            .iter()
            .map(|note| {
                let start = self.position(note.start, meter, amount)?;
                let end = self.position(note.start.checked_add(note.duration)?, meter, amount)?;
                Ok(Note {
                    start,
                    duration: end.checked_sub(start)?,
                    velocity: self.velocity(note.start, meter, amount, note.velocity),
                    ..note.clone()
                })
            })
            .collect()
    }
}
