//! Splitter comparison uses the engine's dedicated synthetic note, never a live signal meter.

use super::small;
use crate::{
    Workspace,
    menu::Menu,
    signals::{db, trace},
    ui::*,
};
use diva_domain::{Command, Connection, Effect, Id, NodeKind, Param, Project, Target};
use diva_engine::{SplitPreview, SplitPreviewSettings};
use rune::{Color, El, Tx, el};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub fn direct_splitter(project: &Project, blend: Id) -> Option<Id> {
    let mut incoming = project
        .connections
        .iter()
        .filter(|e| e.to == blend && e.target.is_none());
    let a = incoming.next()?;
    let b = incoming.next()?;
    if incoming.next().is_some() || a.from != b.from || a.port == b.port {
        return None;
    }
    (project.node(a.from)?.kind == NodeKind::Splitter).then_some(a.from)
}

fn comparison_help(plot: &SplitPreview) -> String {
    format!(
        "Synthetic note · maximum error · f32 samples {:.4e} · f64 reference {:.4e}",
        plot.sample_difference, plot.difference
    )
}

fn comparison_plot(
    channel: &str,
    effect: Effect,
    samples: &[f32],
    [w, h]: [f32; 2],
    color: Color,
    scale: f32,
) -> El {
    let count = if effect == Effect::Reverb
        || effect.delay_parameters().is_some()
        || effect.reverb_keys().is_some()
    {
        samples.len()
    } else {
        1260
    };
    let samples = &samples[..count.min(samples.len())];
    let millis = (samples.len() + 4) / 8;
    let title = format!("{channel} comparison · {millis} ms");
    trace(samples, w, h, color, scale)
        .role("img")
        .label(&title)
        .help(format!("{title} · Synthetic 8 kHz note"))
}

struct Entry {
    values: SplitPreviewSettings,
    preview: Option<Rc<SplitPreview>>,
}

type CacheKey = (Id, Option<Id>);

#[derive(Default)]
pub struct Comparisons(RefCell<BTreeMap<CacheKey, Entry>>);

impl Comparisons {
    pub fn reconcile(&mut self, project: &Project) {
        self.0.get_mut().retain(|(split, blend), _| {
            project.node(*split).is_some() && blend.is_none_or(|id| project.node(id).is_some())
        });
    }
}

impl Workspace {
    fn comparison(&self, id: Id, blend: Option<Id>) -> Option<Rc<SplitPreview>> {
        let values = SplitPreviewSettings::capture_at_rate(
            self.project(),
            id,
            blend,
            self.transport.cursor,
            self.playback_rate(),
        )
        .ok()?;
        let key = (id, blend);
        let mut cache = self.comparisons.0.borrow_mut();
        if let Some(hit) = cache.get(&key).filter(|e| e.values == values) {
            return hit.preview.clone();
        }
        let preview = values.render().ok().map(Rc::new);
        cache.insert(
            key,
            Entry {
                values,
                preview: preview.clone(),
            },
        );
        preview
    }

    pub(super) fn split_editor(&self, mut body: El, id: Id) -> El {
        let target = Target::Node(id, Param::Effect);
        let index = self.value(target) as usize;
        let effect = Effect::SPLITTER[index];
        let choices = Param::Effect.spec().choices;
        let tint = self.target_tint(target);
        let controls = match effect {
            Effect::Utility => self.utility_panel(id, 159., true),
            Effect::MultibandDynamics => self.multiband_panel(id, 159., 135.),
            Effect::AutoFilter => self.auto_filter_panel(id, 159., 135.),
            _ => self.fx_controls(id, effect, 159., 130.),
        };
        body = body
            .child(self.bypass(id).absolute(5., 33.))
            .child(
                dropdown(
                    format!("split-effect-{id}"),
                    "Splitter effect",
                    match effect {
                        Effect::ReverbModulated => "Mod. Reverb",
                        Effect::ThroughZeroFlanger => "Through-Zero",
                        _ => choices[index],
                    },
                    119.,
                )
                .absolute(32., 32.)
                .child(self.curve_mark(target).absolute(88., 8.))
                .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    let mut menu = Menu::new("Splitter effect");
                    if let Some(partner) = effect.rhythm_partner() {
                        menu = menu
                            .item(
                                "split-copy-rhythm",
                                format!("Send rhythm to {}", partner.info().name),
                                false,
                                move |s, _| {
                                    s.apply(Command::Compound(vec![
                                        Command::CopyRhythm(id, effect),
                                        Command::SetValue(
                                            target,
                                            partner.selector().unwrap() as f64,
                                        ),
                                    ]));
                                },
                            )
                            .describe_last(
                                "Replace its rhythm settings and automation, then switch to it"
                                    .into(),
                            );
                    }
                    for fx in Effect::ALL {
                        let Some(n) = fx.selector() else { continue };
                        menu = menu.item(
                            format!("split-{fx:?}"),
                            choices[n],
                            n == index,
                            move |s, _| {
                                s.apply(Command::SetValue(target, n as f64));
                            },
                        );
                    }
                    menu.show(s, tx);
                }),
            )
            .child(controls.absolute(0., 60.))
            .child(el().absolute(159., 28.).size(1., 166.).fill(rgb(LINE)))
            .child(el().absolute(160., 111.).size(162., 1.).fill(rgb(LINE)));
        let Some(plot) = self.comparison(id, None) else {
            return body.child(
                small("Preview unavailable")
                    .absolute(182., 95.)
                    .color(rgb(MUTED)),
            );
        };
        let status = if plot.matches_input {
            mono("A + B = Input")
        } else {
            mono("Precision loss").key(format!("precision-loss-{id}"))
        };
        body = body.child(
            status
                .absolute(110., 8.)
                .w(108.)
                .color(rgb(MUTED))
                .help(comparison_help(&plot)),
        );
        let scale = plot
            .a
            .iter()
            .chain(&plot.b)
            .map(|v| v.abs())
            .fold(0.01_f32, f32::max);
        for (port, name, data, y) in [
            ("A", "Effect", &plot.a, 36.),
            ("B", "Remainder", &plot.b, 119.),
        ] {
            let peak = data.iter().map(|v| v.abs()).fold(0_f32, f32::max);
            let level = 20. * peak.log10();
            let key = if peak == 0. { "silent" } else { "preview" };
            body = body
                .child(mono(port).absolute(168., y).color(tint))
                .child(small(name).absolute(183., y))
                .child(
                    small(db(level))
                        .key(format!("{key}-{port}-{id}"))
                        .absolute(263., y)
                        .color(tint),
                )
                .child(
                    comparison_plot(port, effect, data, [145., 45.], tint, scale)
                        .absolute(168., y + 21.),
                );
        }
        body
    }

    pub(super) fn blend_editor(
        &self,
        mut body: El,
        id: Id,
        w: f32,
        h: f32,
        incoming: &[&Connection],
    ) -> El {
        if incoming.is_empty() {
            body = body.child(
                small("Connect audio inputs")
                    .absolute(10., 46.)
                    .color(rgb(MUTED)),
            );
        }
        for (index, edge) in incoming.iter().enumerate() {
            let cable = edge.id;
            let target = Target::Connection(cable, Param::Send);
            let name = crate::canvas::source_title(self.project(), edge.from, edge.port);
            let y = 34. + index as f32 * 42.;
            body = body
                .child(
                    button(format!("blender-channel-{cable}"), &name)
                        .absolute(7., y)
                        .size(w - 77., 17.)
                        .child(small(name).absolute(1., 2.).w(w - 91.))
                        .child(self.curve_mark(target).absolute(w - 89., 3.))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            tx.instant();
                            s.inspect(Some(cable));
                        }),
                )
                .child(self.reading(target).absolute(w - 67., y + 2.))
                .child(self.fader("blender", target, w - 65.).absolute(8., y + 18.))
                .child(
                    button(format!("unity-{cable}"), "Reset input gain")
                        .absolute(w - 48., y + 15.)
                        .size(40., 22.)
                        .fill(rgb(RAISED))
                        .child(small("0 dB"))
                        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                            tx.instant();
                            s.apply(Command::SetValue(target, 0.));
                        }),
                );
        }
        let y = h - 72.;
        body = body
            .child(el().absolute(0., y - 2.).size(w, 1.).fill(rgb(LINE)))
            .child(label("Sum").absolute(8., y + 4.).color(rgb(NEUTRAL)));
        let color = tint(self.project().branch_color(id));
        if let Some(split) = direct_splitter(self.project(), id) {
            let Some(plot) = self.comparison(split, Some(id)) else {
                return body.child(
                    small("Preview unavailable")
                        .absolute(67., y + 5.)
                        .color(rgb(MUTED)),
                );
            };
            let (key, title) = if plot.matches_input {
                ("matches", "Matches input")
            } else if plot.precision_loss {
                ("precision-loss", "Precision loss")
            } else {
                ("modified", "Modified sum")
            };
            let effect = Effect::SPLITTER[self.value(Target::Node(split, Param::Effect)) as usize];
            body = body
                .child(
                    small(title)
                        .key(format!("{key}-{id}"))
                        .absolute(91., y + 5.)
                        .color(color)
                        .help(comparison_help(&plot)),
                )
                .child(
                    comparison_plot("Sum", effect, &plot.sum, [w - 16., 40.], color, 1.)
                        .absolute(8., y + 23.),
                );
        } else {
            // The live analyzer reads cables after send. State the actual observation point.
            let output = self
                .project()
                .connections
                .iter()
                .filter(|e| e.from == id)
                .find_map(|e| {
                    self.status
                        .signals
                        .get(&e.id)
                        .filter(|r| !r.waveform.is_empty())
                        .map(|r| (e.id, r))
                });
            let (key, label, data, help) = if let Some((cable, reading)) = output {
                (
                    "live",
                    "Live · after send",
                    reading.waveform.as_slice(),
                    self.route_title(cable),
                )
            } else {
                (
                    "unavailable",
                    "Unavailable",
                    &[][..],
                    "Connect an output and enable signal analysis to view the sum.".into(),
                )
            };
            body = body
                .child(small(label).absolute(91., y + 5.).color(rgb(MUTED)))
                .child(
                    trace(data, w - 16., 40., color, 1.)
                        .key(format!("sum-{key}-{id}"))
                        .absolute(8., y + 23.)
                        .help(help),
                );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diva_domain::EqBand;

    #[test]
    fn preview_cache_tracks_all_active_values_and_ignores_hidden_processors() {
        let mut p = Project::new("Preview");
        let mut split = diva_domain::Node::new(NodeKind::Splitter, "Split", 0., 0.);
        let id = split.id;
        let band = EqBand::default();
        let gain = Target::Band(id, band.id, Param::Gain);
        split.bands.push(band);
        p.nodes.push(split);
        let mut s = Workspace::for_project(p);
        let initial = s.comparison(id, None).unwrap();
        s.apply(Command::SetValue(Target::Node(id, Param::Feedback), 27.));
        assert!(Rc::ptr_eq(&initial, &s.comparison(id, None).unwrap()));
        s.apply(Command::SetValue(Target::Node(id, Param::HighShelf), 5.));
        let shelf = s.comparison(id, None).unwrap();
        s.apply(Command::SetValue(
            Target::Node(id, Param::ShelfFrequency),
            500.,
        ));
        let moved = s.comparison(id, None).unwrap();
        assert_ne!(shelf.a, moved.a);
        s.apply(Command::SetValue(gain, -6.));
        let cut = s.comparison(id, None).unwrap();
        assert_ne!(cut.a, moved.a);
        assert!(cut.matches_input);
        s.apply(Command::SetValue(Target::Node(id, Param::Effect), 2.));
        let delay = s.comparison(id, None).unwrap();
        s.apply(Command::SetValue(gain, 3.));
        assert!(Rc::ptr_eq(&delay, &s.comparison(id, None).unwrap()));
        s.apply(Command::SetValue(Target::Node(id, Param::Effect), 0.));
        assert_ne!(s.comparison(id, None).unwrap().a, cut.a);
    }
}
