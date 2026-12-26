use super::{Workspace, small};
use crate::{controls::control_id, ui::*};
use diva_domain::{Id, ModulationRange, Param, Target};
use diva_engine::ENVELOPE_TRACE_POINTS;
use rune::{El, LineCap, Shape, Tx, canvas, el};

impl Workspace {
    pub(super) fn envelope_follower(&self, body: El, id: Id, width: f32) -> El {
        let polarity = Target::Node(id, Param::FollowerPolarity);
        let range = ModulationRange::from_bipolar(self.value(polarity) == 1.);
        let choice = match range {
            ModulationRange::Unipolar => "Unipolar",
            ModulationRange::Bipolar => "Bipolar",
        };
        let column = (width - 24.) / 2.;
        let mut body = body
            .child(
                self.envelope_trace(id, width - 16., range)
                    .absolute(8., 33.),
            )
            .child(small("Audio input").absolute(8., 89.).color(rgb(NEUTRAL)))
            .child(
                small("Modulation output")
                    .absolute(width - 111., 89.)
                    .color(rgb(MODULATION)),
            )
            .child(
                self.compact_range(Target::Node(id, Param::FollowerSensitivity), column)
                    .absolute(8., 110.),
            )
            .child(
                self.parameter_label(polarity, column)
                    .absolute(16. + column, 111.),
            )
            .child(
                button(
                    control_id("node", polarity),
                    format!("Output range · {choice}"),
                )
                .absolute(16. + column, 124.)
                .size(column, 17.)
                .fill(rgb(RAISED))
                .child(small(choice).color(rgb(MODULATION)))
                .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                    tx.instant();
                    s.toggle(polarity);
                })
                .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(polarity, tx)),
            );
        for (i, key) in [Param::FollowerAttack, Param::FollowerRelease]
            .into_iter()
            .enumerate()
        {
            let time = Target::Node(id, key);
            let x = 8. + i as f32 * (column + 8.);
            body = body
                .child(self.parameter_label(time, column).absolute(x, 144.))
                .child(self.timing_reading("node", time, column).absolute(x, 158.))
                .child(self.fader("node", time, column).absolute(x, 172.));
        }
        body
    }

    fn envelope_trace(&self, id: Id, width: f32, range: ModulationRange) -> El {
        let height = 48.;
        let margin = 4.;
        let min = range.min() as f32;
        let y =
            |value: f32| margin + (1. - value.clamp(min, 1.)) / (1. - min) * (height - 2. * margin);
        let samples = if self.status.playing {
            self.status
                .envelopes
                .get(&id)
                .map_or(&[][..], Vec::as_slice)
        } else {
            &[]
        };
        let span = width - 2. * margin;
        let mut shape = Shape::new().line(
            [margin, y(0.)],
            [width - margin, y(0.)],
            1.,
            LineCap::Butt,
            rgb(LINE),
        );
        let value = samples.last().copied();
        if let Some(value) = value {
            let step = span / (ENVELOPE_TRACE_POINTS - 1) as f32;
            let right = width - margin;
            shape = shape.stroke(
                samples
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| [right - (samples.len() - 1 - i) as f32 * step, y(v)])
                    .collect::<Vec<_>>(),
                1.5,
                rgb(MODULATION),
            );
            shape = shape.rect([right - 1., y(value) - 1., 2., 2.], rgb(MODULATION));
        }
        let title = value.map_or_else(
            || "Live envelope trace".into(),
            |value| format!("Live envelope trace · {value:.2}"),
        );
        el().key(format!("envelope-trace-{id}"))
            .role("group")
            .label(&title)
            .help("Current Modulation output over the last 0.4 seconds of playback.")
            .size(width, height)
            .radius(3.)
            .fill(rgb(WELL))
            .child(canvas(shape).size(width, height).inert())
    }
}
