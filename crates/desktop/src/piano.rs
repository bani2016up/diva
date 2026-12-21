//! Each Oscillator keeps its own view onto a shared, immutable project pattern.

mod activity;
mod catalog;
mod edit;
mod velocity;
mod view;
pub use view::pitch_name;

use crate::Workspace;
use diva_domain::{Id, Meter, Pattern, Project, Time};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Piano {
    views: BTreeMap<Id, Roll>,
    note_edit: Option<edit::NoteEdit>,
    held: Option<(Id, u8)>,
    stem: Option<(Id, Id)>,
    velocity_edit: Option<(Id, Roll)>,
}

#[derive(Clone, Copy)]
pub struct Roll {
    pub pattern: Option<Id>,
    pub placement: Option<Id>,
    pub page: i64,
    pub octave: i8,
    manual_octave: bool,
    division: u8,
    lane: bool,
    pub audition: bool,
    cursor: Option<(u8, i64)>,
}

impl Default for Roll {
    fn default() -> Self {
        Self {
            pattern: None,
            placement: None,
            page: 0,
            octave: 4,
            manual_octave: false,
            division: 16,
            lane: true,
            audition: true,
            cursor: None,
        }
    }
}

/// Only the moving display cursor may need rounding. An imported offset
/// and a device timestamp can have coprime denominators whose sum cannot
/// be stored as Time, even though both placement boundaries fit.
fn source_cursor(p: &diva_domain::Placement, time: Time) -> Time {
    if let Ok(exact) = time
        .checked_sub(p.start)
        .and_then(|elapsed| elapsed.checked_mul(p.rate))
        .and_then(|span| p.offset.checked_add(span))
    {
        return exact;
    }
    // Compute the display fraction with wide intermediates. Reduce its
    // resolution for long sources so the whole bar index always fits.
    const SCALE: i128 = 1_000_000_000_000_000_000;
    let ticks = |t: Time| i128::from(t.num()) * SCALE / i128::from(t.den());
    let pos = ticks(p.offset)
        + (ticks(time) - ticks(p.start)) * i128::from(p.rate.num()) / i128::from(p.rate.den());
    let bars = pos.div_euclid(SCALE).clamp(0, i128::from(i64::MAX) - 1);
    let precision = (i128::from(i64::MAX) / (bars + 1)).min(1_000_000_000);
    let fraction = pos.rem_euclid(SCALE) * precision / SCALE;
    Time::new((bars * precision + fraction) as i64, precision as i64)
}

impl Roll {
    fn normalize(&mut self, project: &Project, id: Id, position: Time) {
        let current = self.placement.and_then(|key| project.placement(key));
        let active = project.active_placement(id, position);
        let first = project
            .placements
            .iter()
            .filter(|p| p.oscillator == id)
            .min_by_key(|p| p.start);
        let placement = current.or(active).or(first);
        let next = placement.map(|p| p.pattern).or(self.pattern);
        let pattern = next.and_then(|key| project.pattern(key));
        if self.pattern != next || self.placement != placement.map(|p| p.id) {
            self.page = placement
                .map(|p| {
                    if p.start <= position && position < p.end() {
                        source_cursor(p, position)
                    } else {
                        p.offset
                    }
                })
                .unwrap_or(Time::ZERO)
                .floor();
            self.manual_octave = false;
            self.octave = pattern.and_then(starting_octave).unwrap_or(4);
            self.cursor = None;
        }
        self.placement = placement.map(|p| p.id);
        self.pattern = pattern.map(|p| p.id);
        self.page = self
            .page
            .clamp(0, pattern.map(|p| p.length.ceil() - 1).unwrap_or(0));
    }

    fn base(self) -> u8 {
        ((self.octave + 1) * 12) as u8
    }

    fn steps(self, meter: Meter) -> i64 {
        i64::from(meter.beats) * i64::from(self.division) / i64::from(meter.denominator)
    }

    fn page_start(self) -> Time {
        Time::bars(self.page)
    }

    fn page_end(self) -> Time {
        Time::bars(self.page + 1)
    }

    fn fraction(self, at: Time) -> f64 {
        (at.clamp(self.page_start(), self.page_end()) - self.page_start()).as_f64()
    }

    fn visible(self, n: &diva_domain::Note) -> bool {
        (self.base()..self.base() + 12).contains(&n.pitch)
            && n.start < self.page_end()
            && n.end() > self.page_start()
    }
}

fn starting_octave(pattern: &Pattern) -> Option<i8> {
    let mut counts = [0usize; 11];
    for note in &pattern.notes {
        counts[(note.pitch / 12) as usize] += 1;
    }
    counts
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .max_by_key(|(i, count)| (**count, usize::MAX - i.abs_diff(5)))
        .map(|(i, _)| i as i8 - 1)
}

impl Workspace {
    pub fn roll(&self, id: Id) -> Roll {
        if let Some((osc, roll)) = self.piano.velocity_edit
            && id == osc
        {
            return roll;
        }
        if let Some(edit) = self.piano.note_edit.as_ref().filter(|e| e.oscillator == id) {
            return edit.roll;
        }
        let mut view = self.piano.views.get(&id).copied().unwrap_or_default();
        view.normalize(self.project(), id, self.transport.cursor);
        if !view.manual_octave
            && view
                .pattern
                .and_then(|id| self.project().pattern(id))
                .is_some_and(|p| p.notes.is_empty())
            && let Some(octave) = self.starting_octave_for(id)
        {
            view.octave = octave;
        }
        view
    }

    fn change_roll(&mut self, id: Id, edit: impl FnOnce(&mut Roll)) {
        let mut view = self.roll(id);
        edit(&mut view);
        self.piano.views.insert(id, view);
    }
}
