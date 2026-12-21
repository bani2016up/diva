//! Every project edit enters the same command dispatcher. Camera and playback never enter history.

use crate::Workspace;
use crate::ui::*;
use diva_domain::{Command, LoopRange, Project};
use rune::{El, Tx, el};

impl Workspace {
    pub fn project(&self) -> &Project {
        self.session.project()
    }

    pub fn apply(&mut self, command: Command) -> bool {
        let previous = self.project().loop_range;
        match self.session.execute(command) {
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
        self.notice = None;
        self.selected
            .retain(|id| self.session.project().placement(*id).is_some());
        let project = self.project();
        let cursor = self.transport.cursor.min(project.length);
        let range = project.loop_range;
        if range != previous && range.enabled && !(range.start..range.end).contains(&cursor) {
            self.seek(range.start);
        } else if cursor != self.transport.cursor {
            self.seek(cursor);
        }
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
