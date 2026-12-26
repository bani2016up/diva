//! On-canvas EQ editing. Every persistent change uses a stable band target.

mod plot;
use crate::{Workspace, controls::parameter_value, layout::Layout, menu::Menu, ui::*};
use diva_domain::{Command, Effect, EqShape, Id, NodeKind, Param, Target};
use diva_engine::{Analysis, EffectListen, EqResponse};
pub(crate) use plot::{frequency as display_hz, response_grid};
use rune::{Drag, El, Phase, Tx, el};
use std::collections::BTreeSet;

const INSPECTOR: f32 = 234.;
const PITCH_SPAN: f64 = 1000.;
const GAIN_SPAN: f64 = 36.;

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Edit,
    Peak,
    Draw,
}

#[derive(Default)]
pub struct Editor {
    node: Option<Id>,
    selected: BTreeSet<Id>,
    focused: Option<Id>,
    mode: Mode,
    drag: Option<Gesture>,
}

struct Snapshot {
    id: Id,
    hz: f64,
    gain: Option<f64>,
    q: f64,
}

enum Gesture {
    Add {
        band: Id,
        response: f64,
    },
    Move {
        bands: Vec<Snapshot>,
        adjust_q: bool,
        deselect_on_click: bool,
    },
    Draw(Vec<[f32; 2]>),
}

fn bounded(param: Param, value: f64) -> f64 {
    let spec = param.spec();
    value.clamp(spec.min, spec.max)
}

impl Workspace {
    pub fn open_eq(&mut self, node: Id, tx: &mut Tx) {
        self.close_eq(tx);
        self.eq.node = Some(node);
        self.send_audio(crate::audio::Request::Analysis(Analysis::Equalizer(node)));
        tx.instant();
    }

    pub fn close_eq(&mut self, tx: &mut Tx) -> bool {
        if self.eq.node.is_none() {
            return false;
        }
        let editing = self.eq.drag.is_some() || self.effect_listen.is_some();
        self.eq = Editor::default();
        self.listen_effect(None);
        self.send_audio(crate::audio::Request::Analysis(Analysis::All));
        if editing {
            self.preview = None;
            self.refresh_audio();
        }
        tx.cancel_pointer();
        tx.instant();
        true
    }

    pub fn reconcile_eq(&mut self) {
        let Some(id) = self.eq.node else {
            return;
        };
        if !self.eq_active(id) {
            let editing = self.eq.drag.is_some()
                || self.effect_listen.is_some_and(|listen| listen.node == id);
            self.eq = Editor::default();
            self.listen_effect(None);
            self.send_audio(crate::audio::Request::Analysis(Analysis::All));
            if editing && self.preview.take().is_some() {
                self.refresh_audio();
            }
            return;
        }
        let node = self.project().node(id).expect("active EQ");
        let bands: BTreeSet<_> = node.bands.iter().map(|band| band.id).collect();
        self.eq.selected.retain(|id| bands.contains(id));
        if self.eq.focused.is_some_and(|id| !bands.contains(&id)) {
            self.eq.focused = self.eq.selected.first().copied();
        }
    }

    pub fn eq_open(&self) -> bool {
        self.eq.node.is_some_and(|id| self.eq_active(id))
    }

    fn eq_active(&self, id: Id) -> bool {
        self.project().node(id).is_some_and(|node| match node.kind {
            NodeKind::Effect(Effect::Eq) => true,
            NodeKind::Splitter => {
                Effect::from_value(self.value(Target::Node(id, Param::Effect))) == Some(Effect::Eq)
            }
            _ => false,
        })
    }

    fn eq_reading(&self, id: Id) -> Option<&diva_engine::EqReading> {
        self.status
            .equalizer
            .as_ref()
            .filter(|reading| reading.node == id)
    }

    fn eq_spectra(&self, id: Id) -> Option<(&[f32], &[f32])> {
        let reading = self.eq_reading(id)?;
        (!reading.input_db.is_empty() && !reading.output_db.is_empty())
            .then_some((&reading.input_db, &reading.output_db))
    }

    fn eq_movement(&self, id: Id, band: Id) -> f64 {
        self.eq_reading(id)
            .and_then(|reading| reading.movement_db.get(&band))
            .map_or(0., |&db| f64::from(db))
    }

    fn eq_peak(&self, id: Id, wanted: f64) -> Option<f64> {
        self.eq_reading(id)?
            .peaks
            .iter()
            .map(|peak| {
                (
                    f64::from(peak.hz),
                    (f64::from(peak.hz) / wanted).log2().abs(),
                )
            })
            .filter(|&(_, distance)| distance < 0.18)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(hz, _)| hz)
    }

    pub fn eq_response_value(&self, target: Target) -> f64 {
        // The modulation snapshot contains the final physical value shared by
        // every cable targeting this control. Fields still edit the base lane.
        if self.status.playing
            && !self.status.modulation.is_empty()
            && let Some(value) = self
                .project()
                .connections
                .iter()
                .filter(|connection| connection.target == Some(target))
                .find_map(|connection| {
                    self.status
                        .modulation
                        .get(&connection.id)
                        .map(|reading| reading.value)
                })
        {
            return value;
        }
        self.value(target)
    }

    pub fn eq_response(&self, id: Id) -> EqResponse {
        let node = self.project().node(id).expect("EQ node");
        let rate = self
            .status
            .device
            .as_ref()
            .map_or(48_000, |device| device.rate.max(1));
        EqResponse::new(
            node,
            rate,
            |target| self.eq_response_value(target),
            |band| self.eq_movement(id, band),
        )
    }

    fn select_band(&mut self, id: Id, extend: bool) {
        self.listen_effect(None);
        if !extend && !self.eq.selected.contains(&id) {
            self.eq.selected.clear();
        }
        self.eq.selected.insert(id);
        self.eq.focused = Some(id);
    }

    pub fn delete_eq_selection(&mut self) -> bool {
        let Some(node) = self.eq.node else {
            return false;
        };
        if self.eq.selected.is_empty() || !self.eq_active(node) {
            return false;
        }
        self.listen_effect(None);
        self.apply(Command::Compound(
            self.eq
                .selected
                .iter()
                .map(|&id| Command::DeleteBand(node, id))
                .collect(),
        ))
    }

    fn bypass_eq_selection(&mut self, node: Id) {
        let enabled = self
            .eq
            .selected
            .iter()
            .any(|&id| self.value(Target::Band(node, id, Param::Bypass)) == 0.);
        self.apply(Command::Compound(
            self.eq
                .selected
                .iter()
                .map(|&id| {
                    Command::SetValue(
                        Target::Band(node, id, Param::Bypass),
                        if enabled { 1. } else { 0. },
                    )
                })
                .collect(),
        ));
    }

    fn eq_set_selected(&mut self, node: Id, param: Param, value: f64) {
        self.apply(Command::Compound(
            self.eq
                .selected
                .iter()
                .map(|&id| Command::SetValue(Target::Band(node, id, param), value))
                .collect(),
        ));
    }

    fn eq_entry(&self, target: Target, title: &str, width: f32) -> El {
        let param = target.param();
        let value = self.value(target);
        let value_x = (width - 72.).max(46.);
        let description = format!(
            "{title} · {} · Right-click for automation",
            parameter_value(param, value)
        );
        button(format!("eq-entry-{param:?}"), description)
            .size(width, 26.)
            .fill(rgb(RAISED))
            .child(super::small(title).absolute(6., 6.).color(rgb(MUTED)))
            .child(
                mono(parameter_value(param, value))
                    .absolute(value_x, 6.)
                    .w(width - value_x - 6.),
            )
            .child(self.curve_mark(target).absolute(width - 13., 1.))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                s.ask(
                    param.spec().name,
                    value.to_string(),
                    tx,
                    move |s, text, _| {
                        let parsed = text
                            .parse::<f64>()
                            .ok()
                            .filter(|v| param.spec().accepts(*v));
                        if let Some(value) = parsed {
                            if let Target::Band(node, _, _) = target {
                                s.eq_set_selected(node, param, value);
                            } else {
                                s.apply(Command::SetValue(target, value));
                            }
                        } else {
                            s.notice = Some(format!(
                                "Enter a value between {} and {}.",
                                param.spec().min,
                                param.spec().max
                            ));
                        }
                    },
                );
            })
            .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
    }

    fn eq_shape_menu(&mut self, node: Id, selected: EqShape, tx: &mut Tx) {
        let mut menu = Menu::new("Filter shape");
        for shape in EqShape::ALL {
            menu = menu.item(
                format!("eq-shape-{shape:?}"),
                shape.name(),
                shape == selected,
                move |s, _| {
                    s.eq_set_selected(node, Param::EqShape, shape as u8 as f64);
                },
            );
        }
        menu.show(self, tx);
    }

    fn eq_slope_menu(&mut self, node: Id, selected: f64, tx: &mut Tx) {
        let mut menu = Menu::new("Cut slope");
        for (index, label) in Param::EqSlope.spec().choices.iter().enumerate() {
            menu = menu.item(
                format!("eq-slope-{index}"),
                *label,
                selected == index as f64,
                move |s, _| {
                    s.eq_set_selected(node, Param::EqSlope, index as f64);
                },
            );
        }
        menu.show(self, tx);
    }

    fn eq_band_menu(&mut self, node: Id, tx: &mut Tx) {
        let Some(current) = self.project().node(node) else {
            return;
        };
        let mut menu = Menu::new("EQ bands");
        for (index, band) in current.bands.iter().enumerate() {
            let id = band.id;
            let value = |param| self.value(Target::Band(node, id, param));
            let shape = EqShape::from_value(value(Param::EqShape)).expect("validated EQ");
            let title = format!(
                "{} · {} · {}",
                index + 1,
                shape.name(),
                parameter_value(Param::Frequency, value(Param::Frequency))
            );
            menu = menu.item(
                format!("eq-choose-{id}"),
                title,
                self.eq.focused == Some(id),
                move |s, _| {
                    s.eq.selected.clear();
                    s.select_band(id, false);
                },
            );
        }
        menu.show(self, tx);
    }

    fn eq_listen(&mut self, node: Id, band: Id, width: f32, d: &Drag, tx: &mut Tx) {
        if self.eq.node != Some(node) {
            return;
        }
        let target = Target::Band(node, band, Param::Frequency);
        let listen = Some(EffectListen {
            node,
            effect: Effect::Eq,
            band: Some(band),
        });
        tx.instant();
        match d.phase {
            Phase::Down => self.listen_effect(listen),
            Phase::Move if self.effect_listen == listen => {
                if let Some(hz) = self.session.project().value(target, self.transport.cursor) {
                    self.gesture(
                        Command::SetValue(
                            target,
                            bounded(
                                Param::Frequency,
                                hz * PITCH_SPAN.powf(f64::from(d.dx / width)),
                            ),
                        ),
                        d,
                    );
                }
            }
            Phase::Up => {
                self.listen_effect(None);
                if self.preview.take().is_some() {
                    self.refresh_audio();
                }
            }
            Phase::Move => {}
        }
    }

    fn eq_inspector(&self, id: Id, plot_width: f32) -> El {
        let pane = el().size(INSPECTOR, 110.);
        let Some(band) = self.eq.focused else {
            return pane
                .child(label("Double-click to add a bell").absolute(8., 2.))
                .child(
                    super::small("Pull the response to shape it")
                        .absolute(8., 22.)
                        .color(rgb(MUTED)),
                );
        };
        let target = move |param| Target::Band(id, band, param);
        let value = |param| self.value(target(param));
        let shape = EqShape::from_value(value(Param::EqShape)).expect("validated EQ");
        let bypassed = value(Param::Bypass) == 1.;
        let listening = self
            .effect_listen
            .is_some_and(|active| active.node == id && active.band == Some(band));
        let tint = self.target_tint(target(Param::Frequency));
        let mut pane = pane
            .child(
                dropdown("eq-shape", "Filter shape", shape.name(), 113.)
                    .absolute(0., 0.)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| s.eq_shape_menu(id, shape, tx))
                    .on_secondary_press(move |s: &mut Workspace, _, tx| {
                        s.add_curve(target(Param::EqShape), tx)
                    }),
            )
            .child(
                button(
                    "eq-solo",
                    "Hold to isolate this band. Drag horizontally to sweep",
                )
                .absolute(119., 0.)
                .size(49., 28.)
                .fill(if listening { tint } else { rgb(RAISED) })
                .child(label("Solo").color(if listening { rgb(WELL) } else { rgb(TEXT) }))
                .on_drag(move |s: &mut Workspace, d, tx| s.eq_listen(id, band, plot_width, d, tx)),
            )
            .child(
                button("eq-band-bypass", "Bypass selected bands")
                    .absolute(174., 0.)
                    .size(28., 28.)
                    .fill(rgb(RAISED))
                    .child(icon(POWER, 15., if bypassed { rgb(MUTED) } else { tint }))
                    .on_press(move |s: &mut Workspace| s.bypass_eq_selection(id))
                    .on_secondary_press(move |s: &mut Workspace, _, tx| {
                        s.add_curve(target(Param::Bypass), tx)
                    }),
            )
            .child(
                button("eq-delete", "Delete selected bands")
                    .absolute(208., 0.)
                    .size(26., 28.)
                    .fill(rgb(RAISED))
                    .child(icon("M5 6h14m-11 0 1 14h6l1-14m-6-2h4", 17., rgb(MUTED)))
                    .on_press(|s: &mut Workspace| {
                        s.delete_eq_selection();
                    }),
            )
            .child(
                self.eq_entry(target(Param::Frequency), "Freq", 114.)
                    .absolute(0., 33.),
            )
            .child(
                self.eq_entry(target(Param::EqQ), "Q", 114.)
                    .absolute(120., 33.),
            );
        if shape.has_gain() {
            let movement = self.eq_movement(id, band);
            let reading = format!("{movement:+.1} dB");
            pane = pane
                .child(
                    self.eq_entry(target(Param::Gain), "Gain", 114.)
                        .absolute(0., 63.),
                )
                .child(
                    self.eq_entry(target(Param::EqRange), "Range", 114.)
                        .absolute(120., 63.),
                )
                .child(
                    self.eq_entry(target(Param::EqThreshold), "Thresh", 114.)
                        .absolute(0., 93.),
                )
                .child(
                    el().key("eq-dynamic-movement")
                        .label(format!("Gain change {reading}"))
                        .absolute(120., 93.)
                        .size(114., 26.)
                        .radius(2.)
                        .fill(rgb(WELL))
                        .child(super::small("Δ gain").absolute(6., 6.).color(rgb(MUTED)))
                        .child(mono(reading).absolute(47., 6.).color(tint)),
                );
        } else if shape.is_cut() {
            let slope = value(Param::EqSlope);
            pane = pane.child(
                dropdown(
                    "eq-slope",
                    "Cut slope",
                    parameter_value(Param::EqSlope, slope),
                    114.,
                )
                .absolute(0., 63.)
                .on_press(move |s: &mut Workspace, tx: &mut Tx| s.eq_slope_menu(id, slope, tx))
                .on_secondary_press(move |s: &mut Workspace, _, tx| {
                    s.add_curve(target(Param::EqSlope), tx)
                }),
            );
        }
        pane
    }

    pub fn eq_editor(&self, layout: Layout) -> Option<El> {
        let id = self.eq.node?;
        let node = self.project().node(id)?;
        if !self.eq_active(id) {
            return None;
        }
        let w = (layout.width - 36.).min(1080.);
        let h = (layout.canvas_height() - 12.).clamp(164., 430.);
        let pw = w - INSPECTOR - 42.;
        let ph = h - 78.;
        let x = (layout.width - w) * 0.5;
        let y = crate::layout::TOOLBAR + (layout.canvas_height() - h) * 0.5;
        let count = node.bands.len();
        let band_label = match self.eq.selected.len() {
            selected if selected > 1 => format!("{selected} selected"),
            _ => count_label(count, "band", "bands"),
        };
        let mut panel = el()
            .key("eq-editor")
            .role("group")
            .label("Graphical equalizer")
            .absolute(x, y)
            .size(w, h)
            .fill(rgb(BAR))
            .radius(6.)
            .border(1., rgb(LINE))
            .shadow(8., 24., rune::Color::BLACK.alpha(0.55))
            .child(label(&node.name).absolute(12., 11.).w(158.))
            .child(super::small("EQ").absolute(175., 12.).color(rgb(MUTED)))
            .child(self.eq_plot(node, pw, ph).absolute(11., 37.))
            .child(self.eq_legend(id).absolute(376., 10.))
            .child(self.eq_inspector(id, pw).absolute(w - INSPECTOR - 11., 37.))
            .child(
                dropdown("eq-band-menu", "Select band", band_label, 100.)
                    .absolute(w - 148., 5.)
                    .disabled(count == 0)
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| s.eq_band_menu(id, tx)),
            )
            .child(
                tool("eq-close", "Close equalizer", CLOSE, false)
                    .absolute(w - 40., 5.)
                    .on_press(|s: &mut Workspace, tx: &mut Tx| {
                        s.close_eq(tx);
                    }),
            );
        for (mode, key, title, description, x, width) in [
            (
                Mode::Edit,
                "eq-mode-edit",
                "Edit",
                "Edit EQ bands",
                212.,
                47.,
            ),
            (
                Mode::Peak,
                "eq-mode-peak",
                "Peak",
                "Pick a measured peak with a narrow bell",
                263.,
                47.,
            ),
            (
                Mode::Draw,
                "eq-mode-draw",
                "Draw",
                "Draw a broad response to create control bands",
                314.,
                47.,
            ),
        ] {
            panel = panel.child(
                button(key, description)
                    .absolute(x, 6.)
                    .size(width, 26.)
                    .fill(rgb(if self.eq.mode == mode { ACTIVE } else { RAISED }))
                    .child(label(title).color(rgb(if self.eq.mode == mode {
                        ACCENT
                    } else {
                        TEXT
                    })))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.eq.mode = mode;
                        s.listen_effect(None);
                    }),
            );
        }
        let frequency_width = 134.;
        let group_width = 30. + frequency_width + 7.;
        let cut_x = 11.;
        let shelf_x = cut_x + group_width;
        for (x, param, bypass, title) in [
            (cut_x, Param::LowCut, Param::EqCutBypass, "Low cut"),
            (
                shelf_x,
                Param::ShelfFrequency,
                Param::EqShelfBypass,
                "Shelf Hz",
            ),
        ] {
            let target = Target::Node(id, bypass);
            panel = panel
                .child(
                    button(
                        format!("eq-fixed-{bypass:?}"),
                        format!("Toggle original {title}"),
                    )
                    .absolute(x, h - 32.)
                    .size(27., 26.)
                    .fill(rgb(RAISED))
                    .child(icon(
                        POWER,
                        14.,
                        rgb(if self.value(target) == 1. {
                            MUTED
                        } else {
                            ACCENT
                        }),
                    ))
                    .on_press(move |s: &mut Workspace| s.toggle(target))
                    .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx)),
                )
                .child(
                    self.eq_entry(Target::Node(id, param), title, frequency_width)
                        .absolute(x + 30., h - 32.),
                );
        }
        Some(
            panel.child(
                self.eq_entry(Target::Node(id, Param::HighShelf), "Shelf", 109.)
                    .absolute(shelf_x + group_width, h - 32.),
            ),
        )
    }
}
