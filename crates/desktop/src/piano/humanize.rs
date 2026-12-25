//! One variation per preview. Only accepted note positions and velocities enter the project.
use super::note_preview::{NoteTool, choice, percentage};
use crate::{Workspace, ui::*};
use diva_domain::{Error, Id, Meter, Note, Pattern, Time};
use rune::{El, Tx, el};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy)]
pub(super) struct Humanize {
    timing: u8,
    velocity: u8,
    together: bool,
    variation: u64,
}

// Stable during comparison and slider edits. The audio thread never draws random numbers.
fn variation(key: impl Hash, limit: u64) -> i64 {
    let mut draw = DefaultHasher::new();
    key.hash(&mut draw);
    let bits = draw.finish();
    let magnitude = 1 + ((bits >> 1) % limit) as i64;
    if bits & 1 == 0 { magnitude } else { -magnitude }
}

#[derive(Clone, Copy)]
struct Room {
    early: Time,
    late: Time,
}

impl Humanize {
    fn group(self, note: &Note) -> (Time, Option<Id>) {
        (note.start, (!self.together).then_some(note.id))
    }

    pub(super) fn transform(
        self,
        source: &[Note],
        meter: Meter,
        pattern: &Pattern,
    ) -> Result<Vec<Note>, Error> {
        let selected: BTreeSet<_> = source.iter().map(|n| n.id).collect();
        let mut ordered: Vec<_> = pattern.notes.iter().collect();
        ordered.sort_unstable_by_key(|n| (n.pitch, n.start));
        let mut room = BTreeMap::new();
        // Leave the entire gap available next to a fixed note. Two moving neighbors
        // share their gap, so even opposite shifts can never cross on the same key.
        let gap = |distance: Time, neighbor: Id| {
            if selected.contains(&neighbor) {
                distance.checked_mul(Time::new(1, 2))
            } else {
                Ok(distance)
            }
        };
        for (i, &note) in ordered.iter().enumerate() {
            if !selected.contains(&note.id) {
                continue;
            }
            let early = if i > 0 && ordered[i - 1].pitch == note.pitch {
                let previous = ordered[i - 1];
                gap(note.start.checked_sub(previous.end())?, previous.id)?
            } else {
                note.start
            };
            let late = match ordered.get(i + 1) {
                Some(next) if next.pitch == note.pitch => {
                    gap(next.start.checked_sub(note.end())?, next.id)?
                }
                _ => pattern.length.checked_sub(note.end())?,
            };
            let space = room.entry(self.group(note)).or_insert(Room { early, late });
            space.early = space.early.min(early);
            space.late = space.late.min(late);
        }
        source
            .iter()
            .map(|note| {
                let group = self.group(note);
                let space = room[&group];
                // 100% is one thirty-second note, expressed in the current meter.
                let delta = variation((self.variation, group), 1000);
                let shift = Time::checked(
                    delta * i64::from(self.timing) * i64::from(meter.denominator),
                    1000 * 100 * 32 * i64::from(meter.beats),
                )?
                .clamp(Time::ZERO.checked_sub(space.early)?, space.late);
                let mut result = note.clone();
                result.start = note.start.checked_add(shift)?;
                // The session checks end times too. Never pass an overflowing gate to it.
                result.start.checked_add(note.duration)?;
                // Scale a fixed accent. Changing the slider must never redraw the take.
                let accent = variation((self.variation, note.id), 32);
                let strength =
                    accent.signum() * ((accent.abs() * i64::from(self.velocity) + 50) / 100);
                result.velocity = (i64::from(note.velocity) + strength).clamp(1, 127) as u8;
                Ok(result)
            })
            .collect()
    }

    fn preview(self, s: &mut Workspace, tx: &mut Tx) {
        s.change_note_preview(tx, |tool| *tool = NoteTool::Humanize(self));
    }

    pub(super) fn controls(self) -> El {
        let mut panel = el()
            .size(472., 96.)
            .child(label("Timing").absolute(0., 6.))
            .child(label("Velocity").absolute(0., 40.))
            .child(label("Chords").absolute(0., 74.))
            .child(
                percentage(
                    "humanize-timing",
                    "Timing",
                    self.timing,
                    move |s, timing, tx| {
                        Self { timing, ..self }.preview(s, tx);
                    },
                )
                .absolute(78., 0.),
            )
            .child(
                percentage(
                    "humanize-velocity",
                    "Velocity",
                    self.velocity,
                    move |s, velocity, tx| {
                        Self { velocity, ..self }.preview(s, tx);
                    },
                )
                .absolute(78., 34.),
            );
        for (index, (together, key, title)) in [
            (true, "humanize-together", "Together"),
            (false, "humanize-separate", "Separate"),
        ]
        .into_iter()
        .enumerate()
        {
            panel = panel.child(
                choice(key, title, self.together == together)
                    .absolute(78. + index as f32 * 115., 68.)
                    .size(113., 28.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        Self { together, ..self }.preview(s, tx)
                    }),
            );
        }
        panel.child(
            choice("humanize-again", "New variation", false)
                .absolute(326., 68.)
                .size(146., 28.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    Self {
                        variation: self.variation.wrapping_add(1),
                        ..self
                    }
                    .preview(s, tx)
                }),
        )
    }
}

impl Workspace {
    pub(super) fn open_humanize(&mut self, osc: Id, pattern: Id, tx: &mut Tx) {
        if self.roll(osc).pattern != Some(pattern) {
            return;
        }
        let Some(p) = self.session.project().pattern(pattern) else {
            return;
        };
        let source = self.piano.selected_notes(osc, p);
        let tool = Humanize {
            timing: 25,
            velocity: 25,
            together: true,
            variation: 0,
        };
        self.open_note_preview(osc, pattern, source, NoteTool::Humanize(tool), tx);
    }
}
