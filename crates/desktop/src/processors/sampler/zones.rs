use super::number;
use crate::{Workspace, piano::pitch_name, ui::*};
use diva_domain::{Command, Id, Node, SampleLayer};
use rune::{Cursor, El, Tx, el};

pub(super) fn note(pitch: u8) -> String {
    format!("{pitch} · {}", pitch_name(pitch))
}

#[derive(Clone, Copy)]
enum Field {
    Root,
    KeyLow,
    KeyHigh,
    VelocityLow,
    VelocityHigh,
}

impl Field {
    fn control(self, id: Id, layer: &SampleLayer, w: f32) -> El {
        let (key, title, value, min, max) = match self {
            Self::Root => ("root", "Root", layer.root, 0, 127),
            Self::KeyLow => ("key-low", "Low key", layer.keys[0], 0, layer.keys[1]),
            Self::KeyHigh => ("key-high", "High key", layer.keys[1], layer.keys[0], 127),
            Self::VelocityLow => (
                "velocity-low",
                "Low vel",
                layer.velocity[0],
                1,
                layer.velocity[1],
            ),
            Self::VelocityHigh => (
                "velocity-high",
                "High vel",
                layer.velocity[1],
                layer.velocity[0],
                127,
            ),
        };
        let reading = if matches!(self, Self::Root | Self::KeyLow | Self::KeyHigh) {
            note(value)
        } else {
            value.to_string()
        };
        let layer_id = layer.id;
        number(format!("sampler-{key}-{id}"), title, reading, w).on_press(
            move |s: &mut Workspace, tx: &mut Tx| {
                let prompt = format!("{title} · MIDI {min}–{max}");
                s.ask(&prompt, value.to_string(), tx, move |s, text, _| {
                    let Some(v) = text.parse::<u8>().ok().filter(|v| (min..=max).contains(v))
                    else {
                        s.notice = Some(format!("Enter a MIDI value from {min} to {max}."));
                        return;
                    };
                    if let Some(mut layer) = s.sample_layer(id, layer_id) {
                        match self {
                            Self::Root => layer.root = v,
                            Self::KeyLow => layer.keys[0] = v,
                            Self::KeyHigh => layer.keys[1] = v,
                            Self::VelocityLow => layer.velocity[0] = v,
                            Self::VelocityHigh => layer.velocity[1] = v,
                        }
                        s.apply(Command::EditSampleLayer(id, layer, None));
                    }
                });
            },
        )
    }
}

impl Workspace {
    pub(super) fn sample_layer(&self, id: Id, layer: Id) -> Option<SampleLayer> {
        self.session.project().node(id)?.layer(layer).cloned()
    }

    pub(super) fn zone_controls(
        &self,
        mut body: El,
        node: &Node,
        layer: &SampleLayer,
        w: f32,
    ) -> El {
        let width = (w - 12.) / 5.;
        for (i, field) in [
            Field::Root,
            Field::KeyLow,
            Field::KeyHigh,
            Field::VelocityLow,
            Field::VelocityHigh,
        ]
        .into_iter()
        .enumerate()
        {
            body = body.child(
                field
                    .control(node.id, layer, width - 4.)
                    .absolute(8. + width * i as f32, 200.),
            );
        }
        body.child(
            self.zone_strip(node.id, layer, width * 3. - 4., true)
                .absolute(8., 238.),
        )
        .child(
            self.zone_strip(node.id, layer, width * 2. - 4., false)
                .absolute(8. + width * 3., 238.),
        )
    }

    fn zone_strip(&self, id: Id, layer: &SampleLayer, w: f32, keys: bool) -> El {
        let (key, name, range, minimum) = if keys {
            ("keys", "key", layer.keys, 0u8)
        } else {
            ("velocity", "velocity", layer.velocity, 1u8)
        };
        let units = f32::from(128 - minimum);
        let x = |n: u8| w * f32::from(n - minimum) / units;
        let a = x(range[0]);
        let b = x(range[1] + 1);
        let active = tint(self.project().branch_color(id));
        let mut strip = el()
            .key(format!("sampler-{key}-{id}"))
            .role("group")
            .label(format!("{} {}–{}", name, range[0], range[1]))
            .help(format!("Drag across the {name} range to set both limits"))
            .cursor(Cursor::Crosshair)
            .size(w, 17.)
            .fill(rgb(WELL))
            .radius(2.)
            .child(
                el().absolute(a, 1.)
                    .size(b - a, 15.)
                    .fill(active.alpha(0.28)),
            )
            .child(el().absolute(a, 1.).size(1., 15.).fill(active))
            .child(el().absolute(b - 1., 1.).size(1., 15.).fill(active));
        let step = if keys { 12 } else { 16 };
        for tick in (step..128).step_by(usize::from(step)) {
            strip = strip.child(
                el().absolute(x(tick), 8.)
                    .size(1., 8.)
                    .fill(rgb(MUTED).alpha(0.5)),
            );
        }
        if keys {
            strip = strip.child(
                el().absolute(x(layer.root), 2.)
                    .size(w / units, 13.)
                    .fill(rgb(TEXT)),
            );
        }
        let layer_id = layer.id;
        strip.on_drag(move |s: &mut Workspace, d, tx| {
            tx.instant();
            let index =
                |position: f32| minimum + (position / d.w * units).clamp(0., units - 1.) as u8;
            let (start, end) = (index(d.start_x), index(d.x));
            let bounds = [start.min(end), start.max(end)];
            if let Some(mut draft) = s.sample_layer(id, layer_id) {
                if keys {
                    draft.keys = bounds;
                } else {
                    draft.velocity = bounds;
                }
                s.gesture(Command::EditSampleLayer(id, draft, None), d);
            }
        })
    }
}
