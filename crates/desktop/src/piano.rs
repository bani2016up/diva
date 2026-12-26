//! Each Oscillator keeps its own view onto a shared, immutable project pattern.

mod activity;
mod catalog;
mod edit;
mod expression;
mod groove;
mod humanize;
mod note_preview;
mod quantize;
mod selection;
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
    note_preview: Option<note_preview::NotePreview>,
    selection: selection::Selection,
    marquee: Option<selection::Marquee>,
    clipboard: Vec<diva_domain::Note>,
    held: Option<(Id, u8)>,
    stem: Option<(Id, Id)>,
    lane_edit: Option<(Id, Roll)>,
}

#[derive(Clone, Copy)]
pub struct Roll {
    pub pattern: Option<Id>,
    pub placement: Option<Id>,
    pub page: i64,
    pub octave: i8,
    manual_octave: bool,
    select_mode: bool,
    division: u8,
    lane: bool,
    expression: Option<diva_domain::ExpressionLane>,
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
            select_mode: false,
            division: 16,
            lane: true,
            expression: None,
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
    // For an active placement, elapsed time is nonnegative. The products
    // of two i64 values and a validated rate of 1/2, 1 or 2 fit in i128.
    let elapsed = (i128::from(time.num()) * i128::from(p.start.den())
        - i128::from(p.start.num()) * i128::from(time.den()))
        * i128::from(p.rate.num());
    let scale = i128::from(time.den()) * i128::from(p.start.den()) * i128::from(p.rate.den());
    let remainder = elapsed.rem_euclid(scale);
    let divisor = i128::from(p.offset.den());
    let offset = i128::from(p.offset.num()).rem_euclid(divisor);
    // Compare the elapsed fraction to the remaining offset fraction.
    // Split the product before multiplication to avoid needing 192 bits.
    let missing = divisor - offset;
    let boundary =
        (scale / divisor) * missing + ((scale % divisor) * missing + divisor - 1) / divisor;
    let carry = i128::from(remainder >= boundary);
    let bars = (i128::from(p.offset.floor()) + elapsed.div_euclid(scale) + carry)
        .clamp(0, i128::from(i64::MAX) - 1);
    // Round only the on-screen position inside that exact page.
    let precision = (i128::from(i64::MAX) / (bars + 1)).min(1_000_000_000);
    let partial = remainder as f64 / scale as f64 + offset as f64 / divisor as f64 - carry as f64;
    let fraction = ((partial * precision as f64) as i128).clamp(0, precision - 1);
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

    fn cursor_cell(self, steps: i64) -> Option<(u8, i64)> {
        // A shorter meter can hide the last column. A cut can empty the pattern
        // and reveal the bank's preferred octave. Keep the same visible row.
        self.cursor
            .map(|(pitch, step)| ((self.base() + pitch % 12).min(127), step.min(steps - 1)))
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
        if let Some(rect) = &self.piano.marquee
            && rect.osc == id
        {
            return rect.roll;
        }
        if let Some((osc, roll)) = self.piano.lane_edit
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
