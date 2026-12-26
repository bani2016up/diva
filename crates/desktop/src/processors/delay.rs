use crate::ui::{MUTED, rgb};
use diva_domain::{Controls, DelayParameters, DelayStereo, Effect, delay_pattern};
use rune::{Color, Shape};

pub(super) const PAGES: [&str; 6] = ["Main", "Routing", "Timing", "Tone", "Motion", "Style"];

/// Nominal repeat times and gains at the current settings. The engine's
/// modulation, nonlinear color and diffusion are time-varying.
pub(super) fn timeline(
    mut plot: Shape,
    effect: Effect,
    params: DelayParameters,
    values: &Controls,
    [width, height]: [f32; 2],
    color: Color,
) -> (Shape, String) {
    let get = |key| values[&key] as f32;
    let left = get(params.time);
    let stereo = DelayStereo::from_value(f64::from(get(params.stereo)));
    let right = if stereo == DelayStereo::Linked {
        left
    } else {
        get(params.right_time)
    };
    let extent = ((4.25 * left.max(right) / 25.).log2().ceil().exp2() * 25.).max(25.);
    let wet = get(params.mix) / 100.;
    let feedback = get(params.feedback) / 100.;
    let pattern = if effect == Effect::RhythmDelay {
        delay_pattern(values[&params.character.expect("rhythm pattern")])
    } else {
        &[(1., 1.)]
    };
    let step = (height - 5.) / 2.;
    let gains = [color, rgb(MUTED)];
    for (channel, y) in [step, 2. * step + 3.].into_iter().enumerate() {
        let marker = |t: f32, gain: f32| {
            let x = 2. + (width - 4.) * (t / extent);
            let line = (step - 5.) * gain;
            [x, y - line, 1.25, line]
        };
        if wet < 1. {
            plot = plot.rect(marker(0., 1. - wet), rgb(MUTED));
        }
        let mut elapsed = 0.;
        let mut gain = wet;
        for repeat in 0..4 {
            let branch = if stereo == DelayStereo::PingPong {
                repeat % 2
            } else {
                channel
            };
            let period = [left, right][branch];
            if channel == branch {
                for &(fraction, weight) in pattern {
                    let time = elapsed + period * fraction as f32;
                    if gain > 0.005 {
                        plot = plot.rect(marker(time, gain * weight), gains[channel]);
                    }
                }
            }
            elapsed += period;
            gain *= feedback;
        }
    }
    (
        plot,
        format!("Echo timing · 0–{extent:.0} ms · left above right"),
    )
}
