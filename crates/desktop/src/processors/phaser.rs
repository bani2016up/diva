use diva_domain::{Controls, Param};
use diva_engine::PhaserResponse;
use rune::{Color, Shape};

pub(super) const PAGES: [&str; 5] = ["Range", "Sweep", "Motion", "Stages", "Blend"];

pub(super) fn response(
    mut shape: Shape,
    rate: u32,
    values: &Controls,
    [w, h]: [f32; 2],
    color: Color,
) -> (Shape, String) {
    let value = |key| values[&key];
    let manual = value(Param::PhaserSweep) != 0.;
    let high_hz = (f64::from(rate) * 0.48).min(20_000.);
    let points = |position| {
        let response = PhaserResponse::new(rate, position, value);
        (0..=192).map(move |i| {
            let x = f64::from(i) / 192.;
            let hz = 20. * (high_hz / 20.).powf(x);
            let db = 20. * response.magnitude(hz).log10();
            [
                x as f32 * w,
                h * (0.12 + 0.84 * (-db / 42.).clamp(0., 1.) as f32),
            ]
        })
    };
    let label = if manual {
        let position = value(Param::PhaserPosition);
        shape = shape.stroke(points(position / 50. - 1.).collect::<Vec<_>>(), 1.5, color);
        format!("Phaser notch response · Manual {position:.0}%")
    } else {
        for endpoint in [-1., 1.] {
            shape = shape.stroke(points(endpoint).collect::<Vec<_>>(), 1., color.alpha(0.35));
        }
        shape = shape.stroke(points(0.).collect::<Vec<_>>(), 1.5, color);
        "Phaser notch response · Auto center and sweep limits".into()
    };
    (shape, label)
}
