use crate::{AudioPlacement, Error, Id, Pattern, Placement, Project, Time};
use std::collections::HashSet;

// Scale a positive fraction one digit at a time, rounding halfway up.
// Both denominators below are smaller than 2^124. The remainder fits
// even when multiplying the numerator directly by 10^digits would not.
fn rounded_ticks(num: u128, den: u128, digits: u32) -> u128 {
    let (mut value, mut rem) = (num / den, num % den);
    for _ in 0..digits {
        rem *= 10;
        value = value * 10 + rem / den;
        rem %= den;
    }
    value + u128::from(rem * 2 >= den)
}

fn nanos_at(span: Time, (num, den): (u128, u128)) -> i128 {
    let nanos = rounded_ticks(
        u128::from(span.num().unsigned_abs()) * num,
        span.den() as u128 * den,
        9,
    );
    i128::from(span.num().signum()) * nanos as i128
}

impl AudioPlacement {
    pub(crate) fn base_offset(&self, seconds_per_bar: (u128, u128)) -> Result<u64, Error> {
        let Some(delta) = self.trim_delta else {
            return Ok(self.offset_nanos);
        };
        let base = i128::from(self.offset_nanos) - nanos_at(delta, seconds_per_bar);
        if base == 0 && delta < Time::ZERO {
            return Err(Error::Invalid("A trim cannot precede the recording"));
        }
        u64::try_from(base).map_err(|_| Error::Invalid("Invalid recording trim origin"))
    }
}

impl Project {
    pub(super) fn rebase_audio_trims(&mut self, meter_changed: bool) {
        for clip in self
            .audio_placements
            .iter_mut()
            .filter(|c| c.trim_delta.is_some())
        {
            if meter_changed
                || self
                    .nodes
                    .iter()
                    .find(|n| n.id == clip.player)
                    .and_then(|n| n.active_warp(clip.recording))
                    .is_none()
            {
                clip.trim_delta = None;
            }
        }
    }

    fn trim_bar_ratio(&self, clip: &AudioPlacement) -> Result<(u128, u128), Error> {
        // A compound command may insert the player after its first trim.
        match self.node(clip.player) {
            Some(player) => self.recording_bar_ratio(player, clip.recording),
            None => self.seconds_per_bar_ratio(),
        }
    }

    /// The reference point moves with the clip. The signed trim delta
    /// keeps the original musical edge exact across moves and copies.
    pub fn audio_start_limit(&self, clip: &AudioPlacement) -> Time {
        let Ok(seconds) = self.trim_bar_ratio(clip) else {
            return clip.start;
        };
        let Ok(reference) = clip
            .start
            .checked_sub(clip.trim_delta.unwrap_or(Time::ZERO))
        else {
            return clip.start;
        };
        let Ok(base) = clip.base_offset(seconds) else {
            return clip.start;
        };
        if base == 0 {
            return reference.max(Time::ZERO);
        }
        let base = i128::from(base);
        if reference <= Time::ZERO || nanos_at(reference, seconds) <= base {
            return Time::ZERO;
        }
        // A manually set offset may meet a neighboring fractional edge
        // exactly in source nanoseconds. Retain the exact shared boundary.
        if let Some(edge) = self
            .audio_placements
            .iter()
            .filter(|p| p.player == clip.player)
            .map(AudioPlacement::end)
            .filter(|&t| t < clip.start)
            .max()
            .filter(|&t| {
                reference
                    .checked_sub(t)
                    .is_ok_and(|span| nanos_at(span, seconds) == base)
            })
        {
            return edge;
        }
        // A compact exact fraction preserves intervals like one third of
        // a bar at 80 BPM. The full binary tempo ratio can consume nearly
        // every i64 bit even for ten milliseconds at 123.45 BPM.
        let num = base as u128 * seconds.1;
        let den = 1_000_000_000 * seconds.0;
        const PRECISION: u32 = 12;
        if let Ok(span) = Time::reduce(num as i128, den as i128)
            && span.den() <= 10i64.pow(PRECISION)
            && let Ok(origin) = reference.checked_sub(span)
        {
            return origin.max(Time::ZERO).min(clip.start);
        }
        // At the slowest supported meter, half a 10^-12 bar tick is
        // below 0.2 ns. Only use a coarser scale if the fraction cannot
        // fit and the resulting span still recovers the same nanosecond.
        for digits in [PRECISION, 9, 6] {
            let ticks = rounded_ticks(num, den, digits);
            if let Ok(span) = Time::reduce(ticks as i128, 10i128.pow(digits))
                && nanos_at(span, seconds) == base
                && let Ok(origin) = reference.checked_sub(span)
            {
                return origin.max(Time::ZERO).min(clip.start);
            }
        }
        clip.start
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
        let clip = self
            .audio_placement(id)
            .ok_or(Error::Missing("audio placement", id))?;
        let seconds = self.trim_bar_ratio(clip)?;
        let slice = self.audio_placement_mut(id)?;
        if start != slice.start {
            // Derive the original integer offset, then round the total
            // displacement just once. A move changes neither value.
            let base = slice.base_offset(seconds)?;
            let previous = slice.trim_delta.unwrap_or(Time::ZERO);
            let delta = previous.checked_add(start.checked_sub(slice.start)?)?;
            if base == 0 && delta < Time::ZERO {
                return Err(Error::Invalid("A trim cannot precede the recording"));
            }
            let next = i128::from(base) + nanos_at(delta, seconds);
            slice.offset_nanos = u64::try_from(next)
                .map_err(|_| Error::Invalid("Keep the trim within the recording time range"))?;
            // Preserve a positive sub-nanosecond displacement from source zero.
            // Fully revealing a manual offset establishes a new zero reference.
            slice.trim_delta = (delta != Time::ZERO && (next != 0 || base == 0)).then_some(delta);
        }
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
