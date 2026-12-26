use super::small;
use crate::{Workspace, controls::parameter_value, menu::Menu, ui::*};
use diva_domain::{Command, LfoShape, ModulationRange, Node, Param, Target};
use rune::{El, LineCap, Shape, Tx, canvas, el};

pub(crate) const LFO_DESTINATION_HEIGHT: f32 = 18.;

fn waveform(w: f32, h: f32, shape: LfoShape, range: ModulationRange, phase: f64) -> Shape {
    let point = |fraction: f64, sample: f64| {
        let scale = (sample - range.min()) / (1. - range.min());
        [
            6. + fraction as f32 * (w - 12.),
            h - 6. - scale as f32 * (h - 12.),
        ]
    };
    let mid = point(0., 0.)[1];
    let [x, y] = point(phase, shape.sample(phase, range));
    let end = 1_f64.next_down();
    let mut points = Vec::with_capacity(66);
    for step in 0..64 {
        let fraction = f64::from(step) / 64.;
        if step == 32 && shape == LfoShape::Square {
            points.push(point(fraction, shape.sample(fraction.next_down(), range)));
        }
        points.push(point(fraction, shape.sample(fraction, range)));
    }
    points.push(point(1., shape.sample(end, range)));
    Shape::new()
        .rect([6., mid, w - 12., 1.], rgb(LINE))
        .stroke(points, 1.5, rgb(MODULATION))
        .line([x, 3.], [x, h - 3.], 1., LineCap::Butt, rgb(NEUTRAL))
        .rect([x - 2., y - 2., 4., 4.], rgb(MODULATION))
}

impl Workspace {
    pub(super) fn lfo_view(&self, mut body: El, node: &Node, w: f32) -> El {
        let id = node.id;
        let rate = Target::Node(id, Param::LfoRate);
        let shift = Target::Node(id, Param::LfoPhase);
        let shape = Target::Node(id, Param::LfoShape);
        let polarity = Target::Node(id, Param::LfoPolarity);
        let wave = LfoShape::from_control(self.value(shape));
        let mode = polarity.param().spec().choices[self.value(polarity) as usize];
        let range = ModulationRange::lfo_polarity(self.value(polarity));
        let phase = self
            .status
            .lfo_phases
            .get(&id)
            .copied()
            .filter(|_| self.status.playing)
            .unwrap_or_else(|| (self.value(shift) / 360.).fract());
        let plot_w = w - 16.;
        let plot_h = 53.;
        let title = format!("{} · {mode}", LfoShape::CHOICES[wave as usize]);
        let phase_degrees = (phase * 360.).floor() as u16;
        body = body
            .child(self.lfo_shape_picker(shape, wave, 135.).absolute(8., 33.))
            .child(
                button(
                    format!("node-{id}-LfoPolarity"),
                    format!("Polarity · {mode}"),
                )
                .absolute(151., 33.)
                .size(w - 159., 28.)
                .fill(rgb(WELL))
                .child(label(mode).color(self.target_tint(polarity)))
                .child(self.curve_mark(polarity).absolute(w - 173., 2.))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.toggle(polarity);
                })
                .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(polarity, tx)),
            )
            .child(
                el().key(format!("lfo-waveform-{id}"))
                    .role("img")
                    .label(&title)
                    .absolute(8., 65.)
                    .size(plot_w, plot_h)
                    .radius(2.)
                    .fill(rgb(WELL))
                    .child(
                        canvas(waveform(plot_w, plot_h, wave, range, phase)).size(plot_w, plot_h),
                    ),
            )
            .child(
                small(format!("Phase {phase_degrees}°"))
                    .key(format!("lfo-current-phase-{id}"))
                    .absolute(8., 121.)
                    .color(rgb(MODULATION))
                    .help("Phase restarts from the offset on play, seek and each loop pass."),
            )
            .child(
                small("Modulation out")
                    .absolute(w - 87., 121.)
                    .color(rgb(MUTED)),
            )
            .child(self.parameter_label(rate, 45.).absolute(8., 140.))
            .child(self.timing_reading("node", rate, 66.).absolute(51., 140.))
            .child(self.fader("node", rate, 109.).absolute(8., 155.))
            .child(self.compact_range(shift, w - 138.).absolute(130., 139.));

        let project = self.project();
        let mut routes = project
            .connections
            .iter()
            .filter_map(|edge| Some((edge, edge.target?)))
            .filter(|(edge, _)| edge.from == id)
            .peekable();
        if routes.peek().is_none() {
            return body.child(
                small("No destinations")
                    .absolute(8., 180.)
                    .color(rgb(MUTED)),
            );
        }
        for (index, (edge, target)) in routes.enumerate() {
            let route = edge.id;
            let destination = &project.node(edge.to).expect("validated destination").name;
            let name = format!("{destination} · {}", self.modulation_target_title(target));
            let y = 179. + index as f32 * LFO_DESTINATION_HEIGHT;
            let depth = parameter_value(
                Param::Depth,
                self.value(Target::Connection(route, Param::Depth)),
            );
            body = body.child(
                button(
                    format!("lfo-destination-{route}"),
                    format!("{name} · {depth}"),
                )
                .absolute(8., y)
                .size(plot_w, LFO_DESTINATION_HEIGHT - 2.)
                .fill(rgb(WELL))
                .child(small(name).absolute(5., 1.).w(plot_w - 59.))
                .child(
                    small(depth)
                        .absolute(plot_w - 49., 1.)
                        .color(rgb(MODULATION)),
                )
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.inspect(Some(route));
                }),
            );
        }
        body
    }

    fn lfo_shape_picker(&self, target: Target, wave: LfoShape, width: f32) -> El {
        let selection = wave as usize;
        dropdown(
            format!("node-{}-LfoShape", target.owner()),
            "Waveform",
            LfoShape::CHOICES[selection],
            width,
        )
        .child(self.curve_mark(target).absolute(width - 31., 8.))
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            let mut menu = Menu::new("Waveform");
            for (index, label) in LfoShape::CHOICES.into_iter().enumerate() {
                menu = menu.item(
                    format!("lfo-shape-{index}"),
                    label,
                    index == selection,
                    move |s, _| {
                        s.apply(Command::SetValue(target, index as f64));
                    },
                );
            }
            menu.show(s, tx);
        })
    }
}
