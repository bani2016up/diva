//! Correct selected gates against a musical division without touching either snap setting.
use super::note_preview::{NoteTool, choice, percentage};
use crate::{Workspace, ui::*};
use diva_domain::{Division, Error, Id, Meter, Note, Time};
use rune::{El, Tx, el};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Boundaries {
    Starts,
    Ends,
    Both,
}

#[derive(Clone, Copy)]
pub(super) struct Quantize {
    grid: Division,
    boundaries: Boundaries,
    strength: u8,
}

impl Quantize {
    pub(super) fn transform(
        self,
        source: &[Note],
        meter: Meter,
        length: Time,
    ) -> Result<Vec<Note>, Error> {
        let snap = |at| self.grid.quantize(at, meter, self.strength);
        source
            .iter()
            .map(|note| {
                let mut next = note.clone();
                if self.boundaries != Boundaries::Ends {
                    next.start = snap(note.start)?;
                }
                if self.boundaries != Boundaries::Starts {
                    next.duration = snap(note.end())?.checked_sub(next.start)?;
                }
                if next.duration <= Time::ZERO {
                    return Err(Error::Invalid(
                        "A note would end too early. Try less strength or a finer grid.",
                    ));
                }
                if next.start.checked_add(next.duration)? > length {
                    return Err(Error::Invalid(
                        "A note would pass the pattern end. Try a finer grid.",
                    ));
                }
                Ok(next)
            })
            .collect()
    }

    pub(super) fn hint(self) -> &'static str {
        match self.boundaries {
            Boundaries::Starts => "Move starts and keep each note’s duration.",
            Boundaries::Ends => "Move ends and keep each note’s start.",
            Boundaries::Both => "Move each start and end to its own nearest grid line.",
        }
    }

    pub(super) fn controls(self) -> El {
        let mut controls = el()
            .size(472., 96.)
            .child(label("Grid").absolute(0., 6.))
            .child(label("Move").absolute(0., 40.))
            .child(label("Strength").absolute(0., 74.));
        for (i, (den, name)) in [
            (8, "1/8"),
            (12, "1/8T"),
            (16, "1/16"),
            (24, "1/16T"),
            (32, "1/32"),
            (48, "1/32T"),
        ]
        .into_iter()
        .enumerate()
        {
            let grid = Division::try_from([1, den]).expect("registered note division");
            let title = name.replace('T', " triplet");
            controls = controls.child(
                choice(format!("quantize-grid-{den}"), name, self.grid == grid)
                    .label(&title)
                    .help(title)
                    .absolute(78. + i as f32 * 66., 0.)
                    .size(64., 28.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        Self { grid, ..self }.preview(s, tx);
                    }),
            );
        }
        for (i, (boundaries, name)) in [
            (Boundaries::Starts, "Starts"),
            (Boundaries::Ends, "Ends"),
            (Boundaries::Both, "Both"),
        ]
        .into_iter()
        .enumerate()
        {
            controls = controls.child(
                choice(
                    format!("quantize-{}", name.to_lowercase()),
                    name,
                    self.boundaries == boundaries,
                )
                .absolute(78. + i as f32 * 132., 34.)
                .size(130., 28.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    Self { boundaries, ..self }.preview(s, tx);
                }),
            );
        }
        controls.child(
            percentage(
                "quantize-strength",
                "Strength",
                self.strength,
                move |s, strength, tx| {
                    Self { strength, ..self }.preview(s, tx);
                },
            )
            .absolute(78., 68.),
        )
    }

    fn preview(self, s: &mut Workspace, tx: &mut Tx) {
        s.change_note_preview(tx, |tool| *tool = NoteTool::Quantize(self));
    }
}

impl Workspace {
    pub(super) fn open_quantize(&mut self, osc: Id, pattern: Id, tx: &mut Tx) {
        let roll = self.roll(osc);
        if roll.pattern != Some(pattern) {
            return;
        }
        let Some(p) = self.session.project().pattern(pattern) else {
            return;
        };
        let source = self.piano.selected_notes(osc, p);
        let tool = Quantize {
            grid: Division::try_from([1, roll.division]).expect("registered piano grid"),
            boundaries: Boundaries::Starts,
            strength: 100,
        };
        self.open_note_preview(osc, pattern, source, NoteTool::Quantize(tool), tx);
    }
}
