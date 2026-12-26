//! Song-time edits on an automation lane. A passage owns [start, end).
use crate::{Curve, Error, Id, Point, SegmentSource, Target, Time};

/// Clipboard content. Times are relative to the selection, including its endpoint.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    target: Target,
    synced: bool,
    points: Vec<Point>,
}

impl Passage {
    pub fn duration(&self) -> Time {
        self.points.last().expect("passage has two boundaries").time
    }
}

fn bounds(start: Time, end: Time, length: Time) -> Result<(), Error> {
    if start < Time::ZERO || start >= end || end > length {
        return Err(Error::Invalid(
            "Keep the whole automation passage inside the song",
        ));
    }
    Ok(())
}

impl Curve {
    /// Insert an anchor without changing either part of a shaped segment.
    /// The two normalized subsegments are rational curves of the same family.
    fn split_at(&mut self, time: Time) {
        let i = self.points.partition_point(|p| p.time < time);
        if self.points.get(i).is_some_and(|p| p.time == time) {
            return;
        }
        let mut point = Point::new(time, self.automated_value(time));
        if i > 0 && i < self.points.len() && !self.stepped() {
            let (left, right) = self.points.split_at_mut(i);
            let (a, b) = (&mut left[i - 1], &right[0]);
            if a.value != b.value {
                let source = a.source.get_or_insert_with(|| {
                    Box::new(SegmentSource {
                        start: a.time,
                        end: b.time,
                        from: a.value,
                        to: b.value,
                        bend: a.bend,
                    })
                });
                // Sample rounding is not additive. Keep the two original frame
                // anchors, even when the editor cuts an already clipped curve.
                point.source = Some(source.clone());
                let u = Point::fraction(source.start, source.end, time);
                point.value = Point::interpolate(source.from, source.to, source.bend, u);
                point.bend = source.shape(time, b.time);
                a.bend = source.shape(a.time, time);
            }
        }
        self.points.insert(i, point);
    }

    pub fn copy_passage(&self, start: Time, end: Time) -> Result<Passage, Error> {
        bounds(start, end, end)?;
        let mut source = self.clone();
        source.split_at(start);
        source.split_at(end);
        let first = source.points.partition_point(|p| p.time <= start) - 1;
        let last = source.points.partition_point(|p| p.time < end);
        let mut points = source.points[first..=last].to_vec();
        for p in &mut points {
            p.time = p.time.checked_sub(start)?;
            // A pasted passage gets its own frame anchors at its new position.
            p.source = None;
        }
        points.last_mut().expect("end anchor").bend = 0.;
        Ok(Passage {
            target: self.target,
            synced: self.synced,
            points,
        })
    }

    /// Keep the exterior's incoming and outgoing limits. At a join only two
    /// values are needed, regardless of existing jumps on either boundary.
    pub(super) fn paste_passage(
        &mut self,
        start: Time,
        mut span: Passage,
        length: Time,
        moving: bool,
    ) -> Result<(), Error> {
        if self.target != span.target || self.synced != span.synced {
            return Err(Error::Invalid(
                "Paste into the original automation lane in the same timing mode",
            ));
        }
        let end = start.checked_add(span.duration())?;
        bounds(start, end, end)?;
        if start > length {
            return Err(Error::Invalid(
                "Start the passage inside the song or at its end",
            ));
        }
        // The global extension pass includes the destination's end anchor.
        if moving && let Some(anchor) = self.points.iter_mut().find(|p| p.id == span.points[0].id) {
            // The new boundary left behind by a move has its own identity.
            anchor.id = Id::new();
        }
        let stepped = self.stepped();
        self.split_at(start);
        self.split_at(end);
        let first = self.points.partition_point(|p| p.time < start);
        let last = self.points.partition_point(|p| p.time <= end) - 1;
        let mut incoming = self.points[first].clone();
        incoming.bend = 0.;
        incoming.source = None;
        let outgoing = self.points[last].clone();
        let count = span.points.len();
        for (i, p) in span.points.iter_mut().enumerate() {
            if !moving || i + 1 == count {
                // The end anchor is outside the half-open selection.
                p.id = Id::new();
            }
            p.time = p.time.checked_add(start)?;
        }
        if stepped && first == 0 && start > Time::ZERO && incoming.value != span.points[0].value {
            // Before the original first step the lane held its first value.
            incoming.time = Time::ZERO;
            span.points.insert(0, incoming);
        } else if !stepped && start > Time::ZERO && incoming.value != span.points[0].value {
            span.points.insert(0, incoming);
        }
        if stepped || outgoing.value == span.points.last().expect("end anchor").value {
            span.points.pop();
        }
        span.points.push(outgoing);
        self.points.splice(first..=last, span.points);
        Ok(())
    }

    pub(super) fn clear_passage(
        &mut self,
        start: Time,
        end: Time,
        length: Time,
    ) -> Result<(), Error> {
        bounds(start, end, length)?;
        if start == Time::ZERO && end == length {
            if !matches!(self.points.as_slice(), [p] if p.time == Time::ZERO && p.value == self.base)
            {
                self.points = vec![Point::new(Time::ZERO, self.base)];
            }
            return Ok(());
        }
        let at = self.points.partition_point(|p| p.time < start);
        if self.points.get(at).is_none_or(|next| {
            next.time >= end
                && (at == 0
                    || self.stepped()
                    || self.points[at - 1].bend == 0.
                    || self.points[at - 1].value == next.value)
        }) {
            return Ok(());
        }
        self.split_at(start);
        self.split_at(end);
        let first = self.points.partition_point(|p| p.time < start);
        let last = self.points.partition_point(|p| p.time <= end) - 1;
        if self.stepped() {
            // Hold the value before the selection until the first untouched step.
            if first > 0 {
                self.points.drain(first..last);
                return Ok(());
            }
            if start == Time::ZERO {
                self.points[first].value = self.base;
            }
        }
        self.points[first].bend = 0.;
        self.points[first].source = None;
        self.points.drain(first + 1..last);
        Ok(())
    }
}
