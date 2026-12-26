use crate::{Workspace, controls::control_id, menu::Menu, ui::*};
use diva_domain::{Command, Controls, Effect, EqBand, Id, Node, Param, Target};
use rune::{El, Shape, Tx, canvas, el};

// Static control diagrams are normalized transfer or decay sketches, never metered samples.
fn response(effect: Effect, x: f32, values: &Controls, bands: &[(f32, f32)]) -> f32 {
    let value = |p| values[&p] as f32;
    diva_domain::effect_catalog! {
        match (effect) {
            Effect::Utility => unreachable!("Utility uses its own signal flow editor"),
            Effect::Gate | Effect::DrumGate => unreachable!("Gates show their current state"),
            Effect::Eq => {
                let hz = 20. * 1000_f32.powf(x);
                let cut = value(Param::LowCut);
                let highpass = hz / (hz * hz + cut * cut).sqrt();
                let shelf = |freq: f32, gain: f32| gain / (1. + (freq / hz).powi(2));
                let mut db = 20. * highpass.log10()
                    + shelf(value(Param::ShelfFrequency), value(Param::HighShelf));
                for &(freq, gain) in bands {
                    db += shelf(freq, gain);
                }
                0.5 + db / 30.
            }
            Effect::Compressor => {
                let threshold = value(Param::Threshold);
                let db = -48. + 48. * x;
                let out = diva_engine::compressor_output_db(
                    db, threshold, value(Param::Ratio), value(Param::CompressorKnee),
                    value(Param::CompressorResponse) == 4.,
                );
                (out + 48.) / 48.
            }
            Effect::Saturator => unreachable!("Saturator has its own transfer plot"),
            Effect::Bitcrusher => {
                let input = 2. * x - 1.;
                let mut wet = input * 10_f32.powf(value(Param::CrusherDrive) / 20.);
                let depth = value(Param::CrusherDepth) as u32;
                if depth != 0 {
                    let scale = (1_u32 << (depth - 1)) as f32;
                    wet = (wet * scale).round().clamp(-scale, scale - 1.) / scale;
                }
                wet *= 10_f32.powf(value(Param::CrusherTrim) / 20.);
                0.5 + 0.46 * (input + (wet - input) * value(Param::CrusherMix) / 100.)
            }
            Effect::Delay | Effect::TapeDelay | Effect::DiffuseDelay
            | Effect::RhythmDelay | Effect::LofiDelay => unreachable!("echo timing plot"),
            Effect::Reverb => {
                0.5 + 0.46
                    * (-6.91 * x * 4. / value(Param::Decay)).exp()
                    * (x * 180.).sin()
                    * value(Param::ReverbMix)
                    / 100.
            }
        } fixtures {
            Effect::Jet | Effect::Hollow => {
                let depth = value(effect.params()[0]) / 100.;
                let sign = if effect == Effect::Jet { 1. } else { -1. };
                0.5 + sign * 0.4 * depth * (x * std::f32::consts::TAU * 6.).cos()
            }
        }
    }
    .clamp(0.03, 0.97)
}

// Two dials fit at editing scale. The project keeps all controls, including hidden pages.
struct Page {
    title: String,
    targets: Vec<Target>,
}

fn pages(node: &Node, effect: Effect) -> Vec<Page> {
    let mut pages = Vec::new();
    for (i, keys) in effect.params().chunks(2).enumerate() {
        pages.push(Page {
            title: if effect == Effect::Compressor {
                ["Main", "Timing", "Response", "Mix", "Sidechain"][i].into()
            } else if effect.is_gate() {
                ["Trigger", "Opening", "Closing", "Detector"][i].into()
            } else if effect.delay_parameters().is_some() {
                super::delay::PAGES[i].into()
            } else if i == 0 {
                "Main".into()
            } else {
                format!("Page {}", i + 1)
            },
            targets: keys.iter().map(|&key| Target::Node(node.id, key)).collect(),
        });
    }
    if effect == Effect::Eq {
        for (i, band) in node.bands.iter().enumerate() {
            for keys in EqBand::PARAMS.chunks(2) {
                pages.push(Page {
                    title: format!("Band {}", i + 1),
                    targets: keys
                        .iter()
                        .map(|&key| Target::Band(node.id, band.id, key))
                        .collect(),
                });
            }
        }
    }
    pages
}

impl Workspace {
    fn effect_menu(&mut self, id: Id, effect: Effect, selected: Target, tx: &mut Tx) {
        let Some(node) = self.project().node(id) else {
            return;
        };
        let mut menu = Menu::new("Effect controls");
        for page in pages(node, effect) {
            let key = page.targets[0];
            let names = page
                .targets
                .iter()
                .map(|t| t.param().spec().name)
                .collect::<Vec<_>>()
                .join(" · ");
            menu = menu.item(
                control_id("fx-choose", key),
                format!("{} · {names}", page.title),
                key == selected,
                move |s, _| {
                    s.effect_pages.insert(id, key);
                },
            );
        }
        if effect == Effect::Eq {
            menu = menu.item("add-eq-band", "Add high shelf band", false, move |s, _| {
                let band = EqBand::default();
                let target = Target::Band(id, band.id, EqBand::PARAMS[0]);
                if s.apply(Command::AddBand(id, band)) {
                    s.effect_pages.insert(id, target);
                }
            });
            if let Target::Band(_, band, _) = selected
                && let Some(index) = node.bands.iter().position(|b| b.id == band)
            {
                if index > 0 {
                    menu = menu.item(
                        "move-band-earlier",
                        "Move band earlier",
                        false,
                        move |s, _| {
                            s.apply(Command::MoveBand(id, band, index - 1));
                        },
                    );
                }
                if index + 1 < node.bands.len() {
                    menu = menu.item("move-band-later", "Move band later", false, move |s, _| {
                        s.apply(Command::MoveBand(id, band, index + 1));
                    });
                }
                menu = menu.item(
                    "delete-eq-band",
                    "Delete band and its curves",
                    false,
                    move |s, _| {
                        s.apply(Command::DeleteBand(id, band));
                    },
                );
            }
        }
        menu.show(self, tx);
    }

    pub(super) fn fx_controls(&self, id: Id, effect: Effect, width: f32, height: f32) -> El {
        let node = self.project().node(id).unwrap();
        let pages = pages(node, effect);
        let page = pages
            .iter()
            .find(|p| self.effect_pages.get(&id) == p.targets.first())
            .unwrap_or(&pages[0]);
        let selected = page.targets[0];
        let color = self.target_tint(selected);
        let mut body = el().size(width, height);
        let mut w = width - 16.;
        let compressor = effect == Effect::Compressor;
        let h = height
            - if compressor || effect.is_gate() {
                84.
            } else {
                72.
            };
        if pages.len() > 1 {
            w -= 73.;
            body = body.child(
                dropdown(format!("fx-page-{id}"), "Effect controls", &page.title, 68.)
                    .absolute(13. + w, 6. + (h - 28.) / 2.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        s.effect_menu(id, effect, selected, tx)
                    }),
            );
        }
        let bypass = self.value(Target::Node(id, Param::Bypass)) > 0.;
        let plot = if effect.is_gate() {
            self.gate_listen(id, effect, w, color)
        } else if effect == Effect::Saturator {
            let curve = self.value(Target::Node(id, Param::SaturatorCurve)) as usize;
            let reading = self.status.saturators.get(&id).copied().filter(|_| !bypass);
            super::saturator::transfer_plot(id, curve, reading, w, h, color)
        } else {
            self.effect_response(node, effect, w, h, color)
        };
        if effect.is_gate() {
            body = body.child(plot.absolute(8., 6. + (h - 20.) / 2.)).child(
                self.gate_meter(id, width - 16., bypass)
                    .absolute(8., h + 7.),
            );
        } else {
            body = body.child(plot.absolute(8., 6.).opacity(if bypass { 0.4 } else { 1. }));
        }
        if compressor {
            let reduction = if bypass {
                None
            } else {
                self.status.compressor_reduction.get(&id).copied()
            };
            let meter =
                reduction.map_or_else(|| "GR  —".to_owned(), |db| format!("GR  {db:.1} dB"));
            let extent = ((width - 16.) * reduction.unwrap_or_default().min(24.) / 24.).max(0.);
            let accessible = reduction.map_or_else(
                || "Gain reduction".to_owned(),
                |db| format!("Gain reduction {db:.1} dB"),
            );
            body = body.child(
                el().key(format!("compressor-reduction-{id}"))
                    .role("group")
                    .label(&accessible)
                    .help(accessible)
                    .absolute(8., h + 7.)
                    .size(width - 16., 14.)
                    .child(
                        el().absolute(0., 0.)
                            .size(width - 16., 2.)
                            .fill(rgb(RAISED)),
                    )
                    .child(el().absolute(0., 0.).size(extent, 2.).fill(rgb(ACCENT)))
                    .child(super::small(meter).absolute(0., 3.).color(rgb(NEUTRAL))),
            );
        }
        let spacing = (width - 4.) / page.targets.len() as f32;
        for (i, &target) in page.targets.iter().enumerate() {
            body = body.child(
                self.dial(target, spacing - 4.)
                    .absolute(4. + spacing * i as f32, height - 62.),
            );
        }
        body
    }

    fn effect_response(
        &self,
        node: &Node,
        effect: Effect,
        w: f32,
        h: f32,
        color: rune::Color,
    ) -> El {
        let id = node.id;
        let mut shape = Shape::new();
        for n in 1..8 {
            shape = shape.rect([n as f32 * w / 8., 0., 0.6, h], rgb(SURFACE));
        }
        for n in 1..4 {
            shape = shape.rect([0., n as f32 * h / 4., w, 0.6], rgb(RAISED));
        }
        let values = effect
            .params()
            .iter()
            .map(|&key| (key, self.value(Target::Node(id, key))))
            .collect();
        let bands: Vec<_> = node
            .bands
            .iter()
            .filter(|_| effect == Effect::Eq)
            .map(|band| {
                let value = |p| self.value(Target::Band(id, band.id, p)) as f32;
                (value(Param::Frequency), value(Param::Gain))
            })
            .collect();
        let label = if let Some(params) = effect.delay_parameters() {
            let (timeline, label) =
                super::delay::timeline(shape, effect, params, &values, [w, h], color);
            shape = timeline;
            label
        } else {
            let points: Vec<_> = (0..=160)
                .map(|i| {
                    let x = i as f32 / 160.;
                    [x * w, h * (1. - response(effect, x, &values, &bands))]
                })
                .collect();
            shape = shape.stroke(points, 1.5, color);
            if effect == Effect::Bitcrusher {
                "Bit depth transfer".into()
            } else {
                "Control response".into()
            }
        };
        el().size(w, h)
            .clip_soft(2.)
            .fill(rgb(WELL))
            .label(&label)
            .help(&label)
            .child(canvas(shape).absolute(0., 0.).size(w, h))
    }
}
