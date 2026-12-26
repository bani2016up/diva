//! Band-limited rate conversion before partitioning. Keep the sum of an
//! impulse consistent across rates so the same capture preserves its gain.
use crate::dsp::Frame;
use std::f64::consts::PI;

const RADIUS: usize = 24;
const TAPS: usize = 2 * RADIUS;
const PHASES: usize = 512;

pub(super) fn response(samples: Vec<Frame>, source: u32, output: u32) -> Vec<Frame> {
    if source == output {
        return samples;
    }
    let count = (samples.len() as u64 * u64::from(output)).div_ceil(u64::from(source)) as usize;
    let cutoff = (f64::from(output) / f64::from(source)).min(1.);
    let scale = f64::from(source) / f64::from(output);
    let coefficients: Vec<[f64; TAPS]> = (0..=PHASES)
        .map(|phase| {
            let frac = phase as f64 / PHASES as f64;
            let mut row = std::array::from_fn(|tap| {
                let x = tap as f64 - (RADIUS - 1) as f64 - frac;
                let angle = PI * x / RADIUS as f64;
                let window = 0.42 + 0.5 * angle.cos() + 0.08 * (2. * angle).cos();
                let sinc = PI * cutoff * x;
                window * cutoff * if sinc == 0. { 1. } else { sinc.sin() / sinc }
            });
            let normalize = scale / row.iter().sum::<f64>();
            row.iter_mut().for_each(|tap| *tap *= normalize);
            row
        })
        .collect();
    let mut rendered = Vec::with_capacity(count);
    for i in 0..count {
        let at = i as u64 * u64::from(source);
        let frame = (at / u64::from(output)) as usize;
        let phase = (at % u64::from(output)) as f64 * PHASES as f64 / f64::from(output);
        let row = phase as usize;
        let mix = phase - row as f64;
        let mut sample = [0f64; 2];
        let first = frame + 1;
        let start = RADIUS.saturating_sub(first);
        let end = (RADIUS + samples.len() - first).min(TAPS);
        for tap in start..end {
            let a = coefficients[row][tap];
            let weight = a + mix * (coefficients[row + 1][tap] - a);
            let input = samples[first + tap - RADIUS];
            for (output, input) in sample.iter_mut().zip(input) {
                *output += f64::from(input) * weight;
            }
        }
        rendered.push(sample.map(|v| v as f32));
    }
    rendered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convolution_resampling_rejects_out_of_band_energy_when_downsampling() {
        let input: Vec<_> = (0..640)
            .map(|i| [if i % 2 == 0 { 0.5 } else { -0.5 }, 0.125])
            .collect();
        let down = response(input, 96_000, 48_000);
        assert_eq!(down.len(), 320);
        for &[left, right] in &down[24..296] {
            assert!(left.abs() < 3e-5, "{left}");
            assert!((right - 0.25).abs() < 1e-6);
        }
    }
}
