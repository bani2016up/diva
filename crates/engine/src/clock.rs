//! Musical positions become absolute sample boundaries once, at plan preparation.
use crate::{EngineError, RecordingInfo};
use diva_domain::{Division, Id, LoopRange, Meter, Node, Project, Time};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Clock {
    rate: u32,
    meter: Meter,
    numerator: u128,
    denominator: u128,
}

impl Clock {
    pub fn new(project: &Project, rate: u32) -> Result<Self, EngineError> {
        if !(8_000..=384_000).contains(&rate) {
            return Err(EngineError::Timing);
        }
        let (seconds, denominator) = project
            .seconds_per_bar_ratio()
            .map_err(|_| EngineError::Timing)?;
        Ok(Self {
            rate,
            meter: project.meter,
            numerator: u128::from(rate) * seconds,
            denominator,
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

    /// Keep a recorded point on an existing musical boundary when the
    /// audio clock has a simple ratio, e.g. frame 128 at 120 BPM is 1/750 bar.
    pub fn frame_time(self, frame: u64) -> Result<Time, EngineError> {
        let (mut a, mut b) = (self.numerator, self.denominator);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let ticks = self.numerator / a;
        let step = self.denominator / a;
        if ticks <= 1_000_000_000
            && let Ok(num) = i64::try_from(u128::from(frame) * step)
        {
            return Ok(Time::new(num, ticks as i64));
        }
        // Fractional BPM can require more bits than Time allows. Use one
        // common grid for the passage and check the inverse before recording.
        let time = Time::new((self.bars(frame) * 1e9).round() as i64, 1_000_000_000);
        if self.at(time)? != frame {
            return Err(EngineError::Timing);
        }
        Ok(time)
    }
}

impl RecordingInfo {
    /// The shortest whole number of grid steps covering every source frame.
    /// Round only once, using the exact tempo ratio shared with the renderer.
    pub fn snapped_duration(
        self,
        project: &Project,
        steps_per_bar: i64,
    ) -> Result<Time, EngineError> {
        let ratio = project
            .seconds_per_bar_ratio()
            .map_err(|_| EngineError::Timing)?;
        self.snapped_at(ratio, steps_per_bar)
    }

    /// Click placement covers one warped phrase, or one complete source
    /// cycle. Unwarped recordings retain the original file-length rule.
    pub fn snapped_player_duration(
        mut self,
        project: &Project,
        player: &Node,
        take: Id,
        steps_per_bar: i64,
    ) -> Result<Time, EngineError> {
        let Some(warp) = player.active_warp(take) else {
            return self.snapped_duration(project, steps_per_bar);
        };
        if warp.first_beat >= self.frames {
            return Err(EngineError::Dependency(
                "First beat must be inside the recording".into(),
            ));
        }
        self.frames = match player.active_loop(take) {
            Some(r) if r.start < r.end && r.end <= self.frames => r.end - r.start,
            Some(_) => return Err(EngineError::Dependency("Loop exceeds the recording".into())),
            None => self.frames - warp.first_beat,
        };
        self.snapped_at(project.recording_bar_ratio(player, take)?, steps_per_bar)
    }

    fn snapped_at(self, (num, den): (u128, u128), steps_per_bar: i64) -> Result<Time, EngineError> {
        let grid = u128::try_from(steps_per_bar).map_err(|_| EngineError::Timing)?;
        if grid == 0 || self.frames == 0 || self.sample_rate == 0 {
            return Err(EngineError::Timing);
        }
        let ticks = u128::from(self.frames)
            .checked_mul(den)
            .and_then(|n| n.checked_mul(grid))
            .ok_or(EngineError::Timing)?
            .div_ceil(u128::from(self.sample_rate) * num);
        Ok(Time::checked(
            ticks.try_into().map_err(|_| EngineError::Timing)?,
            steps_per_bar,
        )?)
    }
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
