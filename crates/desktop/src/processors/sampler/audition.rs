//! Audition goes through the real Instrument and mix. Activity follows the
//! render thread, including short samples that finish before the next frame.
use super::{number, zones::note};
use crate::{Workspace, processors::small, ui::*};
use diva_domain::{Id, Node, SampleLayer};
use rune::{El, Tx, el};

fn input(id: Id, pitch: bool, value: u8, width: f32) -> El {
    let (key, title, min, reading) = if pitch {
        ("note", "Note", 0, note(value))
    } else {
        ("velocity", "Velocity", 1, value.to_string())
    };
    number(
        format!("sampler-audition-{key}-{id}"),
        title,
        reading,
        width,
    )
    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
        let prompt = format!("Audition {key} · MIDI {min}–127");
        s.ask(&prompt, value.to_string(), tx, move |s, text, _| {
            let Some(v) = text.parse::<u8>().ok().filter(|v| (min..=127).contains(v)) else {
                s.notice = Some(format!("Enter a MIDI value from {min} to 127."));
                return;
            };
            let editor = s.samplers.entry(id).or_default();
            if pitch {
                editor.note = Some(v);
            } else {
                editor.velocity = Some(v);
            }
        });
    })
}

impl Workspace {
    pub(super) fn audition_controls(
        &self,
        body: El,
        node: &Node,
        layer: &SampleLayer,
        w: f32,
    ) -> El {
        let id = node.id;
        let editor = self.samplers.get(&id);
        let pitch = editor
            .and_then(|e| e.note)
            .unwrap_or_else(|| layer.root.clamp(layer.keys[0], layer.keys[1]));
        let velocity = editor
            .and_then(|e| e.velocity)
            .unwrap_or_else(|| 100_u8.clamp(layer.velocity[0], layer.velocity[1]));
        let play = button(
            format!("sampler-audition-{id}"),
            "Audition all matching layers through this Instrument",
        )
        .size(98., 34.)
        .fill(rgb(RAISED))
        .child(icon(PLAY, 15., rgb(ACCENT)).absolute(9., 9.))
        .child(label("Audition").absolute(30., 9.))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            tx.instant();
            let p = s.project();
            if !p
                .branch_instruments(p.master().id)
                .iter()
                .any(|source| source.id == id)
            {
                s.notice =
                    Some("Connect the Sampler to Master directly or through an audio path.".into());
            } else {
                s.audition(id, pitch, velocity);
            }
        });
        body.child(input(id, true, pitch, 78.).absolute(8., 388.))
            .child(input(id, false, velocity, 64.).absolute(90., 388.))
            .child(play.absolute(158., 388.))
            .child(
                self.layer_slots(node, layer.id, w - 272.)
                    .absolute(264., 388.),
            )
    }

    fn layer_slots(&self, node: &Node, selected: Id, width: f32) -> El {
        let id = node.id;
        let layers = node.layers();
        let count = layers.len();
        let (cols, height) = if count <= 8 {
            (count, 34.)
        } else {
            (count.div_ceil(2), 16.)
        };
        let step = width / cols as f32;
        let color = tint(Some(node.color));
        let mut slots = el().size(width, 34.).role("group").label("Layer activity");
        for (i, layer) in layers.iter().enumerate() {
            let key = layer.id;
            let number = i + 1;
            let hit = self.status.triggered_layers.contains(&key);
            let name = format!(
                "Layer {number} · Keys {}–{} · Velocity {}–{}",
                layer.keys[0], layer.keys[1], layer.velocity[0], layer.velocity[1]
            );
            let button_key = format!("sampler-slot-{key}");
            let mut slot = if hit {
                bright_button(button_key, name, color)
            } else {
                button(button_key, name).fill(rgb(WELL))
            };
            let width = step - 2.;
            if selected == key {
                slot = slot.border(1., if hit { rgb(TEXT) } else { color });
            }
            if width >= 14. {
                slot = slot.child(small(number.to_string()).color(if hit {
                    rgb(WELL)
                } else {
                    rgb(TEXT)
                }));
            }
            if hit {
                slot = slot.child(
                    el().key(format!("sampler-hit-{key}"))
                        .absolute(1., height - 3.)
                        .size(width - 2., 2.)
                        .fill(rgb(WELL))
                        .inert(),
                );
            }
            slots = slots.child(
                slot.size(width, height)
                    .absolute(step * (i % cols) as f32, (height + 2.) * (i / cols) as f32)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.select_sample_layer(id, Some(key))
                    }),
            );
        }
        slots
    }
}
