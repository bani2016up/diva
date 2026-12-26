//! One transient selection follows a pattern across pages. Only note edits enter history.

use super::{Piano, Roll};
use crate::{Workspace, menu::Menu};
use diva_domain::{Command, Id, Note, Pattern, Project, Time};
use rune::{Drag, Key, KeyEvent, Mods, Phase, Tx};
use std::collections::BTreeSet;

#[derive(Clone, Default)]
pub(super) struct Selection {
    owner: Option<(Id, Id)>,
    ids: BTreeSet<Id>,
}

impl Selection {
    pub(super) fn contains(&self, osc: Id, pattern: Id, note: Id) -> bool {
        self.owner == Some((osc, pattern)) && self.ids.contains(&note)
    }

    pub(super) fn count(&self, osc: Id, pattern: Id) -> usize {
        if self.owner == Some((osc, pattern)) {
            self.ids.len()
        } else {
            0
        }
    }

    pub(super) fn set(&mut self, osc: Id, pattern: Id, notes: impl IntoIterator<Item = Id>) {
        self.owner = Some((osc, pattern));
        self.ids = notes.into_iter().collect();
    }

    pub(super) fn reconcile(&mut self, project: &Project) {
        let Some((osc, id)) = self.owner else { return };
        let Some(pattern) = project.pattern(id).filter(|_| project.node(osc).is_some()) else {
            *self = Self::default();
            return;
        };
        if !self.ids.is_empty() {
            self.ids = pattern
                .notes
                .iter()
                .map(|n| n.id)
                .filter(|id| self.ids.contains(id))
                .collect();
        }
    }
}

impl Piano {
    pub(super) fn selected_notes(&self, osc: Id, pattern: &Pattern) -> Vec<Note> {
        pattern
            .notes
            .iter()
            .filter(|n| self.selection.contains(osc, pattern.id, n.id))
            .cloned()
            .collect()
    }
}

pub(super) struct Marquee {
    pub(super) osc: Id,
    pub(super) roll: Roll,
    pub(super) rect: Option<[f32; 4]>,
    original: Selection,
    previous_roll: Roll,
    toggle: Option<Id>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoteAction {
    SelectAll,
    Clear,
    Cut,
    Copy,
    Paste,
    Duplicate,
    CopyNextBar,
    Delete,
}

impl Workspace {
    pub(super) fn cancel_roll_edit(&mut self, id: Id, previous: Roll, saved: Option<Selection>) {
        // Undo can cancel an active gesture after removing notes from its saved selection.
        if let Some(mut selection) = saved {
            selection.reconcile(self.session.project());
            self.piano.selection = selection;
        }
        // Only restore the tool and cursor. Follow may now be on a different placement.
        if let Some(view) = self.piano.views.get_mut(&id) {
            view.select_mode = previous.select_mode;
            if view.pattern == previous.pattern {
                view.cursor = previous.cursor;
            }
        }
    }

    pub(super) fn start_selection(
        &mut self,
        osc: Id,
        roll: Roll,
        previous_roll: Roll,
        toggle: Option<Id>,
    ) {
        self.piano.marquee = Some(Marquee {
            osc,
            roll,
            previous_roll,
            original: self.piano.selection.clone(),
            rect: None,
            toggle,
        });
    }

    pub(super) fn drag_selection(&mut self, d: &Drag) {
        let Some(mut drag) = self.piano.marquee.take() else {
            return;
        };
        if d.cancelled() {
            self.cancel_roll_edit(drag.osc, drag.previous_roll, Some(drag.original));
            return;
        }
        let roll = drag.roll;
        let Some(pattern) = roll
            .pattern
            .and_then(|pid| self.session.project().pattern(pid))
        else {
            return;
        };
        let current = &mut self.piano.selection;
        if d.press_mods().shift && drag.original.owner == Some((drag.osc, pattern.id)) {
            current.clone_from(&drag.original);
        } else {
            current.set(drag.osc, pattern.id, []);
        }
        if d.dx.hypot(d.dy) < 4. {
            drag.rect = None;
            if let Some(key) = drag.toggle
                && !current.ids.insert(key)
            {
                current.ids.remove(&key);
            }
        } else {
            // A rectangle returning to its origin must not become a Shift-click.
            drag.toggle = None;
            let x = d.x.clamp(0., d.w);
            let y = d.y.clamp(0., d.h);
            let (left, right) = (x.min(d.start_x), x.max(d.start_x));
            let (top, bottom) = (y.min(d.start_y), y.max(d.start_y));
            drag.rect = Some([left, top, (right - left).max(1.), (bottom - top).max(1.)]);
            for note in pattern.notes.iter().filter(|n| roll.visible(n)) {
                let row = f32::from(roll.base() + 11 - note.pitch) * d.h / 12.;
                let start = roll.fraction(note.start) as f32 * d.w;
                let end = roll.fraction(note.end()) as f32 * d.w;
                if row <= bottom && row + d.h / 12. > top && start <= right && end > left {
                    current.ids.insert(note.id);
                }
            }
        }
        if d.phase != Phase::Up {
            self.piano.marquee = Some(drag);
        }
    }

    pub(super) fn toggle_note_tool(&mut self, id: Id, tx: &mut Tx) {
        tx.instant();
        self.change_roll(id, |v| v.select_mode = !v.select_mode);
        self.piano.selection = Selection::default();
        tx.focus(format!("roll-{id}"), false);
    }

    pub(super) fn note_menu(&mut self, id: Id, tx: &mut Tx) {
        let Some(pattern) = self.roll(id).pattern else {
            return;
        };
        let mut menu = Menu::new("Edit notes");
        for (action, key, label) in [
            (NoteAction::SelectAll, "all", "Select all     ⌘A"),
            (NoteAction::Cut, "cut", "Cut     ⌘X"),
            (NoteAction::Copy, "copy", "Copy     ⌘C"),
            (NoteAction::Paste, "paste", "Paste at cursor     ⌘V"),
            (NoteAction::Duplicate, "duplicate", "Duplicate     ⌘D"),
            (
                NoteAction::CopyNextBar,
                "next",
                "Copy one bar later     ⇧⌘D",
            ),
            (NoteAction::Delete, "delete", "Delete     ⌫"),
        ] {
            menu = menu.item(format!("note-action-{key}"), label, false, move |s, tx| {
                if s.roll(id).pattern == Some(pattern) {
                    s.note_action(id, action);
                    tx.focus(format!("roll-{id}"), false);
                }
            });
        }
        if self.piano.selection.count(id, pattern) > 0 {
            menu = menu.item(
                "note-action-quantize",
                "Quantize…",
                false,
                move |s, tx| {
                    s.open_quantize(id, pattern, tx);
                },
            );
            menu = menu.item(
                "note-action-humanize",
                "Humanize…",
                false,
                move |s, tx| {
                    s.open_humanize(id, pattern, tx);
                },
            );
        }
        if self
            .session
            .project()
            .pattern(pattern)
            .is_some_and(|p| !p.notes.is_empty())
        {
            menu = menu.item("note-action-grooves", "Grooves…", false, move |s, tx| {
                s.open_groove_library(id, pattern, tx);
            });
        }
        menu.show(self, tx);
    }

    // The entire focused panel owns its edit shortcuts, even if the current
    // pattern is empty or a menu returned focus to its trigger.
    pub(crate) fn note_shortcut(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(focus) = tx.focused() else {
            return false;
        };
        let Some(id) = self
            .piano
            .views
            .keys()
            .copied()
            .find(|id| tx.focus_within(&format!("piano-{id}")))
        else {
            return false;
        };
        let roll = self.roll(id);
        let selected = roll
            .pattern
            .is_some_and(|pattern| self.piano.selection.count(id, pattern) > 0);
        let dragging = self.pointer_held.get()
            || self.piano.note_edit.is_some()
            || self.piano.marquee.is_some()
            || self.piano.velocity_edit.is_some();
        let blocked = dragging || tx.key_repeat();
        let action = match &event.key {
            Key::Text(s) if event.mods == Mods::NONE && s.eq_ignore_ascii_case("b") => {
                if !blocked && roll.pattern.is_some() {
                    self.toggle_note_tool(id, tx);
                }
                return true;
            }
            Key::Escape if selected && !dragging => NoteAction::Clear,
            Key::Delete | Key::Backspace if event.mods == Mods::NONE => NoteAction::Delete,
            Key::Delete | Key::Backspace => return true,
            Key::Enter if selected && focus.starts_with("roll-") => return true,
            Key::Up | Key::Down | Key::Left | Key::Right
                if selected && !focus.starts_with("stem-") =>
            {
                if !dragging && !event.mods.cmd && !event.mods.ctrl && !event.mods.logo {
                    self.nudge_notes(id, event, roll);
                }
                return true;
            }
            Key::Command(c @ ('a' | 'x' | 'c' | 'v' | 'd')) => {
                // Rune reports both cmd and logo for a native Mac Command key.
                if !event.mods.cmd || event.mods.ctrl || event.mods.alt {
                    return true;
                }
                match (*c, event.mods.shift) {
                    ('a', false) => NoteAction::SelectAll,
                    ('x', false) => NoteAction::Cut,
                    ('c', false) => NoteAction::Copy,
                    ('v', false) => NoteAction::Paste,
                    ('d', false) => NoteAction::Duplicate,
                    ('d', true) => NoteAction::CopyNextBar,
                    _ => return true,
                }
            }
            _ => return false,
        };
        if !blocked {
            let revision = self.session.revision();
            self.note_action(id, action);
            if matches!(
                action,
                NoteAction::Paste | NoteAction::Duplicate | NoteAction::CopyNextBar
            ) && self.session.revision() != revision
            {
                tx.focus(format!("roll-{id}"), false);
            }
        }
        true
    }

    fn note_action(&mut self, id: Id, action: NoteAction) {
        let roll = self.roll(id);
        let Some(pattern) = roll.pattern.and_then(|p| self.session.project().pattern(p)) else {
            return;
        };
        let pid = pattern.id;
        match action {
            NoteAction::Clear => self.piano.selection = Selection::default(),
            NoteAction::SelectAll => {
                self.piano
                    .selection
                    .set(id, pid, pattern.notes.iter().map(|n| n.id));
                self.change_roll(id, |r| r.select_mode = true);
            }
            NoteAction::Cut | NoteAction::Delete => {
                let selected = self.piano.selected_notes(id, pattern);
                if selected.is_empty() {
                    return;
                }
                let ids = selected.iter().map(|n| n.id).collect();
                if self.apply(Command::DeleteNotes(pid, ids)) && action == NoteAction::Cut {
                    self.piano.clipboard = selected;
                }
            }
            NoteAction::Copy => {
                let selected = self.piano.selected_notes(id, pattern);
                if !selected.is_empty() {
                    self.piano.clipboard = selected;
                }
            }
            NoteAction::Paste | NoteAction::Duplicate | NoteAction::CopyNextBar => {
                let selected;
                let source = if action == NoteAction::Paste {
                    &self.piano.clipboard
                } else {
                    selected = self.piano.selected_notes(id, pattern);
                    &selected
                };
                let Some(start) = source.iter().map(|n| n.start).min() else {
                    return;
                };
                let destination = if action == NoteAction::Paste {
                    let steps = roll.steps(self.project().meter);
                    let step = roll.cursor_cell(steps).map_or(0, |(_, step)| step);
                    roll.grid_start(step, steps)
                } else if action == NoteAction::CopyNextBar {
                    start.checked_add(Time::ONE).ok()
                } else {
                    source.iter().map(Note::end).max()
                };
                let Some(notes) = destination.and_then(|to| copy_notes_at(source, start, to))
                else {
                    self.note_bounds_error();
                    return;
                };
                let preferred = if action == NoteAction::Paste {
                    None
                } else {
                    source
                        .iter()
                        .zip(&notes)
                        .find(|(old, _)| roll.visible(old))
                        .map(|(_, n)| n.id)
                };
                let ids: Vec<_> = notes.iter().map(|n| n.id).collect();
                if self.apply(append_notes(pid, notes)) {
                    self.piano.selection.set(id, pid, ids);
                    self.change_roll(id, |r| {
                        r.select_mode = true;
                        r.cursor = None;
                    });
                    self.reveal_selection(id, preferred, false);
                }
            }
        }
    }

    pub(super) fn note_bounds_error(&mut self) {
        self.notice =
            Some("Keep the whole selection inside the pattern and MIDI pitch range.".into());
    }

    fn nudge_notes(&mut self, id: Id, event: &KeyEvent, roll: Roll) {
        let Some(pattern) = roll
            .pattern
            .and_then(|pid| self.session.project().pattern(pid))
        else {
            return;
        };
        let selected = self.piano.selected_notes(id, pattern);
        let sign = if matches!(event.key, Key::Up | Key::Right) {
            1
        } else {
            -1
        };
        let step = Time::new(
            sign,
            roll.steps(self.project().meter) * if event.mods.alt { 16 } else { 1 },
        );
        let (time, pitch, duration) = match event.key {
            Key::Up | Key::Down => (
                Time::ZERO,
                sign as i16 * if event.mods.shift { 12 } else { 1 },
                Time::ZERO,
            ),
            _ if event.mods.shift => (Time::ZERO, 0, step),
            _ => (step, 0, Time::ZERO),
        };
        if let Some(notes) = shift_notes(&selected, time, pitch, duration) {
            let preferred = selected.iter().find(|n| roll.visible(n)).map(|n| n.id);
            if self.apply(Command::EditNotes(pattern.id, notes)) {
                self.reveal_selection(id, preferred, pitch != 0);
            }
        } else {
            self.note_bounds_error();
        }
    }

    pub(super) fn reveal_selection(&mut self, id: Id, preferred: Option<Id>, transposed: bool) {
        if self.status.playing {
            return;
        }
        let mut roll = self.roll(id);
        let Some(pattern) = roll.pattern.and_then(|pid| self.project().pattern(pid)) else {
            return;
        };
        // Preserve the current view if any result is still visible. Otherwise follow
        // the previously visible note (or its copy) across both bars and octaves.
        let Some(note) = pattern
            .notes
            .iter()
            .filter(|n| self.piano.selection.contains(id, pattern.id, n.id))
            .min_by_key(|n| (!roll.visible(n), Some(n.id) != preferred, n.start, n.pitch))
        else {
            return;
        };
        let octave = (note.pitch / 12) as i8 - 1;
        if transposed || roll.octave != octave {
            roll.octave = octave;
            roll.manual_octave = true;
            roll.cursor = roll.cursor.map(|(_, step)| (note.pitch, step));
        }
        if !roll.visible(note) {
            roll.page = note.start.floor();
        }
        self.piano.views.insert(id, roll);
    }
}

pub(super) fn append_notes(pattern: Id, notes: Vec<Note>) -> Command {
    Command::Compound(
        notes
            .into_iter()
            .map(|n| Command::AddNote(pattern, n))
            .collect(),
    )
}

fn copy_notes_at(notes: &[Note], start: Time, destination: Time) -> Option<Vec<Note>> {
    notes
        .iter()
        .map(|note| {
            Some(Note {
                id: Id::new(),
                start: note.start.checked_rebase(start, destination).ok()?,
                ..note.clone()
            })
        })
        .collect()
}

pub(super) fn shift_notes(
    notes: &[Note],
    time: Time,
    pitch: i16,
    duration: Time,
) -> Option<Vec<Note>> {
    notes
        .iter()
        .map(|note| {
            let pitch = i16::from(note.pitch).checked_add(pitch)?;
            if !(0..=127).contains(&pitch) {
                return None;
            }
            Some(Note {
                pitch: pitch as u8,
                start: note.start.checked_add(time).ok()?,
                duration: note.duration.checked_add(duration).ok()?,
                ..note.clone()
            })
        })
        .collect()
}
