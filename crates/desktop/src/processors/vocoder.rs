use super::small;
use crate::{Workspace, canvas::source_title, ui::*};
use diva_domain::{AudioInput, Connection, Effect, Id, Node, Param, Target};
use diva_engine::EffectListen;
use rune::{El, Shape, Tx, canvas, el};

impl Workspace {
    pub(super) fn vocoder_panel(
        &self,
        mut body: El,
        node: &Node,
        w: f32,
        h: f32,
        incoming: &[&Connection],
    ) -> El {
        let id = node.id;
        let project = self.project();
        for (row, input) in [AudioInput::Program, AudioInput::Sidechain]
            .into_iter()
            .enumerate()
        {
            let index = input.index();
            let role = node.audio_input_label(index).expect("Vocoder input");
            let sources = incoming
                .iter()
                .filter(|c| c.input == index)
                .map(|c| source_title(project, c.from, c.port))
                .collect::<Vec<_>>();
            let empty = sources.is_empty();
            let names = if empty {
                "No source".into()
            } else {
                sources.join(" + ")
            };
            let title = format!("{role} · {names}");
            body = body.child(
                el().key(format!("vocoder-source-{id}-{index}"))
                    .role("group")
                    .label(&title)
                    .help(title)
                    .absolute(12., 31. + 19. * row as f32)
                    .size(w - 118., 18.)
                    .child(small(role).color(rgb(NEUTRAL)).absolute(0., 0.))
                    .child(
                        small(names)
                            .w(w - 196.)
                            .color(rgb(if empty { MUTED } else { TEXT }))
                            .absolute(72., 0.),
                    ),
            );
        }
        body.child(self.vocoder_dry(id).absolute(w - 100., 31.))
            .child(
                small("Modulator bands")
                    .color(rgb(NEUTRAL))
                    .absolute(12., 73.),
            )
            .child(
                self.fx_controls(id, Effect::Vocoder, w, h - 84.)
                    .absolute(0., 84.),
            )
    }

    fn vocoder_dry(&self, id: Id) -> El {
        let tap = EffectListen {
            node: id,
            effect: Effect::Vocoder,
            band: None,
        };
        let active = self.effect_listen == Some(tap);
        let key = format!("vocoder-dry-{id}");
        let title = if active {
            "Return to the mix"
        } else {
            "Listen to the dry Carrier"
        };
        let button = if active {
            bright_button(
                key,
                title,
                self.target_tint(Target::Node(id, Param::VocoderMix)),
            )
        } else {
            button(key, title).fill(rgb(RAISED))
        };
        button
            .size(90., 22.)
            .child(
                small(if active { "Dry Carrier" } else { "Listen dry" }).color(rgb(if active {
                    WELL
                } else {
                    TEXT
                })),
            )
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.listen_effect((s.effect_listen != Some(tap)).then_some(tap));
            })
    }

    pub(super) fn vocoder_bands(&self, id: Id, w: f32, h: f32, color: rune::Color) -> El {
        let bypass = self.value(Target::Node(id, Param::Bypass)) == 1.;
        let levels = self
            .status
            .vocoders
            .get(&id)
            .filter(|_| !bypass)
            .map_or(&[] as &[f32], |v| v.bands());
        let mut plot = Shape::new();
        for y in [0.25, 0.5, 0.75] {
            plot = plot.rect([0., h * y, w, 1.], rgb(SURFACE));
        }
        let count = if levels.is_empty() {
            let selection = self.value(Target::Node(id, Param::VocoderBands)) as usize;
            Param::VocoderBands.spec().choices[selection]
                .parse()
                .expect("band count")
        } else {
            levels.len()
        };
        let pitch = w / count as f32;
        for index in 0..count {
            let x = index as f32 * pitch + 1.;
            let width = (pitch - 2.).max(1.);
            let level = levels.get(index).copied().unwrap_or_default();
            let db = 20. * level.log10();
            let fill = ((db + 60.) / 60.).clamp(0., 1.) * (h - 3.);
            plot = plot.rect([x, h - 2., width, 1.], rgb(RAISED));
            if fill > 0. {
                plot = plot.rect([x, h - 2. - fill, width, fill], color);
            }
        }
        el().key(format!("vocoder-bands-{id}"))
            .role("group")
            .label(format!("{count} Modulator band envelopes"))
            .help("Live Modulator envelopes, low to high frequency")
            .size(w, h)
            .radius(3.)
            .fill(rgb(WELL))
            .child(canvas(plot).size(w, h))
    }
}
