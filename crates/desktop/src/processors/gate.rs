use super::small;
use crate::{Workspace, ui::*};
use diva_domain::{Effect, Id, NodeKind, Param, Target};
use diva_engine::{EffectListen, GateState};
use rune::{Color, El, el};

impl Workspace {
    pub(crate) fn gate_listen_enabled(&self, id: Id, effect: Effect) -> bool {
        self.project().node(id).is_some_and(|node| {
            let active = match node.kind {
                NodeKind::Effect(kind) => kind == effect,
                NodeKind::Splitter if !node.midi_split.enabled => {
                    Effect::from_value(self.value(Target::Node(id, Param::Effect))) == Some(effect)
                }
                _ => false,
            };
            active && !node.disabled && self.value(Target::Node(id, Param::Bypass)) == 0.
        })
    }

    pub(super) fn gate_listen(&self, id: Id, effect: Effect, width: f32, tint: Color) -> El {
        let listen = EffectListen {
            node: id,
            effect,
            band: None,
        };
        let tag = format!("gate-listen-{id}");
        let title = "Hold to listen to the filtered detector";
        let active = self.effect_listen == Some(listen);
        let button = if active {
            bright_button(tag, title, tint)
        } else {
            button(tag, title).fill(rgb(RAISED))
        };
        let button = button
            .size(width, 20.)
            .child(small("Listen").color(rgb(if active { WELL } else { TEXT })));
        self.hold_to_listen(button, listen, self.gate_listen_enabled(id, effect))
    }

    pub(super) fn gate_meter(&self, id: Id, width: f32, bypass: bool) -> El {
        let reading = self.status.gates.get(&id).filter(|_| !bypass);
        let (caption, attenuation) = reading.map_or_else(
            || (if bypass { "Bypassed" } else { "Gate  —" }.into(), 0.),
            |reading| {
                let state = match reading.state {
                    GateState::Closed => "Closed",
                    GateState::Opening => "Opening",
                    GateState::Open => "Open",
                    GateState::Holding => "Holding",
                    GateState::Releasing => "Releasing",
                };
                let db = reading.attenuation_db();
                (format!("{state}  {db:.1} dB"), db)
            },
        );
        let label = format!("Gate state and attenuation · {caption}");
        el().key(format!("gate-meter-{id}"))
            .role("group")
            .label(&label)
            .help(label)
            .size(width, 14.)
            .child(el().absolute(0., 0.).size(width, 2.).fill(rgb(RAISED)))
            .child(
                el().absolute(0., 0.)
                    .size(width * attenuation.clamp(0., 90.) / 90., 2.)
                    .fill(rgb(ACCENT)),
            )
            .child(small(caption).absolute(0., 3.).color(rgb(NEUTRAL)))
    }
}
