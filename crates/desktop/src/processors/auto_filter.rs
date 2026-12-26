use super::small;
use crate::{
    Workspace,
    controls::{control_id, parameter_value},
    menu::Menu,
    ui::*,
};
use diva_domain::{Command, Id, ModulationRange, NodeKind, Param, Target};
use diva_engine::AutoFilterResponse;
use rune::{El, LineCap, Shape, Tx, canvas, el};

impl Workspace {
    pub(super) fn auto_filter_panel(&self, id: Id, width: f32, height: f32) -> El {
        let w = width - 16.;
        let compact = width < 200.;
        let column = (w - 8.) / 2.;
        let type_width = if compact { w - 66. } else { column };
        let plot_height = (height - 109.).clamp(34., 66.);
        let range_y = 32. + plot_height;
        let plot_body = if compact {
            plot_height
        } else {
            plot_height - 12.
        };
        let rate = self.playback_rate().unwrap_or(48_000);
        let target = |key| Target::Node(id, key);
        let bypass = self.value(target(Param::Bypass)) != 0.;
        let active = self
            .status
            .auto_filters
            .get(&id)
            .copied()
            .filter(|_| self.status.playing && !bypass);
        let response = active
            .unwrap_or_else(|| AutoFilterResponse::from_controls(|key| self.value(target(key))));
        let cutoff = AutoFilterResponse::limit_cutoff(rate, response.cutoff_hz());
        let range = self.auto_filter_range(target(Param::AutoFilterCutoff), rate);
        let plot_name = if bypass {
            "Auto Filter response · Bypassed".into()
        } else {
            format!("Auto Filter small-signal response · {cutoff:.0} Hz")
        };
        let maximum = (0.49 * f64::from(rate)).min(20_000.);
        let help = format!(
            "Log frequency axis · 20 Hz to {:.0} Hz · −36 to +18 dB · Drive harmonics depend on input level.",
            maximum
        );
        let mut panel = el()
            .size(width, height)
            .child(
                self.auto_filter_choice(target(Param::AutoFilterResponse), type_width)
                    .absolute(8., 0.),
            )
            .child(
                self.auto_filter_choice(target(Param::AutoFilterSlope), w - 8. - type_width)
                    .absolute(16. + type_width, 0.),
            )
            .child(
                el().key(format!("auto-filter-response-{id}"))
                    .role("img")
                    .label(&plot_name)
                    .help(help)
                    .absolute(8., 30.)
                    .size(w, plot_height)
                    .radius(2.)
                    .fill(rgb(WELL))
                    .child(
                        canvas(response_plot(
                            w,
                            plot_body,
                            response,
                            rate,
                            range,
                            bypass,
                            self.target_tint(target(Param::AutoFilterCutoff)),
                        ))
                        .size(w, plot_body)
                        .inert(),
                    ),
            );
        if !compact {
            let ticks = [(20., "20 Hz"), (200., "200"), (2000., "2k")];
            for (frequency, label) in ticks {
                let x =
                    12. + (w - 8.) * (frequency / 20_f64).ln() as f32 / (maximum / 20.).ln() as f32;
                panel = panel.child(
                    small(label)
                        .absolute(x, 30. + plot_body - 1.)
                        .color(rgb(MUTED))
                        .inert(),
                );
            }
            panel = panel.child(
                small(format!("{:.0}k", maximum / 1000.))
                    .absolute(w - 12., 30. + plot_body - 1.)
                    .color(rgb(MUTED))
                    .inert(),
            );
        }
        if let Some([low, high]) = range {
            let name = format!("Modulated cutoff range · {low:.0}–{high:.0} Hz");
            let text = if compact {
                format!("{low:.0}–{high:.0} Hz")
            } else {
                format!("{cutoff:.0} Hz · Range {low:.0}–{high:.0} Hz")
            };
            panel = panel.child(
                small(text)
                    .key(format!("auto-filter-range-{id}"))
                    .role("text")
                    .label(&name)
                    .help(name)
                    .absolute(8., range_y)
                    .color(rgb(MODULATION)),
            );
        } else if !compact {
            panel = panel.child(
                small("Connect LFO or Envelope Follower to Cutoff")
                    .absolute(8., range_y)
                    .color(rgb(MUTED)),
            );
        }

        for (index, (key, name)) in [
            (Param::AutoFilterCutoff, "Cut"),
            (Param::AutoFilterResonance, "Res"),
            (Param::AutoFilterDrive, "Drive"),
            (Param::AutoFilterBlend, "Blend"),
        ]
        .into_iter()
        .enumerate()
        {
            let target = target(key);
            let x = 8. + (index % 2) as f32 * (column + 8.);
            let y = range_y + 13. + (index / 2) as f32 * 25.;
            let control = if compact {
                let value = self.value(target);
                let text = format!("{name} {}", parameter_value(key, value));
                el().size(column, 29.)
                    .child(small(text))
                    .child(self.fader("node", target, column).absolute(0., 12.))
            } else {
                self.compact_range(target, column)
            };
            panel = panel.child(control.absolute(x, y));
        }
        panel
    }

    fn auto_filter_choice(&self, target: Target, width: f32) -> El {
        let spec = target.param().spec();
        let selection = self.value(target) as usize;
        dropdown(
            control_id("node", target),
            spec.name,
            spec.choices[selection],
            width,
        )
        .child(self.curve_mark(target).absolute(width - 23., 3.))
        .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(target, tx))
        .on_press(move |s: &mut Workspace, tx: &mut Tx| {
            let menu = spec.choices.iter().enumerate().fold(
                Menu::new(spec.name),
                |menu, (index, choice)| {
                    menu.item(
                        format!("auto-filter-{:?}-{index}", target.param()),
                        *choice,
                        selection == index,
                        move |s, _| {
                            s.apply(Command::SetValue(target, index as f64));
                        },
                    )
                },
            );
            menu.show(s, tx);
        })
    }

    fn auto_filter_range(&self, target: Target, rate: u32) -> Option<[f64; 2]> {
        let mut edges = self
            .project()
            .connections
            .iter()
            .filter(|edge| edge.target == Some(target))
            .peekable();
        edges.peek()?;
        let mut bounds = [0.; 2];
        let mut base = self.value(target);
        for edge in edges {
            let (range, depth) = if self.status.playing
                && let Some(reading) = self.status.modulation.get(&edge.id)
            {
                base = reading.base;
                (reading.range, reading.depth)
            } else {
                let source = self.project().node(edge.from)?;
                let range = match source.kind {
                    NodeKind::Lfo => ModulationRange::lfo_polarity(
                        self.value(Target::Node(source.id, Param::LfoPolarity)),
                    ),
                    NodeKind::EnvelopeFollower => ModulationRange::from_bipolar(
                        self.value(Target::Node(source.id, Param::FollowerPolarity)) == 1.,
                    ),
                    _ => source.modulation_range()?,
                };
                (range, self.value(Target::Connection(edge.id, Param::Depth)))
            };
            let start = range.min() * depth;
            bounds[0] += start.min(depth);
            bounds[1] += start.max(depth);
        }
        let spec = target.param().spec();
        Some(
            bounds
                .map(|offset| AutoFilterResponse::limit_cutoff(rate, spec.modulated(base, offset))),
        )
    }
}

fn response_plot(
    width: f32,
    height: f32,
    response: AutoFilterResponse,
    rate: u32,
    range: Option<[f64; 2]>,
    bypass: bool,
    tint: rune::Color,
) -> Shape {
    let margin = 4.;
    let span = width - 2. * margin;
    let lo = 20_f64;
    let hi = 20_000_f64.min(0.49 * f64::from(rate));
    let octaves = (hi / lo).ln();
    let x = |hz: f64| margin + span * ((hz / lo).ln() / octaves).clamp(0., 1.) as f32;
    let y = |db: f64| margin + (height - 2. * margin) * ((18. - db) / 54.).clamp(0., 1.) as f32;
    let mut shape = Shape::new();
    if let Some([low, high]) = range {
        let start = x(low);
        shape = shape.rect(
            [
                start,
                margin,
                (x(high) - start).max(1.),
                height - 2. * margin,
            ],
            rgb(MODULATION).alpha(0.18),
        );
    }
    for hz in [50., 100., 500., 1000., 5000., 10_000.] {
        if hz < hi {
            shape = shape.line(
                [x(hz), margin],
                [x(hz), height - margin],
                1.,
                LineCap::Butt,
                rgb(SURFACE),
            );
        }
    }
    for db in [-24., -12., 0., 12.] {
        shape = shape.line(
            [margin, y(db)],
            [width - margin, y(db)],
            1.,
            LineCap::Butt,
            rgb(if db == 0. { LINE } else { SURFACE }),
        );
    }
    if bypass {
        return shape.line(
            [margin, y(0.)],
            [width - margin, y(0.)],
            1.5,
            LineCap::Butt,
            rgb(NEUTRAL),
        );
    }
    let cutoff = AutoFilterResponse::limit_cutoff(rate, response.cutoff_hz());
    let mut frequencies: Vec<_> = (0..=96)
        .map(|i| lo * (octaves * f64::from(i) / 96.).exp())
        .collect();
    if (lo..hi).contains(&cutoff) {
        frequencies.push(cutoff);
        frequencies.sort_unstable_by(f64::total_cmp);
    }
    shape
        .line(
            [x(cutoff), margin],
            [x(cutoff), height - margin],
            1.,
            LineCap::Butt,
            if range.is_some() {
                rgb(MODULATION)
            } else {
                rgb(NEUTRAL)
            },
        )
        .stroke(
            frequencies
                .into_iter()
                .map(|hz| [x(hz), y(response.magnitude_db(rate, hz))])
                .collect::<Vec<_>>(),
            1.5,
            tint,
        )
}
