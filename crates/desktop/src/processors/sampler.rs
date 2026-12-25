//! The native Sampler editor lives on the Instrument itself.
mod audition;
mod region;
mod sources;
mod zones;

use super::small;
use crate::{Workspace, ui::*};
use diva_domain::{Id, Node, Param, SampleLayer, Target};
use rune::{El, TextStyle, col, el};

#[derive(Default)]
pub(crate) struct SamplerEditor {
    layer: Option<Id>,
    note: Option<u8>,
    velocity: Option<u8>,
}

fn number(key: String, title: &str, value: String, width: f32) -> El {
    let size = 10.5_f32.min((width - 8.) / (value.chars().count() as f32 * 0.62));
    button(key, format!("{title} · {value}"))
        .size(width, 34.)
        .fill(rgb(WELL))
        .child(
            small(title)
                .absolute(6., 2.)
                .w(width - 8.)
                .color(rgb(MUTED)),
        )
        .child(
            mono(value)
                .absolute(6., 16.)
                .w(width - 8.)
                .font(TextStyle::new(size, 550.).mono()),
        )
}

fn separator(title: &str, w: f32, y: f32) -> El {
    el().absolute(8., y)
        .size(w - 16., 14.)
        .child(small(title).color(rgb(MUTED)))
        .child(el().absolute(64., 7.).size(w - 80., 1.).fill(rgb(LINE)))
}

impl Workspace {
    pub(super) fn sampler_view(&self, mut body: El, node: &Node, w: f32) -> El {
        let id = node.id;
        let count = node.layers().len();
        body = body
            .child(
                small(count_label(count, "layer", "layers"))
                    .color(rgb(MUTED))
                    .absolute(w - 194., 7.),
            )
            .child(self.flag("node", id, Param::Mute).absolute(w - 114., 2.))
            .child(self.flag("node", id, Param::Solo).absolute(w - 88., 2.));
        let selected = self
            .samplers
            .get(&id)
            .and_then(|editor| editor.layer)
            .and_then(|id| node.layer(id))
            .or_else(|| node.layers().last());
        body = self.sampler_sources(body, node, selected, w);
        let width = (w - 12.) / 4.;
        if let Some(layer) = selected {
            body = self.audition_controls(body, node, layer, w);
            body = self.region_editor(body, id, layer, w);
            body = self.zone_controls(body, node, layer, w);
            body = body.child(separator("Layer", w, 259.));
            for (i, key) in SampleLayer::PARAMS.into_iter().enumerate() {
                let target = Target::Layer(id, layer.id, key);
                let x = 8. + width * i as f32;
                body = body
                    .child(self.parameter_label(target, width - 8.).absolute(x, 274.))
                    .child(
                        self.timing_reading("node", target, width - 8.)
                            .absolute(x, 288.),
                    )
                    .child(self.fader("node", target, width - 8.).absolute(x, 302.));
            }
        } else {
            body = body.child(
                col()
                    .key(format!("sampler-empty-{id}"))
                    .absolute(8., 68.)
                    .size(w - 16., 244.)
                    .fill(rgb(WELL))
                    .center()
                    .gap(6.)
                    .child(label("Map recordings to MIDI notes"))
                    .child(
                        small("Import WAV or FLAC, or add a project recording.").color(rgb(MUTED)),
                    ),
            );
        }
        body = body.child(separator("Instrument", w, 321.));
        for (i, key) in [Param::Attack, Param::Release, Param::Pan, Param::Volume]
            .into_iter()
            .enumerate()
        {
            let target = Target::Node(id, key);
            let x = 8. + width * i as f32;
            body = body
                .child(self.parameter_label(target, width - 8.).absolute(x, 336.))
                .child(
                    self.timing_reading("node", target, width - 8.)
                        .absolute(x, 350.),
                )
                .child(self.fader("node", target, width - 8.).absolute(x, 364.));
        }
        body
    }
}
