use crate::{AudioPlacement, Error, Id, Pattern, Placement, Project, Time};
use std::collections::HashSet;

fn nanos_at(at: Time, seconds_per_bar: f64) -> Result<u128, Error> {
    std::time::Duration::try_from_secs_f64(at.as_f64() * seconds_per_bar)
        .map(|t| t.as_nanos())
        .map_err(|_| Error::Invalid("Audio trim exceeds the supported time range"))
}

impl Project {
    /// Earliest recoverable left edge. Snap controls the drag delta, never
    /// the source boundary. Use the same rounded endpoints as `trim_audio`.
    pub fn audio_start_limit(&self, clip: &AudioPlacement) -> Time {
        if clip.offset_nanos == 0 {
            return clip.start;
        }
        let seconds = self.seconds_per_bar();
        let Ok(start) = nanos_at(clip.start, seconds) else {
            return clip.start;
        };
        let zero = start.saturating_sub(u128::from(clip.offset_nanos));
        // Moving or copying a trimmed clip can shift the rounded endpoint
        // difference by one nanosecond either way. Preserve an adjacent edge
        // like 7/3 exactly, even when no decimal expansion can represent it.
        if let Some(edge) = self
            .audio_placements
            .iter()
            .filter(|p| p.player == clip.player && p.end() < clip.start)
            .map(AudioPlacement::end)
            .max()
            .filter(|&t| nanos_at(t, seconds).is_ok_and(|at| at.abs_diff(zero) <= 1))
        {
            return edge;
        }
        let bars = zero as f64 / 1e9 / seconds;
        let mut limit = clip.start;
        // Prefer an editor time within that tolerance. Finer manual offsets
        // must still match exactly.
        for (scale, tolerance) in [(1_000_000, 1), (1_000_000_000, 0), (1_000_000_000_000, 0)] {
            let ticks = bars * scale as f64;
            if ticks >= i64::MAX as f64 {
                break;
            }
            let nearest = Time::new(ticks.round() as i64, scale);
            if nearest < clip.start
                && nanos_at(nearest, seconds).is_ok_and(|at| at.abs_diff(zero) <= tolerance)
            {
                return nearest;
            }
            limit = limit.min(Time::new(ticks.ceil() as i64, scale));
        }
        limit
    }

    pub(super) fn pattern_mut(&mut self, id: Id) -> Result<&mut Pattern, Error> {
        self.patterns
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Missing("pattern", id))
    }

    pub(super) fn placement_mut(&mut self, id: Id) -> Result<&mut Placement, Error> {
        self.placements
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Missing("placement", id))
    }

    pub(super) fn audio_placement_mut(&mut self, id: Id) -> Result<&mut AudioPlacement, Error> {
        self.audio_placements
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Missing("audio placement", id))
    }

    pub(super) fn trim_audio(&mut self, id: Id, start: Time, end: Time) -> Result<(), Error> {
        let seconds = self.seconds_per_bar();
        let slice = self.audio_placement_mut(id)?;
        // Round absolute endpoints so adjacent trims telescope exactly. Rounding
        // each drag separately can put a later restore a nanosecond before zero.
        let elapsed = nanos_at(start, seconds)?.abs_diff(nanos_at(slice.start, seconds)?);
        let elapsed = u64::try_from(elapsed)
            .map_err(|_| Error::Invalid("Audio trim exceeds the supported time range"))?;
        let offset = slice.offset_nanos;
        slice.offset_nanos = if start < slice.start {
            // Moving a trimmed window can change the rounded difference by one.
            if elapsed.abs_diff(offset) <= 1 {
                Some(0)
            } else {
                offset.checked_sub(elapsed)
            }
        } else {
            offset.checked_add(elapsed)
        }
        .ok_or(Error::Invalid(
            "Keep the trim within the recording time range",
        ))?;
        slice.start = start;
        slice.duration = end.checked_sub(start)?;
        Ok(())
    }

    pub(super) fn place_range(
        &mut self,
        oscillator: Id,
        pattern: Id,
        start: Time,
        end: Time,
    ) -> Result<(), Error> {
        let pattern = self
            .pattern(pattern)
            .ok_or(Error::Missing("pattern", pattern))?;
        let mut slice = Placement::new(oscillator, pattern, start);
        slice.duration = pattern.length.min(end.checked_sub(start)?);
        self.placements.push(slice);
        Ok(())
    }

    fn selected_placements(&self, ids: &[Id]) -> Result<HashSet<Id>, Error> {
        let selected: HashSet<_> = ids.iter().copied().collect();
        if selected.len() != ids.len()
            || self
                .placement_windows()
                .filter(|p| selected.contains(&p.id))
                .count()
                != selected.len()
        {
            return Err(Error::Invalid("Select existing placements exactly once"));
        }
        Ok(selected)
    }

    pub(super) fn delete_placements(&mut self, ids: &[Id]) -> Result<(), Error> {
        let selected = self.selected_placements(ids)?;
        self.placements.retain(|p| !selected.contains(&p.id));
        self.audio_placements.retain(|p| !selected.contains(&p.id));
        Ok(())
    }

    pub(super) fn move_placements(
        &mut self,
        ids: &[Id],
        delta: Time,
        copy: bool,
    ) -> Result<(), Error> {
        let selected = self.selected_placements(ids)?;
        let mut copies = Vec::new();
        for slice in self
            .placements
            .iter_mut()
            .filter(|p| selected.contains(&p.id))
        {
            let start = slice.start.checked_add(delta)?;
            if copy {
                copies.push(Placement {
                    id: Id::new(),
                    start,
                    ..slice.clone()
                });
            } else {
                slice.start = start;
            }
        }
        self.placements.extend(copies);
        let mut audio_copies = Vec::new();
        for slice in self
            .audio_placements
            .iter_mut()
            .filter(|p| selected.contains(&p.id))
        {
            let start = slice.start.checked_add(delta)?;
            if copy {
                audio_copies.push(AudioPlacement {
                    id: Id::new(),
                    start,
                    ..slice.clone()
                });
            } else {
                slice.start = start;
            }
        }
        self.audio_placements.extend(audio_copies);
        Ok(())
    }

    pub(super) fn make_independent(&mut self, id: Id) -> Result<(), Error> {
        let pattern = self.placement_mut(id)?.pattern;
        let mut copy = self
            .pattern(pattern)
            .ok_or(Error::Missing("pattern", pattern))?
            .clone();
        copy.id = Id::new();
        copy.name = self.next_pattern_name();
        for note in &mut copy.notes {
            note.id = Id::new();
        }
        self.placement_mut(id)?.pattern = copy.id;
        self.patterns.push(copy);
        Ok(())
    }

    pub(super) fn replace_pattern(&mut self, id: Id, pattern: Id) -> Result<(), Error> {
        let length = self
            .pattern(pattern)
            .ok_or(Error::Missing("pattern", pattern))?
            .length;
        let slice = self.placement_mut(id)?;
        let span = slice.duration.checked_mul(slice.rate)?.min(length);
        // Changing back to an extended pattern must not depend on the
        // latest possible offset when this slice already fits exactly.
        if !slice
            .offset
            .checked_add(span)
            .is_ok_and(|end| end <= length)
        {
            slice.offset = slice.offset.min(length.checked_sub(span)?);
        }
        slice.duration = span.checked_div(slice.rate)?;
        slice.pattern = pattern;
        Ok(())
    }

    pub(super) fn trim(
        &mut self,
        id: Id,
        start: Time,
        end: Time,
        pending: &mut std::collections::BTreeMap<Id, Time>,
    ) -> Result<(), Error> {
        let slice = self.placement_mut(id)?;
        let source_delta = start.checked_sub(slice.start)?.checked_mul(slice.rate)?;
        slice.offset = slice.offset.checked_add(source_delta)?;
        slice.start = start;
        slice.duration = end.checked_sub(start)?;
        // Other placements keep their own slices even when the shared source grows.
        // A later command in the same gesture may replace an intermediate
        // slice. Final placement validation always checks its source end.
        let Ok(source_end) = slice.checked_source_end() else {
            return Ok(());
        };
        let pattern_id = slice.pattern;
        if let Some(pattern) = self.patterns.iter_mut().find(|p| p.id == pattern_id) {
            pattern.length = pattern.length.max(source_end);
        } else {
            pending
                .entry(pattern_id)
                .and_modify(|end| *end = (*end).max(source_end))
                .or_insert(source_end);
        }
        Ok(())
    }

    pub(super) fn set_rate(&mut self, id: Id, rate: Time) -> Result<(), Error> {
        let slice = self.placement_mut(id)?;
        slice.duration = slice.duration.checked_mul(slice.rate)?.checked_div(rate)?;
        slice.rate = rate;
        Ok(())
    }

    pub(super) fn extend_song(&mut self) -> Result<(), Error> {
        let mut end = self.length.max(self.loop_range.end);
        for placement in self.placement_windows() {
            end = end.max(placement.start.checked_add(placement.duration)?);
        }
        for point in self.curves.iter().filter_map(|curve| curve.points.last()) {
            end = end.max(point.time);
        }
        self.length = Time::bars(end.ceil());
        Ok(())
    }
}
