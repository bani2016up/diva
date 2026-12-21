use super::Roll;
use crate::Workspace;
use diva_domain::{Command, Id, Note, Pattern, Time};
use rune::{Drag, Key, KeyEvent, Phase, Tx};

#[derive(Clone, Copy)]
enum Mode {
    Draw,
    Move,
    Resize,
}

pub(super) struct NoteEdit {
    pub oscillator: Id,
    pub roll: Roll,
    pattern: Id,
    note: Note,
    steps: i64,
    mode: Mode,
}

/// Clip only the final grid cell. A long source minus a fractional onset
/// can overflow even when the complete next step fits exactly.
fn grid_gate(start: Time, wanted: Time, end: Time) -> Option<Time> {
    if start >= end {
        return None;
    }
    if start.checked_add(wanted).is_ok_and(|at| at <= end) {
        return Some(wanted);
    }
    end.checked_sub(start)
        .ok()
        .filter(|&remaining| remaining <= wanted)
}

impl NoteEdit {
    fn start(oscillator: Id, roll: Roll, pattern: &Pattern, steps: i64, d: &Drag) -> Option<Self> {
        let pitch = roll.pitch_at(d)?;
        // Compare page-local fractions so even extremely late pages retain
        // sub-bar hit precision.
        let time = f64::from(d.start_x / d.w);
        let existing = pattern.notes.iter().find(|n| {
            n.pitch == pitch
                && roll.visible(n)
                && roll.fraction(n.start) <= time
                && time < roll.fraction(n.end())
        });
        let (mode, note) = if let Some(n) = existing {
            let end_gap = (roll.fraction(n.end()) - time) * f64::from(d.w);
            let edge = end_gap <= 6_f64.min(n.duration.as_f64() * f64::from(d.w) * 0.35)
                && n.end() <= roll.page_end();
            (if edge { Mode::Resize } else { Mode::Move }, n.clone())
        } else {
            let step = roll.step_at(d, steps);
            let start = roll.grid_start(step, steps)?;
            if start >= pattern.length {
                return None;
            }
            // The very first tentative gate can overflow even when the final
            // drag spans an exact number of cells. Validate every preview and
            // the release separately, without publishing this draft.
            (
                Mode::Draw,
                Note::new(pitch, start, Time::new(1, steps), 100),
            )
        };
        Some(Self {
            oscillator,
            roll,
            pattern: pattern.id,
            note,
            steps,
            mode,
        })
    }

    fn command(&self, d: &Drag, length: Time) -> Option<Command> {
        let mut n = self.note.clone();
        let displacement = f64::from((d.x - d.start_x) / d.w);
        let delta = Time::new(
            (displacement * self.steps as f64).round() as i64,
            self.steps,
        );
        let step = Time::new(1, self.steps);
        if d.dx.hypot(d.dy) < 4. && !matches!(self.mode, Mode::Draw) {
            return Some(Command::DeleteNote(self.pattern, n.id));
        }
        match self.mode {
            Mode::Draw | Mode::Resize => {
                let wanted = n.duration.checked_add(delta).ok()?;
                // Extending the containing pattern may reveal space after
                // a previously clipped gate. Shrinking it must never add time.
                n.duration = grid_gate(n.start, wanted.max(step.min(n.duration)), length)?;
            }
            Mode::Move => {
                let bar = Time::bars(n.start.floor());
                // Keep ties exact in meters such as 11/8. A single bar
                // times the grid resolution fits comfortably in i128.
                let fraction = n.start - bar;
                let denominator = i128::from(fraction.den());
                let scaled = i128::from(fraction.num()) * i128::from(self.steps);
                let cell = ((2 * scaled + denominator) / (2 * denominator)) as i64;
                // An extension can make the very last legal onset too large
                // to represent even though this note still fits at its target.
                let snapped = Time::new(cell, self.steps)
                    .checked_add(delta)
                    .and_then(|offset| bar.checked_add(offset))
                    .ok()?;
                let start = snapped.max(Time::ZERO);
                // Apply the original clamp if possible. The command validates
                // the actual note end and rejects unrepresentable edits atomically.
                n.start = length
                    .checked_sub(n.duration)
                    .map_or(start, |limit| start.min(limit));
                let pitch_shift = 12. * (d.y - d.start_y) / d.h;
                n.pitch = (f32::from(n.pitch) - pitch_shift.round()).clamp(0., 127.) as u8;
            }
        }
        Some(if matches!(self.mode, Mode::Draw) {
            Command::AddNote(self.pattern, n)
        } else {
            Command::EditNote(self.pattern, n)
        })
    }
}

impl Roll {
    fn pitch_at(self, d: &Drag) -> Option<u8> {
        let row = (d.start_y / d.h * 12.).floor().clamp(0., 11.) as u8;
        let pitch = self.base() + 11 - row;
        (pitch <= 127).then_some(pitch)
    }

    fn grid_start(self, step: i64, steps: i64) -> Option<Time> {
        self.page_start().checked_add(Time::new(step, steps)).ok()
    }

    fn step_at(self, d: &Drag, steps: i64) -> i64 {
        ((f64::from(d.start_x / d.w) * steps as f64).floor() as i64).clamp(0, steps - 1)
    }
}

impl Workspace {
    pub(super) fn note_drag(&mut self, id: Id, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.phase == Phase::Down {
            let roll = self.roll(id);
            let steps = roll.steps(self.project().meter);
            let Some(pattern) = roll.pattern.and_then(|key| self.project().pattern(key)) else {
                return;
            };
            let Some(edit) = NoteEdit::start(id, roll, pattern, steps, d) else {
                return;
            };
            tx.focus(format!("roll-{id}"), false);
            self.change_roll(id, |v| {
                v.cursor = Some((edit.note.pitch, roll.step_at(d, steps)))
            });
            self.piano.note_edit = Some(edit);
            return;
        }
        if d.cancelled() {
            self.preview = None;
            self.piano.note_edit = None;
            return;
        }
        let Some(edit) = self.piano.note_edit.as_ref() else {
            return;
        };
        let Some(pattern) = self.session.project().pattern(edit.pattern) else {
            return;
        };
        let command = edit.command(d, pattern.length);
        let audition = edit.roll.audition;
        if d.phase == Phase::Up {
            self.piano.note_edit = None;
        }
        let Some(command) = command else {
            self.preview = None;
            return;
        };
        let entry = match &command {
            Command::AddNote(_, note) if audition => Some((note.pitch, note.velocity)),
            _ => None,
        };
        if self.gesture(command, d)
            && let Some((pitch, velocity)) = entry
        {
            self.audition(id, pitch, velocity);
        }
    }

    pub(super) fn grid_key(&mut self, id: Id, event: &KeyEvent, tx: &mut Tx) -> bool {
        let roll = self.roll(id);
        let Some(pattern) = roll.pattern.and_then(|key| self.project().pattern(key)) else {
            return false;
        };
        let steps = roll.steps(self.project().meter);
        let (pitch, step) = roll.cursor.unwrap_or(((roll.base() + 11).min(127), 0));
        let step = step.min(steps - 1);
        let start = roll.grid_start(step, steps);
        let duration = Time::new(1, steps);
        let onset = pattern
            .notes
            .iter()
            .find(|n| n.pitch == pitch && Some(n.start) == start);
        tx.instant();
        match event.key {
            Key::Enter => {
                let Some(start) = start else {
                    return true;
                };
                let edit = match onset {
                    Some(n) => Command::DeleteNote(pattern.id, n.id),
                    None => {
                        let Some(gate) = grid_gate(start, duration, pattern.length) else {
                            return true;
                        };
                        Command::AddNote(pattern.id, Note::new(pitch, start, gate, 100))
                    }
                };
                let audition = roll.audition && onset.is_none();
                if self.apply(edit) && audition {
                    self.audition(id, pitch, 100);
                }
            }
            Key::Left | Key::Right if event.mods.shift => {
                if let Some(original) = onset {
                    let mut note = original.clone();
                    let delta = if event.key == Key::Left {
                        Time::ZERO - duration
                    } else {
                        duration
                    };
                    if let Ok(wanted) = note.duration.checked_add(delta)
                        && let Some(gate) = grid_gate(
                            note.start,
                            wanted.max(duration.min(note.duration)),
                            pattern.length,
                        )
                    {
                        note.duration = gate;
                        self.apply(Command::EditNote(pattern.id, note));
                    }
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let next = match event.key {
                    Key::Left => (pitch, (step - 1).max(0)),
                    Key::Right => (pitch, (step + 1).min(steps - 1)),
                    Key::Up => ((pitch + 1).min(127).min(roll.base() + 11), step),
                    _ => (pitch.saturating_sub(1).max(roll.base()), step),
                };
                self.change_roll(id, |v| v.cursor = Some(next));
            }
            _ => return false,
        }
        true
    }
}
