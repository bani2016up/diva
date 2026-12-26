//! Master controls use the same commands and automation menus as effect nodes.
use super::master::value;
use crate::{Workspace, ui::*};
use diva_domain::{Command, Param, Target};
use diva_engine::MasterReading;
use rune::{El, Shape, TextStyle, Tx, canvas, el};

fn caption(text: impl Into<String>) -> El {
    label(text)
        .font(TextStyle::new(10.5, 550.))
        .color(rgb(MUTED))
}

fn history(meter: &MasterReading) -> El {
    const WIDTH: f32 = 244.;
    const HEIGHT: f32 = 54.;
    let bins = meter.reduction_db;
    let peak = bins.iter().copied().fold(0., f32::max);
    let extent = ((peak / 6.).ceil() * 6.).max(12.);
    let step = WIDTH / bins.len() as f32;
    let plot = bins.iter().rev().enumerate().fold(
        Shape::new()
            .rect([0., 0., WIDTH, 1.], rgb(LINE))
            .rect([0., HEIGHT / 2., WIDTH, 1.], rgb(LINE)),
        |shape, (i, db)| {
            let height = HEIGHT * db / extent;
            if height > 0. {
                shape.rect([i as f32 * step, 0., step - 0.65, height], rgb(ACCENT))
            } else {
                shape
            }
        },
    );
    let tp = meter.true_peak_db[0].max(meter.true_peak_db[1]);
    el().key("limiter-history")
        .role("img")
        .label(format!(
            "Gain reduction · {peak:.1} dB maximum in the last three seconds"
        ))
        .help("Peak applied attenuation per 50 ms of programme audio. Newest samples on the right.")
        .size(288., 108.)
        .child(label("Gain reduction").absolute(0., 2.))
        .child(
            caption(format!("{:.1} dB", bins[0]))
                .absolute(99., 4.)
                .help("Peak reduction in the latest 50 ms window"),
        )
        .child(
            caption(format!(
                "Max {} dBTP",
                value((meter.frames != 0).then_some(tp), 2)
            ))
            .absolute(158., 4.),
        )
        .child(
            el().size(WIDTH, HEIGHT)
                .fill(rgb(WELL))
                .radius(2.)
                .absolute(0., 25.)
                .child(canvas(plot).size(WIDTH, HEIGHT)),
        )
        .child(caption("0 dB").absolute(250., 22.))
        .child(caption(format!("−{extent:.0}")).absolute(250., 69.))
        .child(caption("3 s ago").absolute(0., 87.))
        .child(caption("Now").absolute(220., 87.))
}

impl Workspace {
    pub(super) fn limiter_page(&self) -> El {
        let id = self.project().master().id;
        let mode = Target::Node(id, Param::Limiter);
        let mut page = el()
            .absolute(12., 35.)
            .size(576., 111.)
            .child(label("True peak limiter").absolute(0., 4.))
            .child(el().absolute(278., 3.).size(1., 104.).fill(rgb(LINE)))
            .child(history(&self.status.programme).absolute(290., 0.));
        for (i, (key, name, help)) in [
            (
                "limiter-off",
                "Off",
                "Off · Dry signal. Changing technical latency pauses playback.",
            ),
            (
                "limiter-on",
                "On",
                "On · Limit the stereo Master after Volume.",
            ),
            (
                "limiter-bypass",
                "Bypass",
                "Bypass · Dry signal with lookahead delay for aligned A/B.",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let value = i as f64;
            let selected = self.value(mode) == value;
            page = page.child(
                button(key, help)
                    .absolute(115. + 51. * i as f32, 0.)
                    .size(49., 23.)
                    .fill(rgb(if selected { LINE } else { WELL }))
                    .child(
                        label(name)
                            .font(TextStyle::new(11., 550.))
                            .color(rgb(if selected { ACCENT } else { TEXT })),
                    )
                    .on_secondary_press(move |s: &mut Workspace, _, tx| s.add_curve(mode, tx))
                    .on_press(move |s: &mut Workspace, tx: &mut Tx| {
                        tx.instant();
                        s.apply(Command::SetValue(mode, value));
                    }),
            );
        }
        for (i, key) in [
            Param::LimiterDrive,
            Param::LimiterCeiling,
            Param::LimiterRelease,
        ]
        .into_iter()
        .enumerate()
        {
            let y = 33. + i as f32 * 25.;
            let target = Target::Node(id, key);
            page = page
                .child(self.parameter_label(target, 68.).absolute(0., y + 2.))
                .child(self.fader("limiter", target, 118.).absolute(67., y))
                .child(
                    self.timing_reading("limiter", target, 68.)
                        .absolute(196., y + 1.),
                );
        }
        page
    }
}
