use crate::ui::*;
use diva_domain::{Controls, Effect, FlangerKeys, THROUGH_ZERO_REFERENCE_MS};
use rune::{Color, Shape};

pub(super) const PAGES: [&str; 4] = ["Timing", "Motion", "Mix", "Sweep"];

pub(super) fn timeline(
    shape: Shape,
    effect: Effect,
    keys: FlangerKeys,
    values: &Controls,
    [w, h]: [f32; 2],
    color: Color,
) -> (Shape, String) {
    let base = values[&keys.base];
    let span = base * values[&keys.depth] / 100.;
    let dry = if effect == Effect::ThroughZeroFlanger {
        THROUGH_ZERO_REFERENCE_MS
    } else {
        0.
    };
    let min = base - span;
    let max = base + span;
    let extent = (max.max(dry) * 1.05).max(1.);
    let x = |ms| 4. + (w - 8.) * (ms / extent) as f32;
    let y = h / 2.;
    let mut shape = shape
        .rect([x(dry) - 0.5, 5., 1., h - 10.], rgb(NEUTRAL))
        .rect([x(min), y - 2., (x(max) - x(min)).max(1.), 4.], color);
    let mut label =
        format!("Flanger sweep · Dry reference {dry:.1} ms · Wet range {min:.1}–{max:.1} ms");
    if values[&keys.sweep_mode] == 1. {
        let angle = (values[&keys.position] / 100.).asin();
        let left = base + span * angle.sin();
        let right = base + span * (angle + values[&keys.stereo_phase].to_radians()).sin();
        for (tap, y) in [(left, y - 9.), (right, y + 3.)] {
            shape = shape.rect([x(tap) - 1.5, y, 3., 6.], color);
        }
        label.push_str(&format!(" · Left {left:.1} ms · Right {right:.1} ms"));
    }
    (shape, label)
}
