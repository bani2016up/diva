//! Bounded, off-callback touch recording. Keep time on the unwrapped frame
//! axis until release, then splice only the most recent pass over each frame.
use crate::{CaptureStamp, EngineError, clock::Clock};
use diva_domain::{Command, Curve, Point, Project, Target, Time};

const MAX_EVENTS: usize = 4096;
const INTERRUPTED: EngineError =
    EngineError::Automation("Automation cancelled. Playback or its clock changed.");
type Result<T> = std::result::Result<T, EngineError>;

impl CaptureStamp {
    /// Start a relative drag at the value under the audio cursor, even when
    /// the editor has not polled the transport since the last loop pass.
    pub fn control_value(self, p: &Project, target: Target) -> Option<f64> {
        let time = Clock::new(p, self.rate).ok()?.frame_time(self.frame).ok()?;
        crate::control_value_at(p, target, time, Some(self.rate))
    }
}

pub struct AutomationTake {
    target: Target,
    origin: CaptureStamp,
    clock: Clock,
    end: u64,
    length: Time,
    cycle: Option<(u64, u64)>,
    range: diva_domain::LoopRange,
    events: Vec<(u64, f64)>,
    synced: bool,
    stepped: bool,
}

impl AutomationTake {
    pub fn begin(p: &Project, target: Target, first: CaptureStamp, value: f64) -> Result<Self> {
        let clock = Clock::new(p, first.rate)?;
        let end = clock.at(p.length)?;
        if first.frame >= end || p.base(target).is_none() {
            return Err(INTERRUPTED);
        }
        let synced = p.synced(target);
        if p.curve(target).is_some_and(|lane| lane.synced != synced) {
            return Err(EngineError::Automation(
                "Re-enable the original timing mode before writing this lane.",
            ));
        }
        let mut take = Self {
            target,
            origin: first,
            clock,
            end,
            length: p.length,
            cycle: clock
                .loop_frames(p.loop_range)?
                .filter(|&(_, end)| first.frame < end),
            range: p.loop_range,
            events: Vec::new(),
            synced,
            stepped: synced || target.param().stepped(),
        };
        take.push(first, value)?;
        Ok(take)
    }

    fn frame(&self, delta: u64) -> Result<u64> {
        let at = self.origin.frame.checked_add(delta).ok_or(INTERRUPTED)?;
        if let Some((a, b)) = self.cycle
            && at >= b
        {
            return Ok(a + (at - b) % (b - a));
        }
        if at > self.end {
            return Err(INTERRUPTED);
        }
        Ok(at)
    }

    fn offset(&self, stamp: CaptureStamp) -> Result<u64> {
        let dt = stamp
            .elapsed
            .checked_sub(self.origin.elapsed)
            .ok_or(INTERRUPTED)?;
        if stamp.run != self.origin.run
            || stamp.rate != self.origin.rate
            || self.events.last().is_some_and(|&(t, _)| t > dt)
            || self.frame(dt)? != stamp.frame
        {
            return Err(INTERRUPTED);
        }
        Ok(dt)
    }

    pub fn push(&mut self, stamp: CaptureStamp, value: f64) -> Result<()> {
        let dt = self.offset(stamp)?;
        let valid = if self.synced {
            self.target.param().sync_division(value).is_some()
        } else {
            self.target.param().spec().accepts(value)
        };
        if !valid {
            return Err(EngineError::Automation(
                "The recorded value is outside this parameter's range.",
            ));
        }
        if let Some((time, v)) = self.events.last_mut()
            && *time == dt
        {
            *v = value;
            return Ok(());
        }
        if self.events.len() == MAX_EVENTS {
            return Err(EngineError::Automation(
                "Automation cancelled after 4,096 control changes. Record a shorter gesture.",
            ));
        }
        self.events.push((dt, value));
        Ok(())
    }

    fn hold(&self, dt: u64) -> bool {
        self.stepped || dt > u64::from(self.origin.rate) / 10
    }

    // Incoming at a splice end, outgoing at a splice start.
    fn sample(&self, at: u64, incoming: bool) -> f64 {
        let i = self
            .events
            .partition_point(|&(t, _)| t < at || (t == at && !incoming));
        let (a, v) = self.events[i.saturating_sub(1)];
        let Some(&(b, w)) = self.events.get(i) else {
            return v;
        };
        if a == b || self.hold(b - a) {
            return v;
        }
        v + (w - v) * (at - a) as f64 / (b - a) as f64
    }

    fn time(&self, frame: u64) -> Result<Time> {
        if let Some((a, b)) = self.cycle {
            if frame == a {
                return Ok(self.range.start);
            }
            if frame == b {
                return Ok(self.range.end);
            }
        }
        if frame == self.end {
            return Ok(self.length);
        }
        self.clock.frame_time(frame)
    }

    fn segment(&self, first: u64, last: u64) -> Result<Command> {
        let at = self.frame(first)?;
        let start = self.time(at)?;
        let end = self.time(at + (last - first))?;
        // Simplify on the unwrapped frame axis. Rounding each event to song
        // time first can make a perfectly straight sweep look nonlinear.
        let mut points = vec![(first, self.sample(first, false))];
        for pair in self.events.windows(2) {
            let [(prev, left), (pos, right)] = [pair[0], pair[1]];
            if !(first < pos && pos < last) {
                continue;
            }
            if !self.stepped && left != right && self.hold(pos - prev) {
                append(&mut points, (pos, left), false);
            }
            append(&mut points, (pos, right), self.stepped);
        }
        let limit = (last, self.sample(last, true));
        if self.stepped {
            points.push(limit);
        } else {
            append(&mut points, limit, false);
        }
        let mut src = Curve::new(self.target, points[0].1);
        src.synced = self.synced;
        src.points[0].time = start;
        for (frame, value) in points.into_iter().skip(1) {
            src.points
                .push(Point::new(self.time(at + (frame - first))?, value));
        }
        Ok(Command::PastePassage(
            self.target,
            start,
            src.copy_passage(start, end)?,
        ))
    }

    /// The release frame belongs to the underlying automation. A touch
    /// shorter than a callback still records one editable frame.
    pub fn finish(self, release: CaptureStamp) -> Result<Command> {
        let total = self.offset(release)?.max(1);
        let mut commands = vec![
            Command::AddCurve(self.target),
            Command::ResumeAutomation(Some(self.target)),
        ];
        if let Some((a, b)) = self.cycle {
            // A seek before loop start can include a once-only introduction.
            let prefix = a.saturating_sub(self.origin.frame).min(total);
            if prefix != 0 {
                commands.push(self.segment(0, prefix)?);
            }
            let mut first = prefix.max(total.saturating_sub(b - a));
            while first < total {
                let last = total.min(first.saturating_add(b - self.frame(first)?));
                commands.push(self.segment(first, last)?);
                first = last;
            }
        } else {
            commands.push(self.segment(0, total)?);
        }
        Ok(Command::Compound(commands))
    }
}

fn append(points: &mut Vec<(u64, f64)>, (frame, value): (u64, f64), stepped: bool) {
    if stepped && points.last().is_some_and(|p| p.1 == value) {
        return;
    }
    if !stepped
        && let [.., (a, left), (b, middle)] = points.as_slice()
        && a < b
        && *b < frame
    {
        let u = (b - a) as f64 / (frame - a) as f64;
        if (middle - (left + (value - left) * u)).abs() <= 1e-10 {
            points.pop();
        }
    }
    points.push((frame, value));
}
