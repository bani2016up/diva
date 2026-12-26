use super::small;
use crate::{Workspace, controls::control_id, menu::Menu, ui::*};
use diva_domain::{Effect, Id, MultibandBand, MultibandParameters, NodeKind, Param, Target};
use diva_engine::EffectListen;
use rune::{El, Shape, Tx, canvas, el};

const PAGES: [&str; 4] = ["Downward", "Upward", "Timing", "Output"];
const RANGE: f32 = 18.;

fn keys(p: MultibandParameters, page: usize) -> [Option<Param>; 2] {
    match page {
        0 => [Some(p.down_threshold), Some(p.down_ratio)],
        1 => [Some(p.up_threshold), Some(p.up_ratio)],
        2 => [Some(p.attack), Some(p.release)],
        _ => [Some(p.gain), None],
    }
}

fn listen(id: Id, band: MultibandBand) -> EffectListen {
    EffectListen {
        node: id,
        effect: Effect::MultibandDynamics,
        band: Some(band.listen_id()),
    }
}

impl Workspace {
    pub(crate) fn multiband_listen_enabled(&self, id: Id) -> bool {
        let value = |key| self.value(Target::Node(id, key));
        let active = match self.project().node(id).map(|node| node.kind) {
            Some(NodeKind::Effect(effect)) => effect == Effect::MultibandDynamics,
            Some(NodeKind::Splitter) => {
                Effect::from_value(value(Param::Effect)) == Some(Effect::MultibandDynamics)
            }
            _ => false,
        };
        active && value(Param::Bypass) == 0.
    }

    pub(super) fn multiband_panel(&self, id: Id, width: f32, height: f32) -> El {
        let target = move |key| Target::Node(id, key);
        let selected = self.effect_pages.get(&id).map(|t| t.param());
        let band = selected
            .and_then(Param::multiband_band)
            .unwrap_or(MultibandBand::Low);
        let params = band.parameters();
        let page = (0..PAGES.len())
            .find(|&page| keys(params, page)[0] == selected)
            .unwrap_or(0);
        let bypass = self.value(target(Param::Bypass)) != 0.;
        let readings = self.status.multiband.get(&id).filter(|_| !bypass);
        let inner = width - 16.;
        let mut panel = el().size(width, height).child(
            self.multiband_crossovers(id, inner)
                .absolute(8., 1.)
                .opacity(if bypass { 0.6 } else { 1. }),
        );
        let tab_width = inner / 3.;
        for (i, role) in MultibandBand::ALL.into_iter().enumerate() {
            let change = readings.map(|meter| meter[i]);
            let title = format!("Edit {} band", role.name());
            let key = format!("multiband-band-{id}-{role:?}");
            let color = self.target_tint(target(role.parameters().gain));
            let (fill, text) = if role == band {
                (color, rgb(WELL))
            } else {
                (rgb(RAISED), rgb(TEXT))
            };
            let role_page = keys(role.parameters(), page)[0].expect("each page has a parameter");
            let state = button(key, title)
                .checked(role == band)
                .size(tab_width - 2., 20.)
                .fill(fill)
                .child(small(role.name()).color(text))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.effect_pages.insert(id, target(role_page));
                });
            panel = panel
                .child(state.absolute(8. + tab_width * i as f32, 43.))
                .child(
                    change_meter(role, change, tab_width - 2., color)
                        .absolute(8. + tab_width * i as f32, 64.),
                );
        }
        let section = dropdown(
            format!("multiband-page-{id}"),
            &format!("{} band controls", band.name()),
            PAGES[page],
            (inner - 53.).min(124.),
        )
        .h(22.)
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            let mut menu = Menu::new(format!("{} band controls", band.name()));
            for (index, label) in PAGES.iter().enumerate() {
                let key = keys(params, index)[0].expect("each page has a parameter");
                menu = menu.item(
                    format!("multiband-page-{index}"),
                    *label,
                    index == page,
                    move |s, _| {
                        s.effect_pages.insert(id, target(key));
                    },
                );
            }
            menu.show(s, tx);
        });
        panel = panel
            .child(section.absolute(8., 71.))
            .child(self.multiband_solo(id, band).absolute(width - 55., 71.))
            .child(self.multiband_bypass(id, band).absolute(width - 31., 71.));
        let column = inner / 2.;
        for (i, parameter) in keys(params, page).into_iter().enumerate() {
            let Some(parameter) = parameter else { continue };
            let control = target(parameter);
            let name = match (page, i) {
                (0 | 1, 0) => "Threshold",
                (0 | 1, 1) => "Ratio",
                _ => parameter.spec().name,
            };
            let x = 8. + column * i as f32;
            panel = panel
                .child(small(name).absolute(x, 94.))
                .child(
                    self.fader("multiband", control, column - 4.)
                        .absolute(x, 106.),
                )
                .child(
                    self.timing_reading("multiband", control, column - 4.)
                        .absolute(x, 121.),
                );
        }
        panel
    }

    fn multiband_crossovers(&self, id: Id, w: f32) -> El {
        let crossovers = [
            Param::MultibandLowerCrossover,
            Param::MultibandUpperCrossover,
        ];
        let axis = |hz: f64| 3. + (w - 6.) * ((hz / 60.).ln() / 200_f64.ln()) as f32;
        let f = crossovers.map(|key| self.value(Target::Node(id, key)));
        let [lo, hi] = f.map(axis);
        let color = self.target_tint(Target::Node(id, crossovers[0]));
        let shape = Shape::new()
            .rect([0., 8., lo, 12.], rgb(SURFACE))
            .rect([lo, 8., hi - lo, 12.], rgb(RAISED))
            .rect([hi, 8., w - hi, 12.], rgb(SURFACE))
            .rect([lo - 1., 4., 2., 20.], color)
            .rect([hi - 1., 4., 2., 20.], color);
        let mut plot = el()
            .key(format!("multiband-crossovers-{id}"))
            .size(w, 39.)
            .role("group")
            .label("Multiband crossover frequencies")
            .fill(rgb(WELL))
            .clip_soft(2.)
            .child(canvas(shape).size(w, 25.));
        for (i, key) in crossovers.into_iter().enumerate() {
            let spec = key.spec();
            let left = axis(spec.min) - 3.;
            let width = axis(spec.max) - left + 3.;
            let target = Target::Node(id, key);
            let text_x = if i == 0 { 4. } else { w - 61. };
            plot = plot
                .child(self.crossover_control(target, width).absolute(left, 0.))
                .child(
                    small(format!("{:.0} Hz", f[i]))
                        .absolute(text_x, 24.)
                        .color(rgb(NEUTRAL))
                        .inert(),
                );
        }
        plot
    }

    fn multiband_solo(&self, id: Id, band: MultibandBand) -> El {
        let selection = listen(id, band);
        let active = self.effect_listen == Some(selection);
        let key = format!("multiband-solo-{id}");
        let title = if active {
            format!("Clear {} band solo", band.name())
        } else {
            format!("Solo {} band in the playback monitor", band.name())
        };
        let control = if active {
            bright_button(
                key,
                title,
                self.target_tint(Target::Node(id, band.parameters().gain)),
            )
        } else {
            button(key, title).fill(rgb(RAISED))
        };
        control
            .size(22., 22.)
            .checked(active)
            .disabled(!self.multiband_listen_enabled(id))
            .child(small("S").color(rgb(if active { WELL } else { TEXT })))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.listen_effect((s.effect_listen != Some(selection)).then_some(selection));
            })
    }

    fn multiband_bypass(&self, id: Id, band: MultibandBand) -> El {
        let target = Target::Node(id, band.parameters().bypass);
        let bypass = self.value(target) != 0.;
        let key = control_id("multiband", target);
        let title = format!(
            "{} {} band processing",
            if bypass { "Enable" } else { "Bypass" },
            band.name()
        );
        let control = if bypass {
            bright_button(key, title, self.target_tint(target))
        } else {
            button(key, title).fill(rgb(RAISED))
        };
        control
            .size(22., 22.)
            .checked(bypass)
            .child(icon(POWER, 14., rgb(if bypass { WELL } else { TEXT })))
            .child(self.curve_mark(target).absolute(12., 12.))
            .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                tx.instant();
                s.toggle(target);
            })
    }
}

fn change_meter(role: MultibandBand, value: Option<f32>, width: f32, color: rune::Color) -> El {
    let center = width * 0.5;
    let delta = value.unwrap_or_default().clamp(-RANGE, RANGE) * (center - 1.) / RANGE;
    let title = match value {
        Some(db) => format!("{} gain change {db:+.1} dB", role.name()),
        None => format!("{} gain change unavailable", role.name()),
    };
    let bar = Shape::new()
        .rect([0., 0., width, 5.], rgb(WELL))
        .rect([center.min(center + delta), 1., delta.abs(), 3.], color)
        .rect([center, 0., 1., 5.], rgb(MUTED));
    el().size(width, 5.)
        .role("img")
        .label(&title)
        .help(title)
        .child(canvas(bar).size(width, 5.))
}
