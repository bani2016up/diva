//! Every project edit enters the same command dispatcher. Camera and playback never enter history.

use crate::Workspace;
use crate::ui::*;
use diva_domain::{Command, LoopRange, Project};
use rune::{El, Tx, el};

fn live_edit(command: &Command) -> bool {
    match command {
        Command::Compound(commands) => commands.iter().all(live_edit),
        Command::SetValue(..)
        | Command::SetDivision(..)
        | Command::SetPoint(..)
        | Command::InsertPoint(..)
        | Command::MovePoint(..)
        | Command::BendSegment(..)
        | Command::SetExpressionPoint(..)
        | Command::AddBand(..) => true,
        _ => false,
    }
}

impl Workspace {
    pub fn project(&self) -> &Project {
        self.preview
            .as_ref()
            .map(|p| p.project())
            .unwrap_or_else(|| self.session.project())
    }

    pub fn apply(&mut self, command: Command) -> bool {
        self.preview = None;
        match self.session.prepare(command) {
            Ok(prepared) => self.commit(prepared),
            Err(error) => {
                self.notice = Some(error.to_string());
                false
            }
        }
    }

    pub fn gesture(&mut self, command: Command, d: &rune::Drag) -> bool {
        let live = live_edit(&command);
        self.preview = None;
        if d.cancelled() {
            if live {
                self.refresh_audio();
            }
            return false;
        }
        if d.phase == rune::Phase::Up {
            let committed = self.apply(command);
            if live && !committed {
                self.refresh_audio();
            }
            return committed;
        }
        self.preview = self
            .session
            .prepare(command)
            .ok()
            .filter(|candidate| !live || self.schedule_error(candidate.snapshot()).is_none());
        if live {
            self.refresh_audio();
        }
        false
    }

    pub(crate) fn commit(&mut self, prepared: diva_domain::Prepared) -> bool {
        let previous = self.session.project().loop_range;
        // A project opened with an incompatible schedule can require several repairs.
        // Never replace a playable score with one the current device cannot accept.
        if let Some(message) = self.schedule_error(prepared.snapshot())
            && self.schedule_error(self.session.snapshot()).is_none()
        {
            self.notice = Some(message);
            return false;
        }
        match self.session.commit(prepared) {
            Ok(changed) => {
                if changed {
                    self.after_revision(previous);
                }
                changed
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                false
            }
        }
    }

    pub fn history(&mut self, redo: bool) {
        self.preview = None;
        let previous = self.project().loop_range;
        let changed = if redo {
            self.session.redo()
        } else {
            self.session.undo()
        };
        if changed {
            self.after_revision(previous);
        }
    }

    fn after_revision(&mut self, previous: LoopRange) {
        self.clear_passage();
        self.cancel_write();
        self.notice = None;
        self.piano
            .reconcile(self.session.project(), self.transport.cursor);
        self.refresh_midi_preview();
        self.comparisons.reconcile(self.session.project());
        self.reconcile_eq();
        self.samplers
            .retain(|id, _| self.session.project().node(*id).is_some());
        self.effect_pages
            .retain(|id, _| self.session.project().node(*id).is_some());
        self.clean_members();
        self.clean_routes();
        self.file_changed();
        self.selected
            .retain(|id| self.session.project().placement_window(*id).is_some());
        let project = self.project();
        let cursor = self.transport.cursor.min(project.length);
        let range = project.loop_range;
        if range != previous && range.enabled && !(range.start..range.end).contains(&cursor) {
            self.seek_cursor(range.start);
        } else if cursor != self.transport.cursor {
            self.seek_cursor(cursor);
        }
    }

    pub(crate) fn refresh_midi_preview(&mut self) {
        self.scheduled = match diva_engine::midi_preview_with_restarts(self.project()) {
            Ok(preview) => preview,
            Err(error) => {
                self.notice = Some(error.to_string());
                Default::default()
            }
        };
    }

    pub fn history_controls(&self, mut bar: El) -> El {
        for (redo, id, hint, icon, x, enabled) in [
            (
                false,
                "undo",
                "Undo (⌘Z)",
                UNDO,
                72.,
                self.session.can_undo(),
            ),
            (
                true,
                "redo",
                "Redo (⇧⌘Z)",
                REDO,
                112.,
                self.session.can_redo(),
            ),
        ] {
            bar = bar.child(
                tool(id, hint, icon, false)
                    .absolute(x, 6.)
                    .opacity(if enabled { 1. } else { 0.4 })
                    .disabled(!enabled)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.history(redo);
                    }),
            );
        }
        if self.session.is_dirty() {
            bar = bar.child(
                el().key("dirty")
                    .label("Unsaved changes")
                    .absolute(62., 18.)
                    .size(5., 5.)
                    .radius(2.5)
                    .fill(rgb(ACCENT)),
            );
        }
        bar
    }
}
