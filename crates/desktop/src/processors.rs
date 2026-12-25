//! Node editors share registered controls. Only data from the engine is shown as measured audio.

mod audio_player;
mod effects;
mod midi;
mod sounds;
mod split;
mod utility;
use crate::{Workspace, ui::*};
use diva_domain::{Connection, Effect, Id, Node, NodeKind, Param, Target};
use rune::{El, TextStyle, Tx, el};
pub use split::{Comparisons, direct_splitter};

pub(super) fn small(value: impl Into<String>) -> El {
    label(value).font(TextStyle::new(10.5, 500.))
}

impl Workspace {
    pub fn processor_view(&self, node: &Node, w: f32, h: f32, incoming: &[&Connection]) -> El {
        let id = node.id;
        let mut body = el().absolute(0., 0.).size(w, h);
        let mut body = match node.kind {
            NodeKind::Oscillator => body.child(self.piano_view(id)).child(
                self.compact_range(Target::Node(id, Param::VelocityScale), 136.)
                    .absolute(8., 32.),
            ),
            NodeKind::AudioPlayer => self.audio_player(body, node, w),
            NodeKind::Instrument => self.instrument(body, id, incoming.len()),
            NodeKind::Effect(effect) => {
                let sources = self.project().branch_instruments(id);
                let mut top = 30.;
                if sources.len() > 1 {
                    let names = sources
                        .into_iter()
                        .map(|n| n.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" + ");
                    let title = format!("{} · {names}", node.name);
                    body = body.child(
                        el().key(format!("shared-sources-{id}"))
                            .role("group")
                            .label(&title)
                            .help(title)
                            .absolute(8., 30.)
                            .size(w - 16., 14.)
                            .child(small(names).w(w - 16.).color(rgb(NEUTRAL))),
                    );
                    top += 14.;
                }
                let controls = if effect == Effect::Utility {
                    self.utility_panel(id, w, false)
                } else {
                    self.fx_controls(id, effect, w, 142. - top)
                };
                body.child(controls.absolute(0., top))
            }
            NodeKind::Master => self.master_levels(body, id, w, incoming).child(
                self.compact_range(Target::Node(id, Param::Volume), w - 16.)
                    .absolute(8., 149.),
            ),
            NodeKind::MidiCombiner | NodeKind::Arpeggiator => {
                self.midi_editor(body, node, incoming)
            }
            NodeKind::Splitter => self.split_editor(body, id),
            NodeKind::Blender => self.blend_editor(body, id, w, h, incoming),
        };
        if matches!(node.kind, NodeKind::Effect(_) | NodeKind::Arpeggiator) {
            body = body.child(self.bypass(id).absolute(2., 2.));
        }
        body
    }

    fn compact_range(&self, target: Target, w: f32) -> El {
        self.compact_range_enabled(target, w, true)
    }

    fn compact_range_enabled(&self, target: Target, w: f32, enabled: bool) -> El {
        el().size(w, 32.)
            .child(self.parameter_label(target, w - 49.).absolute(0., 1.))
            .child(
                el().absolute(w - 53., 0.)
                    .size(53., 14.)
                    .center()
                    .child(self.reading(target)),
            )
            .child(
                self.fader_enabled("node", target, w, enabled)
                    .absolute(0., 14.),
            )
    }

    fn instrument(&self, mut body: El, id: Id, incoming: usize) -> El {
        let project = self.project();
        let outgoing = project.connections.iter().filter(|e| e.from == id).count();
        body = body
            .child(self.sound_selector(id).absolute(8., 33.))
            .child(self.instrument_trace(id).absolute(8., 65.))
            .child(self.flag("node", id, Param::Mute).absolute(115., 2.))
            .child(self.flag("node", id, Param::Solo).absolute(141., 2.))
            .child(
                small(format!("{incoming} in"))
                    .absolute(170., 1.)
                    .color(rgb(MUTED)),
            )
            .child(
                small(format!("{outgoing} out"))
                    .absolute(170., 13.)
                    .color(rgb(MUTED)),
            );
        for (i, key) in [Param::Attack, Param::Release, Param::Pan, Param::Volume]
            .into_iter()
            .enumerate()
        {
            let target = Target::Node(id, key);
            let x = 8. + i as f32 * 62.;
            body = body
                .child(self.parameter_label(target, 60.).absolute(x, 126.))
                .child(self.timing_reading("node", target, 56.).absolute(x, 140.))
                .child(self.fader("node", target, 56.).absolute(x, 154.));
        }
        body
    }

    fn bypass(&self, id: Id) -> El {
        let target = Target::Node(id, Param::Bypass);
        let off = self.value(target) > 0.;
        let mut toggle = button(
            format!("bypass-{id}"),
            if off { "Enable" } else { "Bypass" },
        )
        .size(24., 24.)
        .fill(rgb(RAISED))
        .child(icon(
            POWER,
            16.,
            if off {
                rgb(MUTED)
            } else {
                self.target_tint(target)
            },
        ))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            tx.instant();
            s.toggle(target);
        })
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx));
        if off {
            toggle = toggle.child(icon("M3 21 21 3", 17., rgb(MUTED)).absolute(3., 3.));
        }
        toggle.child(self.curve_mark(target).absolute(14., 14.))
    }
}
