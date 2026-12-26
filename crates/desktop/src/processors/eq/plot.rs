use super::{GAIN_SPAN, Gesture, Mode, PITCH_SPAN, Snapshot, bounded};
use crate::{Workspace, menu::Menu, ui::*};
use diva_domain::{Command, EqBand, EqShape, Id, Node, Param, Target};
use rune::{Cursor, Drag, El, Phase, Shape, Tx, canvas, el};

const INPUT: u32 = 0x78a4d5;
const OUTPUT: u32 = 0x9aca9b;

pub(crate) fn frequency(x: f32) -> f64 {
    20. * PITCH_SPAN.powf(f64::from(x.clamp(0., 1.)))
}

fn fraction(hz: f64) -> f32 {
    ((hz / 20.).ln() / PITCH_SPAN.ln()) as f32
}

fn gain(y: f32) -> f64 {
    (0.5 - f64::from(y)) * GAIN_SPAN
}

fn position(db: f64) -> f32 {
    (0.5 - db / GAIN_SPAN).clamp(0., 1.) as f32
}

pub(crate) fn response_grid(node: &Node, value: impl Fn(Target) -> f64, steps: u16) -> Vec<f32> {
    let mut grid: Vec<_> = (0..=steps)
        .map(|i| f32::from(i) / f32::from(steps))
        .collect();
    // A narrow filter can sit between two regular log samples. Always draw
    // the band's center, including during a drag or automation sweep.
    grid.extend(node.bands.iter().map(|band| {
        fraction(value(Target::Band(node.id, band.id, Param::Frequency))).clamp(0., 1.)
    }));
    grid.sort_unstable_by(f32::total_cmp);
    grid.dedup();
    grid
}

fn curve(w: f32, h: f32, grid: &[f32], read: impl Fn(f64) -> f64) -> Vec<[f32; 2]> {
    grid.iter()
        .map(|&x| [x * w, position(read(frequency(x))) * h])
        .collect()
}

fn sketch_commands(node: Id, points: &[[f32; 2]]) -> Vec<Command> {
    let mut cells = [None; 24];
    for &[x, y] in points {
        let index = (x.clamp(0., 1.) * 23.).round() as usize;
        cells[index] = Some((x, gain(y)));
    }
    let points: Vec<_> = cells.into_iter().flatten().collect();
    let mut extrema: Vec<_> = points
        .iter()
        .enumerate()
        .filter(|&(i, &(_, level))| {
            let before = i.checked_sub(1).map_or(0., |j| points[j].1);
            let after = points.get(i + 1).map_or(0., |point| point.1);
            level.abs() >= 0.75
                && ((level >= before && level > after) || (level <= before && level < after))
        })
        .map(|(_, &point)| point)
        .collect();
    extrema.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    extrema.truncate(8);
    extrema.sort_by(|a, b| a.0.total_cmp(&b.0));
    extrema
        .into_iter()
        .map(|(x, db)| {
            Command::AddBand(
                node,
                EqBand::new(EqShape::Bell, frequency(x), bounded(Param::Gain, db)),
            )
        })
        .collect()
}

impl Workspace {
    fn eq_plot_menu(&mut self, node: Id, hz: f64, db: f64, tx: &mut Tx) {
        let mut menu = Menu::new("Add filter here");
        for shape in EqShape::ALL {
            menu = menu.item(
                format!("eq-create-{shape:?}"),
                shape.name(),
                false,
                move |s, _| {
                    let db = if shape.has_gain() {
                        bounded(Param::Gain, db)
                    } else {
                        0.
                    };
                    let filter = EqBand::new(shape, hz, db);
                    let band = filter.id;
                    if s.apply(Command::AddBand(node, filter)) {
                        s.eq.selected.clear();
                        s.select_band(band, false);
                    }
                },
            );
        }
        menu.show(self, tx);
    }

    fn eq_plot_drag(&mut self, node: Id, d: &Drag, tx: &mut Tx) {
        if self.eq.node != Some(node) || !self.eq_active(node) {
            return;
        }
        tx.instant();
        let hz = frequency(d.start_x / d.w);
        let at = [(d.start_x + d.dx) / d.w, (d.start_y + d.dy) / d.h];
        if d.phase == Phase::Down {
            self.listen_effect(None);
            let response = self.eq_response(node).gain_db(hz);
            self.eq.drag = match self.eq.mode {
                Mode::Draw => Some(Gesture::Draw(vec![at])),
                Mode::Peak => None,
                Mode::Edit => Some(Gesture::Add {
                    band: Id::new(),
                    response,
                }),
            };
            return;
        }
        if d.cancelled() {
            self.eq.drag = None;
            self.preview = None;
            self.refresh_audio();
            return;
        }
        let release = d.phase == Phase::Up;
        if self.eq.mode == Mode::Peak && release {
            if let Some(hz) = self.eq_peak(node, hz) {
                let mut filter = EqBand::new(EqShape::Bell, hz, 0.);
                filter.controls.insert(Param::EqQ, 12.);
                let id = filter.id;
                if self.apply(Command::AddBand(node, filter)) {
                    self.eq.selected.clear();
                    self.select_band(id, false);
                    self.eq.mode = Mode::Edit;
                }
            }
            return;
        }
        let command = match &mut self.eq.drag {
            Some(Gesture::Add { band, response }) => {
                let dx = d.dx.hypot(d.dy);
                let near = (position(*response) * d.h - d.start_y).abs() <= 12.;
                let double = d.clicks == 2;
                if !(double && release || near && dx >= 3.) {
                    if release {
                        self.eq.drag = None;
                        self.eq.selected.clear();
                        self.eq.focused = None;
                        if self.preview.take().is_some() {
                            self.refresh_audio();
                        }
                    }
                    return;
                }
                let requested = if double {
                    gain(at[1])
                } else {
                    -f64::from(d.dy / d.h) * GAIN_SPAN
                };
                let mut filter = EqBand::new(
                    EqShape::Bell,
                    frequency(at[0]),
                    bounded(Param::Gain, requested),
                );
                filter.id = *band;
                Command::AddBand(node, filter)
            }
            Some(Gesture::Draw(points)) => {
                if points
                    .last()
                    .is_none_or(|last| (last[0] - at[0]).hypot(last[1] - at[1]) > 0.01)
                {
                    points.push(at);
                }
                if !release {
                    return;
                }
                Command::Compound(sketch_commands(node, points))
            }
            _ => return,
        };
        let focus = match &command {
            Command::AddBand(_, band) => Some(band.id),
            Command::Compound(commands) => commands.first().and_then(|command| {
                if let Command::AddBand(_, band) = command {
                    Some(band.id)
                } else {
                    None
                }
            }),
            _ => None,
        };
        if release {
            self.eq.drag = None;
        }
        let committed = self.gesture(command, d);
        if committed && let Some(band) = focus {
            self.eq.selected.clear();
            self.select_band(band, false);
        }
    }

    fn eq_drag_band(&mut self, node: Id, band: Id, size: [f32; 2], d: &Drag, tx: &mut Tx) {
        if self.eq.node != Some(node) || !self.eq_active(node) {
            return;
        }
        tx.instant();
        if d.phase == Phase::Down {
            let extend = d.press_mods().shift;
            let deselect_on_click = extend && self.eq.selected.contains(&band);
            self.select_band(band, extend);
            let bands = self
                .eq
                .selected
                .iter()
                .map(|&id| {
                    let value = |p| self.value(Target::Band(node, id, p));
                    let shape = EqShape::from_value(value(Param::EqShape)).expect("validated EQ");
                    Snapshot {
                        id,
                        hz: value(Param::Frequency),
                        gain: shape.has_gain().then(|| value(Param::Gain)),
                        q: value(Param::EqQ),
                    }
                })
                .collect();
            self.eq.drag = Some(Gesture::Move {
                bands,
                adjust_q: d.press_mods().alt,
                deselect_on_click,
            });
            return;
        }
        let Some(Gesture::Move {
            bands,
            adjust_q,
            deselect_on_click,
        }) = &self.eq.drag
        else {
            return;
        };
        let clicked = d.dx.hypot(d.dy) < 1.;
        let deselect = d.phase == Phase::Up && clicked && *deselect_on_click && !d.cancelled();
        let mut edits = Vec::new();
        if d.dx.hypot(d.dy) >= 1. && !d.cancelled() {
            for band in bands {
                let mut set = |param, value| {
                    edits.push(Command::SetValue(
                        Target::Band(node, band.id, param),
                        bounded(param, value),
                    ))
                };
                if *adjust_q {
                    set(Param::EqQ, band.q * 2f64.powf(-f64::from(d.dy) / 55.));
                } else {
                    set(
                        Param::Frequency,
                        band.hz * PITCH_SPAN.powf(f64::from(d.dx / size[0])),
                    );
                    if let Some(gain) = band.gain {
                        set(Param::Gain, gain - f64::from(d.dy / size[1]) * GAIN_SPAN);
                    }
                }
            }
        }
        if d.phase == Phase::Up {
            self.eq.drag = None;
            if deselect {
                self.eq.selected.remove(&band);
                self.eq.focused = self.eq.selected.first().copied();
            }
        }
        if !edits.is_empty() || d.cancelled() || self.preview.is_some() {
            self.gesture(Command::Compound(edits), d);
        }
    }

    fn eq_wheel_q(&mut self, node: Id, band: Id, dy: f32, tx: &mut Tx) -> bool {
        tx.instant();
        if !self.eq.selected.contains(&band) {
            self.select_band(band, false);
        }
        let edits = self
            .eq
            .selected
            .iter()
            .map(|&id| {
                let target = Target::Band(node, id, Param::EqQ);
                let value = self.value(target) * 2f64.powf(f64::from(dy).clamp(-100., 100.) / 100.);
                Command::SetValue(target, bounded(Param::EqQ, value))
            })
            .collect();
        self.apply(Command::Compound(edits));
        true
    }

    pub(super) fn eq_plot(&self, node: &Node, w: f32, h: f32) -> El {
        let id = node.id;
        let tint = self.target_tint(Target::Node(id, Param::Bypass));
        let response = self.eq_response(id);
        let grid = response_grid(node, |target| self.eq_response_value(target), 320);
        let mut shape = Shape::new();
        let mut ticks = Vec::new();
        let tick_height = 15.;
        let frequency_y = h - tick_height;
        for (hz, title) in [
            (20., "20"),
            (50., "50"),
            (100., "100"),
            (200., "200"),
            (500., "500"),
            (1000., "1k"),
            (2000., "2k"),
            (5000., "5k"),
            (10000., "10k"),
            (20000., "20k"),
        ] {
            let x = fraction(hz) * w;
            shape = shape.rect([x.min(w - 1.), 0., 0.5, h], rgb(LINE));
            ticks.push(
                super::super::small(title)
                    .color(rgb(MUTED))
                    .absolute((x + 4.).min(w - 24.), frequency_y)
                    .inert(),
            );
        }
        for db in [-12., -6., 0., 6., 12.] {
            let y = position(db) * h;
            shape = shape.rect([0., y, w, if db == 0. { 1. } else { 0.5 }], rgb(LINE));
            ticks.push(
                super::super::small(format!("{db:+.0}"))
                    .color(rgb(MUTED))
                    .absolute(5., (y - 14.).max(0.))
                    .inert(),
            );
        }
        if let Some((input, output)) = self.eq_spectra(id) {
            for db in [-30, -60, -90] {
                let y = (-(db as f32) / 90. * h - tick_height).max(0.);
                if y + tick_height > frequency_y {
                    continue;
                }
                ticks.push(
                    super::super::small(db.to_string())
                        .color(rgb(INPUT))
                        .absolute(w - 26., y)
                        .inert(),
                );
            }
            let line = |values: &[f32]| {
                values
                    .iter()
                    .enumerate()
                    .map(|(i, db)| {
                        let x = i as f32 * w / (values.len().saturating_sub(1)).max(1) as f32;
                        let y = (-db / 90.).clamp(0., 1.) * h;
                        [x, y]
                    })
                    .collect::<Vec<_>>()
            };
            for (values, color) in [(input, INPUT), (output, OUTPUT)] {
                let points = line(values);
                if points.is_empty() {
                    continue;
                }
                let mut fill = points.clone();
                fill.extend([[w, h], [0., h]]);
                shape = shape.fill(fill, rgb(color).alpha(0.10)).stroke(
                    points,
                    1.,
                    rgb(color).alpha(0.85),
                );
            }
        }
        if let Some(band) = self.eq.focused {
            let points = curve(w, h, &grid, |hz| response.band_gain_db(band, hz));
            let mut fill = points.clone();
            fill.extend([[w, h * 0.5], [0., h * 0.5]]);
            shape = shape
                .fill(fill, tint.alpha(0.14))
                .stroke(points, 1., tint.alpha(0.4));
        }
        shape = shape.stroke(curve(w, h, &grid, |hz| response.gain_db(hz)), 2., tint);
        if let Some(Gesture::Draw(points)) = &self.eq.drag {
            shape = shape.stroke(
                points
                    .iter()
                    .map(|[x, y]| [x * w, y * h])
                    .collect::<Vec<_>>(),
                2.,
                rgb(TEXT),
            );
        }
        let mut plot = el()
            .key("eq-plot")
            .role("img")
            .label("Equalizer response, frequency in Hz, gain in dB")
            .help("Double-click to add a bell. Pull the response. Right-click for filter shapes.")
            .cursor(Cursor::Crosshair)
            .size(w, h)
            .clip_soft(2.)
            .fill(rgb(WELL))
            .child(canvas(shape).absolute(0., 0.).size(w, h).inert())
            .on_drag(move |s: &mut Workspace, d, tx| s.eq_plot_drag(id, d, tx))
            .on_secondary_press_local(move |s: &mut Workspace, p, tx| {
                s.eq_plot_menu(id, frequency(p.x / w), gain(p.y / h), tx);
            });
        for tick in ticks {
            plot = plot.child(tick);
        }
        for band in &node.bands {
            let id_band = band.id;
            let value = |p| self.value(Target::Band(id, id_band, p));
            let hz = value(Param::Frequency);
            let db = value(Param::Gain);
            let shape = EqShape::from_value(value(Param::EqShape)).expect("validated EQ");
            let x = (w * fraction(hz)).clamp(9., w - 9.);
            let y = (h * position(if shape.has_gain() { db } else { 0. })).clamp(9., h - 9.);
            let selected = self.eq.selected.contains(&id_band);
            let active = value(Param::Bypass) == 0.;
            plot = plot.child(button(format!("eq-band-{id_band}"), format!("{} · {hz:.1} Hz · {db:+.1} dB", shape.name()))
                .help("Drag frequency and gain. Shift-click to select multiple. Option-drag or scroll for Q.")
                .absolute(x - 9., y - 9.).size(18., 18.).radius(9.)
                .border(if selected { 2. } else { 1. }, tint)
                .fill(if selected && active { tint } else { rgb(BAR) })
                .opacity(if active { 1. } else { 0.55 })
                .child(el().size(4., 4.).radius(2.).fill(if selected && active { rgb(WELL) } else { tint }).inert())
                .on_drag(move |s: &mut Workspace, d, tx| s.eq_drag_band(id, id_band, [w, h], d, tx))
                .on_wheel(move |s: &mut Workspace, e, tx| s.eq_wheel_q(id, id_band, e.dy, tx))
                .on_secondary_press(move |s: &mut Workspace, _, tx| {
                    s.select_band(id_band, false);
                    let param = if shape.has_gain() { Param::Gain } else { Param::Frequency };
                    s.add_curve(Target::Band(id, id_band, param), tx);
                }));
        }
        plot
    }

    pub(super) fn eq_legend(&self, id: Id) -> El {
        let mut legend = el().size(320., 18.).child(
            super::super::small("Response · dB")
                .absolute(0., 2.)
                .color(self.target_tint(Target::Node(id, Param::Bypass))),
        );
        if self.eq_spectra(id).is_some() {
            legend = legend
                .child(
                    super::super::small("Input · dBFS")
                        .absolute(86., 2.)
                        .color(rgb(INPUT)),
                )
                .child(
                    super::super::small("Output · dBFS")
                        .absolute(171., 2.)
                        .color(rgb(OUTPUT)),
                );
        } else {
            legend = legend.child(
                super::super::small("Spectrum unavailable")
                    .absolute(86., 2.)
                    .color(rgb(MUTED)),
            );
        }
        legend
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diva_domain::{Effect, NodeKind};

    #[test]
    fn response_grid_samples_a_narrow_band_between_regular_points() {
        let mut node = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
        let hz = frequency(129.5 / 320.);
        node.bands.push(EqBand::new(EqShape::Bell, hz, -9.));
        let grid = response_grid(&node, |_| hz, 320);
        assert!(grid.iter().any(|&x| (frequency(x) - hz).abs() < 0.0001));
        assert_eq!(grid.len(), 322);
    }
}
