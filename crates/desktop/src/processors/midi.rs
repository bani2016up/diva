use super::small;
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, Connection, Id, Node, NodeKind, Param, Target};
use rune::{El, Shape, Tx, canvas, el};

impl Workspace {
    pub(super) fn midi_editor(&self, body: El, node: &Node, incoming: &[&Connection]) -> El {
        let id = node.id;
        if node.kind == NodeKind::MidiCombiner {
            return body
                .child(
                    label("Overlap")
                        .key(format!("overlap-{id}"))
                        .absolute(8., 36.),
                )
                .child(
                    small(format!("{} / 2 MIDI inputs", incoming.len()))
                        .absolute(120., 37.)
                        .color(rgb(MUTED)),
                )
                .child(self.midi_plot(Some(id), 204., 70.).absolute(8., 58.))
                .child(
                    small("Overlapping pitches share one hold")
                        .absolute(8., 137.)
                        .color(rgb(MUTED)),
                );
        }
        let target = Target::Node(id, Param::Direction);
        let direction = self.value(target) > 0.;
        body.child(self.parameter_label(target, 88.).absolute(9., 39.))
            .child(
                dropdown(
                    format!("direction-{id}"),
                    "Direction",
                    if direction { "Down" } else { "Up" },
                    88.,
                )
                .absolute(98., 32.)
                .size(88., 24.)
                .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    Menu::new("Direction")
                        .item("direction-up", "Up", !direction, move |s, _| {
                            s.apply(Command::SetValue(target, 0.));
                        })
                        .item("direction-down", "Down", direction, move |s, _| {
                            s.apply(Command::SetValue(target, 1.));
                        })
                        .show(s, tx);
                }),
            )
            .child(small("MIDI input").absolute(8., 57.).color(rgb(MUTED)))
            .child(
                self.midi_plot(incoming.first().map(|e| e.midi_source()), 180., 24.)
                    .key(format!("midi-input-{id}"))
                    .absolute(8., 73.),
            )
            .child(small("MIDI output").absolute(8., 106.).color(rgb(MUTED)))
            .child(
                self.midi_plot(Some(id), 180., 24.)
                    .key(format!("midi-output-{id}"))
                    .absolute(8., 122.),
            )
            .child(
                button(
                    format!("arp-upgrade-{id}"),
                    "Upgrade to the clocked Arpeggiator",
                )
                .absolute(8., 150.)
                .size(180., 17.)
                .fill(rgb(RAISED))
                .child(small("Upgrade Arpeggiator"))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.apply(Command::UpgradeArpeggiator(id));
                }),
            )
    }

    pub fn midi_plot(&self, id: Option<Id>, w: f32, h: f32) -> El {
        let panel = el().size(w, h).clip_soft(2.).fill(rgb(WELL));
        let Some(id) = id else {
            return panel
                .center()
                .child(small("No MIDI input").color(rgb(MUTED)));
        };
        let Some(gates) = self.scheduled.gates.get(&id) else {
            return panel;
        };
        let color = tint(self.project().midi_output_color(id));
        let bar = self.transport.cursor.floor() as f64;
        let mut shape = Shape::new();
        for gate in gates.iter().filter(|g| g.start < bar + 1. && g.end > bar) {
            let x = (gate.start - bar) as f32 * w;
            let y = h - f32::from(gate.pitch % 12 + 1) * h / 12.;
            shape = shape.rect(
                [
                    x,
                    y,
                    ((gate.end - gate.start) as f32 * w).max(1.5),
                    (h / 12. - 0.5).max(1.5),
                ],
                color,
            );
        }
        panel.child(canvas(shape).absolute(0., 0.).size(w, h))
    }
}
