//! Every visible copy of a project control reads and writes the same target.

use crate::{Workspace, ui::*};
use diva_domain::{Command, Id, Param, Target};
use rune::{El, Tx};

impl Workspace {
    pub fn value(&self, target: Target) -> f64 {
        self.project()
            .value(target, self.transport.cursor)
            .unwrap_or_default()
    }

    pub fn toggle(&mut self, target: Target) {
        self.apply(Command::SetValue(
            target,
            if self.value(target) > 0. { 0. } else { 1. },
        ));
    }

    pub fn flag(&self, scope: &str, id: Id, parameter: Param) -> El {
        let target = Target::Node(id, parameter);
        let letter = if parameter == Param::Mute { "M" } else { "S" };
        let on = self.value(target) > 0.;
        let tint = tint(self.project().branch_color(id));
        button(format!("{scope}-{parameter:?}-{id}"), parameter.spec().name)
            .size(24., 24.)
            .fill(if on { tint } else { rgb(RAISED) })
            .child(label(letter).color(rgb(if on { WELL } else { TEXT })))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.toggle(target);
            })
    }
}
