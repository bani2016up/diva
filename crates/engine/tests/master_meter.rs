//! Reference values from FFmpeg 9.1 ebur128=peak=true on little-endian stereo f32.
use diva_engine::{MasterMeter, MasterReading};
use std::f64::consts::{PI, TAU};

fn close(actual: f32, reference: f32, tolerance: f32) {
    assert!(
        (actual - reference).abs() < tolerance,
        "{actual} instead of {reference}"
    );
}
fn measure(rate: u32, data: &[[f32; 2]], block: usize) -> MasterReading {
    let mut m = MasterMeter::new(rate);
    for frames in data.chunks(block) {
        m.push(frames);
    }
    m.finish()
}

#[test]
fn master_meter_counts_complete_gates_only_and_handles_silence_without_nan() {
    let mut m = MasterMeter::new(48000);
    assert_eq!(m.reading(), MasterReading::default());
    let audio: Vec<_> = (0..144000)
        .map(|i| [(0.1 * (997. * TAU * i as f64 / 48000.).sin()) as f32; 2])
        .collect();
    m.push(&audio[..19199]);
    assert!(m.reading().integrated.is_none());
    assert!(m.reading().momentary.is_none());
    m.push(&audio[19199..19200]);
    close(m.reading().momentary.unwrap(), -20., 0.1);
    close(m.reading().integrated.unwrap(), -20., 0.1);
    m.push(&audio[19200..143999]);
    assert!(m.reading().short_term.is_none());
    m.push(&audio[143999..]);
    close(m.reading().short_term.unwrap(), -20., 0.1);
    m.reset();
    assert_eq!(m.reading(), MasterReading::default());
    m.push(&vec![[0.; 2]; 144000]);
    let silence = m.finish();
    assert_eq!(silence.frames, 144000);
    assert_eq!(silence.momentary, Some(f32::NEG_INFINITY));
    assert_eq!(silence.short_term, Some(f32::NEG_INFINITY));
    assert_eq!(silence.integrated, None);
    assert_eq!(silence.balance, None);
    assert_eq!(silence.correlation, None);
    assert_eq!(silence.true_peak_db, [f32::NEG_INFINITY; 2]);
}

#[test]
fn master_meter_stereo_image_corresponds_to_the_signal_not_the_loudness_weighting() {
    for rate in [44100, 48000, 96000] {
        let data: Vec<_> = (0..3 * rate)
            .map(|i| [(0.1 * (997. * TAU * i as f64 / rate as f64).sin()) as f32; 2])
            .collect();
        let mono = measure(rate, &data, 127);
        close(mono.integrated.unwrap(), -20., 0.1);
        close(mono.balance.unwrap(), 0., 1e-5);
        close(mono.correlation.unwrap(), 1., 1e-5);
        assert!(mono.scope.iter().any(|&[l, r]| l.abs() > 0.05 && l == r));
        let opposite: Vec<_> = data.iter().map(|&[l, r]| [l, -r]).collect();
        let anti = measure(rate, &opposite, 255);
        close(anti.correlation.unwrap(), -1., 1e-5);
        assert!(anti.scope.iter().any(|&[l, r]| l.abs() > 0.05 && l == -r));
        let left: Vec<_> = data.iter().map(|&[l, _]| [l, 0.]).collect();
        let side = measure(rate, &left, 1024);
        close(side.balance.unwrap(), -1., 1e-5);
        assert_eq!(side.correlation, None);
        close(side.integrated.unwrap(), -23., 0.1);
        assert_eq!(side.true_peak_db[1], f32::NEG_INFINITY);
    }
}

#[test]
fn master_meter_gated_program_matches_independent_ffmpeg_reference() {
    for rate in [44100, 48000] {
        let frames: Vec<_> = (0..5 * rate)
            .map(|i| {
                let p = TAU * i as f64 / rate as f64;
                let v = if i < 2 * rate {
                    1.
                } else if i < 4 * rate {
                    0.01
                } else {
                    0.5
                };
                [
                    (v * (0.1 * (30. * p).sin() + 0.3 * (1250. * p).sin())) as f32,
                    (v * 0.1 * (7254. * p).sin()) as f32,
                ]
            })
            .collect();
        let reading = measure(rate, &frames, 4096);
        assert_eq!(reading, measure(rate, &frames, 31));
        close(reading.momentary.unwrap(), -18., 0.1);
        close(reading.short_term.unwrap(), -22.7, 0.1);
        close(reading.integrated.unwrap(), -13.6, 0.1);
        close(reading.true_peak_db[0], -8., 0.3);
        close(reading.true_peak_db[1], -19.35, 0.45);
    }
}

#[test]
fn master_meter_finds_intersample_peak_and_finishes_the_filter_without_adding_silence() {
    for rate in [44100, 48000] {
        let frames: Vec<_> = (0..5 * rate)
            .map(|i| {
                let fade = 1.0_f64
                    .min(i as f64 / (0.05 * rate as f64))
                    .min((5 * rate - i) as f64 / (0.05 * rate as f64));
                [(fade * 0.9 * (PI * i as f64 / 2. + PI / 4.).sin()) as f32; 2]
            })
            .collect();
        let reading = measure(rate, &frames, 256);
        close(reading.sample_peak_db[0], -3.93, 0.02);
        close(reading.true_peak_db[0], -0.9, 0.3);
        let edge = measure(rate, &[[0.8, 0.], [0.8, 0.]], 1);
        assert_eq!(edge.frames, 2);
        assert!(edge.true_peak_db[0] > edge.sample_peak_db[0] + 1.);
    }
}

#[test]
fn master_meter_scope_keeps_both_polarities_when_the_period_divides_the_display_stride() {
    for rate in [44_100, 48_000] {
        let signal: Vec<_> = (0..rate)
            .map(|i| {
                let x = [0., 0.5, 0., -0.5][(i % 4) as usize];
                [x, -x]
            })
            .collect();
        let m = measure(rate, &signal, 127);
        close(m.correlation.unwrap(), -1., 1e-6);
        for sign in [-1., 1.] {
            assert!(
                m.scope.iter().any(|&[l, r]| l * sign > 0.4 && l == -r),
                "rate={rate}, sign={sign}"
            );
        }
        assert_eq!(m, measure(rate, &signal, 512));
    }
}

#[test]
fn master_meter_scope_does_not_hide_the_side_signal_beside_louder_mid_peaks() {
    let cycle = [
        [1., 1.],
        [0.9, -0.9],
        [0.9, -0.9],
        [0.9, -0.9],
        [-1., -1.],
        [-0.9, 0.9],
        [-0.9, 0.9],
        [-0.9, 0.9],
    ];
    let data = cycle.repeat(300);
    for rate in [44100, 48000] {
        let reading = measure(rate, &data, 63);
        close(reading.correlation.unwrap(), -0.41691, 1e-4);
        for stereo_pair in cycle {
            assert!(
                reading.scope.contains(&stereo_pair),
                "{rate} Hz lost {stereo_pair:?}"
            );
        }
        assert_eq!(reading.scope, measure(rate, &data, 1024).scope);
    }
}
