use super::{
    Roll,
    selection::{Selection, append_notes, shift_notes},
};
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
    copy: bool,
    phrase: Vec<Note>,
    dragged: bool,
    previous: Option<Selection>,
    previous_roll: Roll,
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
    fn command(&self, d: &Drag, length: Time) -> Option<Command> {
        let mut n = self.note.clone();
        let displacement = f64::from((d.x - d.start_x) / d.w);
        let delta = Time::new(
            (displacement * self.steps as f64).round() as i64,
            self.steps,
        );
        let step = Time::new(1, self.steps);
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
    fn note_at<'a>(self, pattern: &'a Pattern, pitch: u8, d: &Drag) -> Option<(&'a Note, Mode)> {
        // Compare page-local fractions so even extremely late pages retain sub-bar hit precision.
        let time = f64::from(d.start_x / d.w);
        let note = pattern.notes.iter().find(|n| {
            n.pitch == pitch
                && self.visible(n)
                && self.fraction(n.start) <= time
                && time < self.fraction(n.end())
        })?;
        let end_gap = (self.fraction(note.end()) - time) * f64::from(d.w);
        let edge = end_gap <= 6_f64.min(note.duration.as_f64() * f64::from(d.w) * 0.35)
            && note.end() <= self.page_end();
        Some((note, if edge { Mode::Resize } else { Mode::Move }))
    }

    fn pitch_at(self, d: &Drag) -> Option<u8> {
        let row = (d.start_y / d.h * 12.).floor().clamp(0., 11.) as u8;
        let pitch = self.base() + 11 - row;
        (pitch <= 127).then_some(pitch)
    }

    pub(super) fn grid_start(self, step: i64, steps: i64) -> Option<Time> {
        self.page_start().checked_add(Time::new(step, steps)).ok()
    }

    fn step_at(self, d: &Drag, steps: i64) -> i64 {
        ((f64::from(d.start_x / d.w) * steps as f64).floor() as i64).clamp(0, steps - 1)
    }
}

impl Workspace {
    fn start_note_drag(&mut self, id: Id, d: &Drag, tx: &mut Tx) {
        let previous_roll = self.roll(id);
        let mut roll = previous_roll;
        let steps = roll.steps(self.project().meter);
        let Some(pattern) = roll
            .pattern
            .and_then(|key| self.session.project().pattern(key))
        else {
            return;
        };
        let pitch = roll.pitch_at(d);
        roll.select_mode |= d.press_mods().shift;
        if pitch.is_none() && !roll.select_mode {
            return;
        }
        let step = roll.step_at(d, steps);
        let hit = pitch.and_then(|key| roll.note_at(pattern, key, d));
        // In Select the last four rows above G9 are still valid paste columns.
        roll.cursor = Some((pitch.unwrap_or(127), step));
        tx.focus(format!("roll-{id}"), false);

        // A rectangle can begin anywhere on the page, even past the final writable cell.
        if d.press_mods().shift || (roll.select_mode && hit.is_none()) {
            self.piano.views.insert(id, roll);
            self.start_selection(id, roll, previous_roll, hit.map(|(n, _)| n.id));
            self.drag_selection(d);
            return;
        }

        let Some(pitch) = pitch else { return };
        let mut phrase = Vec::new();
        let mut previous = None;
        let (mut note, mode) = if let Some((note, mode)) = hit {
            if roll.select_mode {
                if !self.piano.selection.contains(id, pattern.id, note.id) {
                    previous = Some(self.piano.selection.clone());
                    self.piano.selection.set(id, pattern.id, [note.id]);
                }
                phrase = self.piano.selected_notes(id, pattern);
            } else if d.press_mods().alt {
                // In Draw only a committed copy becomes a selection.
                phrase.push(note.clone());
            }
            (note.clone(), mode)
        } else {
            let Some(start) = roll.grid_start(step, steps).filter(|&t| t < pattern.length) else {
                return;
            };
            // A tentative gate can overflow even when the final drag fits. Validate
            // each preview and the release separately without publishing this draft.
            (
                Note::new(pitch, start, Time::new(1, steps), 100),
                Mode::Draw,
            )
        };
        let copy = d.press_mods().alt && matches!(mode, Mode::Move);
        if copy {
            // Reserve stable IDs once for the previews and the final command.
            for target in &mut phrase {
                let key = Id::new();
                if target.id == note.id {
                    note.id = key;
                }
                target.id = key;
            }
        }
        self.piano.views.insert(id, roll);
        self.piano.note_edit = Some(NoteEdit {
            oscillator: id,
            roll,
            pattern: pattern.id,
            note,
            steps,
            mode,
            copy,
            phrase,
            dragged: false,
            previous,
            previous_roll,
        });
    }

    fn drag_phrase(&mut self, edit: &mut NoteEdit, d: &Drag) {
        let id = edit.oscillator;
        let steps = edit.steps * if d.press_mods().cmd { 16 } else { 1 };
        let delta = Time::new(
            (f64::from((d.x - d.start_x) / d.w) * steps as f64).round() as i64,
            steps,
        );
        let (time, pitch, duration) = if matches!(edit.mode, Mode::Resize) {
            (Time::ZERO, 0, delta)
        } else {
            (
                delta,
                (12. * (d.start_y - d.y) / d.h).round() as i16,
                Time::ZERO,
            )
        };
        // Fine movements can be smaller than click slop. Returning to the press
        // clears the preview without turning an earlier drag into a click.
        let changed = delta != Time::ZERO || pitch != 0;
        edit.dragged |= changed || d.dx.hypot(d.dy) >= 4.;
        if !changed {
            self.preview = None;
            if !edit.dragged && !edit.copy && edit.roll.select_mode && d.phase == Phase::Up {
                self.piano.selection.set(id, edit.pattern, [edit.note.id]);
                return;
            }
        } else if let Some(notes) = shift_notes(&edit.phrase, time, pitch, duration) {
            let command = if edit.copy {
                append_notes(edit.pattern, notes)
            } else {
                Command::EditNotes(edit.pattern, notes)
            };
            if self.gesture(command, d) {
                if edit.copy {
                    self.piano
                        .selection
                        .set(id, edit.pattern, edit.phrase.iter().map(|n| n.id));
                    self.change_roll(id, |r| r.select_mode = true);
                }
                self.reveal_selection(id, Some(edit.note.id), pitch != 0);
                return;
            }
        } else {
            self.preview = None;
            if d.phase == Phase::Up {
                self.note_bounds_error();
            }
        }
        if d.phase == Phase::Up {
            self.cancel_roll_edit(id, edit.previous_roll, edit.previous.take());
        }
    }

    pub(super) fn note_drag(&mut self, id: Id, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.phase == Phase::Down {
            self.start_note_drag(id, d, tx);
            return;
        }
        if self.piano.marquee.is_some() {
            self.drag_selection(d);
            return;
        }
        let Some(mut edit) = self.piano.note_edit.take() else {
            return;
        };
        if d.cancelled() {
            self.preview = None;
            self.cancel_roll_edit(id, edit.previous_roll, edit.previous);
            return;
        }
        if edit.phrase.is_empty() {
            self.drag_single_note(&mut edit, d);
        } else {
            self.drag_phrase(&mut edit, d);
        }
        if d.phase != Phase::Up {
            self.piano.note_edit = Some(edit);
        }
    }

    fn drag_single_note(&mut self, edit: &mut NoteEdit, d: &Drag) {
        let Some(pattern) = self.session.project().pattern(edit.pattern) else {
            return;
        };
        let moved = d.dx.hypot(d.dy) >= 4.;
        edit.dragged |= moved;
        let command = if moved || matches!(edit.mode, Mode::Draw) {
            edit.command(d, pattern.length)
        } else {
            (!edit.dragged).then_some(Command::DeleteNote(edit.pattern, edit.note.id))
        };
        let Some(command) = command else {
            self.preview = None;
            return;
        };
        let entry = match &command {
            Command::AddNote(_, note) if edit.roll.audition => Some((note.pitch, note.velocity)),
            _ => None,
        };
        if self.gesture(command, d)
            && let Some((pitch, velocity)) = entry
        {
            self.audition(edit.oscillator, pitch, velocity);
        }
    }

    pub(super) fn grid_key(&mut self, id: Id, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.pointer_held.get()
            && matches!(
                event.key,
                Key::Up | Key::Down | Key::Left | Key::Right | Key::Enter
            )
        {
            return true;
        }
        let roll = self.roll(id);
        let Some(pattern) = roll.pattern.and_then(|key| self.project().pattern(key)) else {
            return false;
        };
        let steps = roll.steps(self.project().meter);
        let (pitch, step) = roll
            .cursor_cell(steps)
            .unwrap_or(((roll.base() + 11).min(127), 0));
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
