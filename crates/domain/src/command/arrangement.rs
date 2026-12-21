use crate::{Error, Id, Pattern, Placement, Project, Time};
use std::collections::HashSet;

impl Project {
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
                .placements
                .iter()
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
        for placement in &self.placements {
            end = end.max(placement.start.checked_add(placement.duration)?);
        }
        for point in self.curves.iter().filter_map(|curve| curve.points.last()) {
            end = end.max(point.time);
        }
        self.length = Time::bars(end.ceil());
        Ok(())
    }
}
