use crate::ui::{MUTED, NEUTRAL, rgb};
use diva_domain::{ChorusParameters, Controls};
use rune::{Color, Shape};
use std::f64::consts::TAU;

pub(super) const PAGES: [&str; 3] = ["Motion", "Stereo", "Tone"];

pub(super) fn sweeps(
    mut plot: Shape,
    params: ChorusParameters,
    controls: &Controls,
    [width, height]: [f32; 2],
    color: Color,
) -> (Shape, String, String) {
    let excursion = params.excursion_ms(controls[&params.rate], controls[&params.depth]);
    let minimum = params.voices[0].delay_ms - excursion;
    let maximum = params.voices.last().unwrap().delay_ms + excursion;
    let colors = [color, rgb(NEUTRAL), rgb(MUTED)];
    for (voice, color) in params.voices.iter().zip(colors) {
        let points = (0..=96)
            .map(|step| {
                let cycle = f64::from(step) / 96.;
                let delay = voice.delay_ms + excursion * (TAU * (cycle + voice.phase_cycles)).sin();
                let x = width * cycle as f32;
                let y = 13. + (height - 15.) * (1. - (delay / 36.) as f32);
                [x, y]
            })
            .collect::<Vec<_>>();
        plot = plot.stroke(points, 1.25, color);
    }
    let range = format!("{minimum:.1}–{maximum:.1} ms");
    let description = format!(
        "Modulation range · {} voices · {} over one cycle",
        params.voices.len(),
        range
    );
    (plot, description, range)
}
