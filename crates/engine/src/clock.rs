//! Musical positions become absolute sample boundaries once, at plan preparation.
use crate::EngineError;
use diva_domain::{Division, LoopRange, Meter, Project, Target, Time};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Clock {
    rate: u32,
    meter: Meter,
    numerator: u128,
    denominator: u128,
}

impl Clock {
    pub fn new(project: &Project, rate: u32) -> Result<Self, EngineError> {
        let meter = project.meter;
        if !(40.0..=240.0).contains(&project.bpm)
            || !(8_000..=384_000).contains(&rate)
            || meter.beats == 0
            || meter.denominator == 0
        {
            return Err(EngineError::Timing);
        }
        // Decompose the stored tempo into an exact binary ratio. For 40–240 BPM
        // the significand uses 53 bits and the denominator uses at most 48 bits.
        let bits = project.bpm.to_bits();
        let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
        let exponent = 1075 - (bits >> 52);
        Ok(Self {
            rate,
            meter,
            numerator: (u128::from(rate) * 60 * 4 * u128::from(meter.beats)) << exponent,
            denominator: u128::from(meter.denominator) * u128::from(mantissa),
        })
    }

    fn parts(self, position: Time) -> Result<(u64, u128, u128), EngineError> {
        let bars = u128::try_from(position.num()).map_err(|_| EngineError::Timing)?;
        let den = self.denominator * position.den() as u128;
        let (whole, remainder) = if let Some(num) = self.numerator.checked_mul(bars) {
            (num / den, num % den)
        } else {
            // Long division avoids a 145-bit intermediate for large fractions.
            // den < 2^124, so doubling a remainder plus one bar is safe.
            let (mut quotient, mut rem) = (0u128, 0u128);
            for bit in (0..63).rev() {
                rem = 2 * rem + ((bars >> bit) & 1) * self.numerator;
                quotient = 2 * quotient + rem / den;
                rem %= den;
            }
            (quotient, rem)
        };
        Ok((
            whole.try_into().map_err(|_| EngineError::Timing)?,
            remainder,
            den,
        ))
    }

    pub fn at(self, position: Time) -> Result<u64, EngineError> {
        let (whole, rest, den) = self.parts(position)?;
        whole
            .checked_add(u64::from(2 * rest >= den))
            .ok_or(EngineError::Timing)
    }

    /// Quantize a musical tap with the same exact half-frame rule as note starts.
    /// The processor also accepts continuously automated Free values in milliseconds.
    pub fn delay_ms(self, division: Division) -> Result<f64, EngineError> {
        let (num, den) = division.parts();
        let bars = Time::new(
            i64::from(num) * i64::from(self.meter.denominator),
            i64::from(den) * i64::from(self.meter.beats),
        );
        Ok(self.at(bars)? as f64 * 1000. / f64::from(self.rate))
    }

    pub fn loop_frames(self, range: LoopRange) -> Result<Option<(u64, u64)>, EngineError> {
        if !range.enabled {
            return Ok(None);
        }
        // Absolute endpoints can round differently from the duration.
        let start = self.at(range.start)?;
        let end = self.at(range.end)?;
        if start >= end {
            return Err(EngineError::ShortLoop);
        }
        Ok(Some((start, end)))
    }

    pub fn frames_per_bar(self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }
    pub fn bars(self, frame: u64) -> f64 {
        frame as f64 / self.frames_per_bar()
    }
}

/// Read active Sync automation at the same sample boundary as the renderer.
/// A frame reported in bars can sit just before a point rounded onto that frame.
/// Keep the exact cursor for stopped edits, Free curves and manual overrides.
pub fn sync_step_time(
    project: &Project,
    target: Target,
    cursor: Time,
    playback_rate: Option<u32>,
) -> Time {
    let Some(rate) = playback_rate else {
        return cursor;
    };
    if target.param().timing().is_none() {
        return cursor;
    }
    let Some(curve) = project.curve(target) else {
        return cursor;
    };
    if !curve.synced || curve.override_value.is_some() {
        return cursor;
    }
    let Ok(clock) = Clock::new(project, rate) else {
        return cursor;
    };
    let Ok(frame) = clock.at(cursor) else {
        return cursor;
    };
    // Match Lane::at when several musical positions fall on the same frame.
    let next = curve.points.partition_point(|point| {
        point.time <= cursor || clock.at(point.time).is_ok_and(|at| at <= frame)
    });
    curve.points[..next]
        .last()
        .map_or(cursor, |point| point.time.max(cursor))
}

/// Number of stereo frames in a bounded export. Round the total including tail once.
pub fn frames_for_range(
    project: &Project,
    rate: u32,
    start: Time,
    end: Time,
    tail_seconds: f64,
) -> Result<u64, EngineError> {
    if !matches!(rate, 44_100 | 48_000)
        || !(0.0..=30.0).contains(&tail_seconds)
        || start < Time::ZERO
        || end <= start
        || end > project.length
    {
        return Err(EngineError::InvalidRange);
    }
    let clock = Clock::new(project, rate)?;
    let duration = end.checked_sub(start)?;
    if tail_seconds == 0. {
        return clock.at(duration);
    }
    let (whole, rest, den) = clock.parts(duration)?;
    let extra = rest as f64 / den as f64 + f64::from(rate) * tail_seconds;
    whole
        .checked_add(extra.round() as u64)
        .ok_or(EngineError::Timing)
}
