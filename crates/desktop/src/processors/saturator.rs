use crate::ui::{MUTED, RAISED, SURFACE, TEXT, WELL, mono, rgb};
use diva_domain::{Id, Param};
use diva_engine::{SaturatorReading, saturator_transfer};
use rune::{Color, El, Shape, TextStyle, canvas, el};

pub(super) fn transfer_plot(
    id: Id,
    curve: usize,
    reading: Option<SaturatorReading>,
    w: f32,
    h: f32,
    color: Color,
) -> El {
    let name = Param::SaturatorCurve.spec().choices[curve];
    let extent = if name == "Fold" { 6. } else { 3. };
    let plot_h = h - if reading.is_some() { 14. } else { 0. };
    let point = |input: f32| {
        let output = saturator_transfer(curve, input);
        [
            (input / extent + 1.) * w / 2.,
            (1. - output / 1.5) * plot_h / 2.,
        ]
    };

    let mut shape = Shape::new();
    for x in [0.25, 0.75] {
        shape = shape.rect([w * x, 0., 0.7, plot_h], rgb(SURFACE));
    }
    shape = shape
        .rect([w / 2., 0., 0.7, plot_h], rgb(RAISED))
        .rect([0., plot_h / 2., w, 0.7], rgb(RAISED));
    let points: Vec<_> = (0..=96)
        .map(|i| point(extent * (i as f32 / 48. - 1.)))
        .collect();
    shape = shape.stroke(points, 1.5, color);
    if let Some(reading) = reading {
        let shown = reading.shaper_peak.min(extent * (1. - 4. / w));
        for level in [-shown, shown] {
            let [x, y] = point(level);
            shape = shape
                .rect([x, 0., 0.7, plot_h], color.alpha(0.5))
                .rect([x - 1.5, y - 1.5, 3., 3.], rgb(TEXT));
        }
    }

    let mut plot = el().size(w, h).clip_soft(2.).fill(rgb(WELL)).child(
        el().size(w, plot_h)
            .role("img")
            .label(format!("{name} transfer"))
            .help("Driven input on the horizontal axis. Static wet response on the vertical axis. Markers show the peak range.")
            .child(canvas(shape).size(w, plot_h)),
    );
    if let Some(reading) = reading {
        let label = format!("{:+.1} dB", reading.change_db);
        plot = plot.child(
            el().absolute(0., plot_h)
                .size(w, 14.)
                .center()
                .key(format!("saturator-level-{id}"))
                .label(&label)
                .help(format!(
                    "RMS change from input to mixed output. The shaper input peaked at {:.2}.",
                    reading.shaper_peak
                ))
                .child(
                    mono(label)
                        .font(TextStyle::new(9., 550.).mono())
                        .color(rgb(MUTED)),
                ),
        );
    }
    plot
}
