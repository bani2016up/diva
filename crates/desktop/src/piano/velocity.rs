//! Velocity targets divide each snap column between all onsets there, including simultaneous pitches.

use super::{
    Roll,
    view::{GRID, KEYS, W, pitch_name, tiny},
};
use crate::{Workspace, ui::*};
use diva_domain::{Command, Id, Note, Pattern};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Shape, Tx, canvas, el};
use std::collections::BTreeMap;

const H: f32 = 54.;

impl Workspace {
    pub(super) fn velocity_lane(&self, id: Id, roll: Roll, pattern: &Pattern) -> El {
        let steps = roll.steps(self.project().meter);
        let width = GRID / steps as f32;
        let tint = tint(self.project().branch_color(id));
        let mut grid = Shape::new().rect([0., 0., W, 1.], rgb(0x494b52));
        for n in 0..steps {
            grid = grid.rect([KEYS + width * n as f32, 1., 1., H - 1.], rgb(RAISED));
        }
        let mut lane = el()
            .key(format!("velocity-lane-{id}"))
            .absolute(0., 254.)
            .size(W, H)
            .child(canvas(grid).absolute(0., 0.).size(W, H))
            .child(tiny("Velocity").absolute(6., 20.).color(rgb(MUTED)));
        let mut slots: BTreeMap<i64, Vec<&Note>> = BTreeMap::new();
        for n in pattern
            .notes
            .iter()
            .filter(|n| roll.visible(n) && n.start >= roll.page_start())
        {
            let slot = ((n.start - roll.page_start()).as_f64() * steps as f64).floor() as i64;
            slots.entry(slot).or_default().push(n);
        }
        let pattern_id = pattern.id;
        let order: Vec<_> = slots.values().flatten().map(|n| n.id).collect();
        let mut index: usize = 0;
        for (slot, notes) in slots {
            let sw = (width / notes.len() as f32).min(20.);
            let left = KEYS + slot as f32 * width + (width - sw * notes.len() as f32) / 2.;
            for (voice, n) in notes.iter().enumerate() {
                let prev = index.checked_sub(1).map(|pos| order[pos]);
                let next = order.get(index + 1).copied();
                index += 1;
                let note = n.id;
                let label = format!("{} · Velocity {}", pitch_name(n.pitch), n.velocity);
                let top = H - 4. - (H - 10.) * f32::from(n.velocity) / 127.;
                let head = (sw - 1.).clamp(2., 6.);
                let selected = self.piano.stem == Some((id, note));
                let ink = if self.piano.selection.contains(id, pattern_id, note) {
                    rgb(ACCENT)
                } else if selected {
                    rgb(TEXT)
                } else {
                    tint
                };
                let mut stem = el()
                    .key(format!("stem-{id}-{note}"))
                    .role("slider")
                    .label(&label)
                    .help(label)
                    .absolute(left + voice as f32 * sw, 1.)
                    .size(sw, H - 1.)
                    .cursor(Cursor::ResizeNs)
                    .focusable(true)
                    .focus_return(format!("roll-{id}"))
                    .hover(tint.alpha(0.18))
                    .focus_border(tint.alpha(0.6))
                    .child(
                        el().absolute(sw / 2. - 0.8, top)
                            .size(1.6, H - top - 1.)
                            .fill(ink),
                    )
                    .child(
                        el().absolute((sw - head) / 2., top - head / 2.)
                            .size(head, head)
                            .radius(head / 2.)
                            .fill(ink),
                    )
                    .on_focus_change(move |s: &mut Workspace, focused, _| {
                        if focused {
                            s.piano.stem = Some((id, note));
                        } else if s.piano.stem == Some((id, note)) {
                            s.piano.stem = None;
                        }
                    })
                    .on_drag(move |s: &mut Workspace, d, tx| {
                        s.velocity_drag(id, pattern_id, note, d, tx)
                    })
                    .on_key(move |s: &mut Workspace, event, tx| {
                        s.velocity_key(id, pattern_id, note, [prev, next], event, tx)
                    });
                if selected {
                    stem = stem.fill(tint.alpha(0.2));
                }
                lane = lane.child(stem);
            }
        }
        lane
    }

    fn set_velocity(
        &self,
        osc: Id,
        pattern: Id,
        note: Id,
        change: impl FnOnce(u8) -> u8,
    ) -> Option<Command> {
        let source = self.session.project().pattern(pattern)?;
        let mut updated = source.notes.iter().find(|n| n.id == note)?.clone();
        let value = change(updated.velocity).clamp(1, 127);
        if self.piano.selection.contains(osc, pattern, note)
            && self.piano.selection.count(osc, pattern) > 1
        {
            let mut selected = self.piano.selected_notes(osc, source);
            let min = selected.iter().map(|n| n.velocity).min()?;
            let max = selected.iter().map(|n| n.velocity).max()?;
            // Clamp the common delta once to keep all velocity differences intact.
            let delta = (i16::from(value) - i16::from(updated.velocity))
                .clamp(1 - i16::from(min), 127 - i16::from(max));
            for n in &mut selected {
                n.velocity = (i16::from(n.velocity) + delta) as u8;
            }
            return Some(Command::EditNotes(pattern, selected));
        }
        updated.velocity = value;
        Some(Command::EditNote(pattern, updated))
    }

    fn velocity_drag(&mut self, id: Id, pattern: Id, note: Id, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.phase == Phase::Down {
            tx.focus(format!("stem-{id}-{note}"), false);
            self.piano.velocity_edit = Some((id, self.roll(id)));
        }
        let value = ((H - 4. - d.y) * 127. / (H - 10.)).round() as u8;
        if let Some(command) = self.set_velocity(id, pattern, note, |_| value) {
            self.gesture(command, d);
        }
        if d.phase == Phase::Up {
            self.piano.velocity_edit = None;
        }
    }

    fn velocity_key(
        &mut self,
        id: Id,
        pattern: Id,
        note: Id,
        neighbors: [Option<Id>; 2],
        event: &KeyEvent,
        tx: &mut Tx,
    ) -> bool {
        tx.instant();
        if self.pointer_held.get()
            && matches!(event.key, Key::Up | Key::Down | Key::Left | Key::Right)
        {
            return true;
        }
        match event.key {
            Key::Left | Key::Right => {
                if let Some(next) = neighbors[usize::from(event.key == Key::Right)] {
                    tx.focus(format!("stem-{id}-{next}"), true);
                }
            }
            Key::Up | Key::Down => {
                if let Some(command) = self.set_velocity(id, pattern, note, |v| {
                    if event.key == Key::Up { v + 1 } else { v - 1 }
                }) {
                    self.apply(command);
                }
            }
            _ => return false,
        }
        true
    }
}
