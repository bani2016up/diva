use super::small;
use crate::{Workspace, controls::control_id, menu::Menu, ui::*};
use diva_domain::{ArpeggioStyle, Command, Connection, Id, Param, Target};
use rune::{El, Shape, Tx, canvas, el};

const LEFT: f32 = 8.;
const COLUMNS: [[Param; 4]; 4] = [
    [
        Param::ArpRate,
        Param::ArpGate,
        Param::ArpRetrigger,
        Param::ArpInterval,
    ],
    [
        Param::ArpDistance,
        Param::ArpUnit,
        Param::ArpSteps,
        Param::ArpFollowScale,
    ],
    [
        Param::ArpGroove,
        Param::ArpGrooveAmount,
        Param::ArpOffset,
        Param::ArpRepeats,
    ],
    [
        Param::ArpVelocity,
        Param::ArpTarget,
        Param::ArpDecay,
        Param::ArpVelocityReset,
    ],
];

impl Workspace {
    pub(super) fn arpeggiator(
        &self,
        mut body: El,
        id: Id,
        incoming: &[&Connection],
        width: f32,
    ) -> El {
        let w = width - 2. * LEFT;
        let style = Target::Node(id, Param::ArpStyle);
        let current = self.value(style) as usize;
        let color = self.target_tint(style);
        let offset = self.value(Target::Node(id, Param::ArpOffset)).round() as usize;
        let selected = ArpeggioStyle::ALL[current];

        body = body
            .child(self.arp_style_arrow(id, -1).absolute(LEFT, 33.))
            .child(self.arp_choice(style, 162.).absolute(LEFT + 26., 33.))
            .child(self.arp_style_arrow(id, 1).absolute(LEFT + 190., 33.))
            .child(self.arp_restart(id).absolute(width - 177., 33.))
            .child(
                self.arp_choice(Target::Node(id, Param::ArpHold), 94.)
                    .absolute(width - 102., 33.),
            )
            .child(
                el().key(format!("arp-pattern-{id}"))
                    .role("img")
                    .label(format!("{} pattern preview", ArpeggioStyle::NAMES[current]))
                    .absolute(LEFT, 60.)
                    .size(w, 30.)
                    .radius(2.)
                    .fill(rgb(WELL))
                    .child(canvas(pattern_shape(selected, offset, w, color)).size(w, 30.)),
            );

        let gap = 12.;
        let column = (w - 3. * gap) / 4.;
        for (i, section) in COLUMNS.into_iter().enumerate() {
            let x = LEFT + i as f32 * (column + gap);
            for (j, param) in section.into_iter().enumerate() {
                let target = Target::Node(id, param);
                body = body.child(
                    self.arp_control(target, column)
                        .absolute(x, 101. + j as f32 * 36.),
                );
            }
        }
        let x = LEFT + column + gap;
        body = body
            .child(
                self.arp_control(Target::Node(id, Param::ArpRoot), 52.)
                    .absolute(x, 245.),
            )
            .child(
                self.arp_control(Target::Node(id, Param::ArpScale), 111.)
                    .absolute(x + 62., 245.),
            );

        let plot = (w - gap) / 2.;
        let source = incoming.first().map(|edge| edge.midi_source());
        for (i, (label, stream, key)) in [
            ("MIDI input", source, "midi-input"),
            ("MIDI output", Some(id), "midi-output"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = LEFT + i as f32 * (plot + gap);
            body = body
                .child(small(label).color(rgb(MUTED)).absolute(x, 281.))
                .child(
                    self.midi_plot(stream, plot, 24.)
                        .key(format!("{key}-{id}"))
                        .absolute(x, 297.),
                );
        }
        body
    }

    fn arp_style_arrow(&self, id: Id, direction: isize) -> El {
        let target = Target::Node(id, Param::ArpStyle);
        let (key, title, path) = if direction < 0 {
            ("previous", "Previous style", "M14 6 8 12 14 18")
        } else {
            ("next", "Next style", "M10 6 16 12 10 18")
        };
        button(format!("arp-{key}-{id}"), title)
            .size(24., 22.)
            .fill(rgb(RAISED))
            .child(icon(path, 15., self.target_tint(target)))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                let count = ArpeggioStyle::ALL.len() as isize;
                let next = (s.value(target) as isize + direction).rem_euclid(count);
                tx.instant();
                s.apply(Command::SetValue(target, next as f64));
            })
    }

    fn arp_restart(&self, id: Id) -> El {
        let cursor = self.transport.cursor;
        let active = self.status.playing
            && self.scheduled.restarts.get(&id).is_some_and(|times| {
                let before = times.partition_point(|&time| time <= cursor);
                before > 0
                    && (cursor.as_f64() - times[before - 1].as_f64())
                        * self.project().seconds_per_bar()
                        < 0.12
            });
        let restart = if active {
            "Pattern restarted"
        } else {
            "Pattern restart"
        };
        el().key(format!("arp-restart-{id}"))
            .role("status")
            .label(restart)
            .help(restart)
            .size(76., 22.)
            .child(
                el().absolute(0., 8.)
                    .size(6., 6.)
                    .radius(3.)
                    .fill(if active {
                        self.target_tint(Target::Node(id, Param::ArpRetrigger))
                    } else {
                        rgb(MUTED).alpha(0.35)
                    }),
            )
            .child(small("Restart").color(rgb(MUTED)).absolute(12., 3.))
    }

    fn arp_control(&self, target: Target, width: f32) -> El {
        let param = target.param();
        let spec = param.spec();
        if spec.choices.is_empty() {
            el().size(width, 31.)
                .child(self.parameter_label(target, width - 48.))
                .child(
                    el().absolute(width - 48., 0.)
                        .size(48., 14.)
                        .center()
                        .child(self.timing_reading("node", target, 48.)),
                )
                .child(self.fader("node", target, width).absolute(0., 14.))
        } else {
            el().size(width, 33.)
                .child(self.parameter_label(target, width))
                .child(self.arp_choice(target, width).absolute(0., 13.))
        }
    }

    fn arp_choice(&self, target: Target, width: f32) -> El {
        let param = target.param();
        let spec = param.spec();
        let current = self.value(target) as usize;
        let key = control_id("node", target);
        if spec.choices == ["Off", "On"] {
            return button(key, format!("{} · {}", spec.name, spec.choices[current]))
                .size(width, 20.)
                .fill(if current == 1 { rgb(RAISED) } else { rgb(WELL) })
                .child(
                    small(if param == Param::ArpHold {
                        format!("Hold · {}", spec.choices[current])
                    } else {
                        spec.choices[current].to_owned()
                    })
                    .color(if current == 1 {
                        self.target_tint(target)
                    } else {
                        rgb(MUTED)
                    }),
                )
                .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.toggle(target);
                });
        }
        dropdown(key, spec.name, spec.choices[current], width)
            .size(width, 22.)
            .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
            .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                let current = s.value(target) as usize;
                let mut menu = Menu::new(spec.name);
                for (i, &choice) in spec.choices.iter().enumerate() {
                    menu = menu.item(
                        format!("arp-choice-{param:?}-{i}"),
                        choice,
                        i == current,
                        move |s, _| {
                            s.apply(Command::SetValue(target, i as f64));
                        },
                    );
                }
                menu.show(s, tx);
            })
    }
}

/// Four-note model of the selected style. The full MIDI plot below shows the
/// actual pitches and the timing of the generated notes.
fn pattern_shape(style: ArpeggioStyle, offset: usize, w: f32, color: rune::Color) -> Shape {
    let order = match style {
        ArpeggioStyle::Random => vec![2, 1, 1, 3, 0, 3, 2, 0],
        ArpeggioStyle::RandomOther => vec![2, 0, 1, 3, 1, 3, 0, 2],
        ArpeggioStyle::RandomOnce => vec![2, 0, 1, 3, 2, 0, 1, 3],
        _ => style.order(4),
    };
    let chord = style == ArpeggioStyle::ChordTrigger;
    let size = if chord { 1 } else { order.len() };
    let step = (w - 8.) / size as f32;
    let mut shape = Shape::new();
    for i in 1..size {
        shape = shape.rect([4. + i as f32 * step, 2., 1., 26.], rgb(RAISED));
    }
    for i in 0..order.len() {
        let pitch = order[(i + offset) % order.len()];
        let position = if chord { 0 } else { i };
        let x = 5. + position as f32 * step;
        let y = 24. - pitch as f32 * 6.;
        shape = shape.rect(
            [x, y, (step - 5.).max(4.), 2.5],
            color.alpha(if position == 0 { 1. } else { 0.64 }),
        );
    }
    shape
}
