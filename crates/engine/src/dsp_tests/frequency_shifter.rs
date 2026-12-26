use super::*;
use crate::{dsp::Frame, live_tests::no_heap};
use std::f64::consts::TAU;

fn effect() -> Effect {
    Effect::ALL
        .into_iter()
        .find(|effect| effect.info().id == "frequency-shifter")
        .expect("Frequency Shifter is registered")
}

fn key(name: &str) -> Param {
    serde_json::from_value(serde_json::Value::String(name.into())).unwrap()
}

fn settings(hz: f64, fine: f64, stereo: f64, feedback: f64, mix: f64) -> Controls {
    Controls::from([
        (key("shiftHz"), hz),
        (key("shiftFine"), fine),
        (key("shiftStereo"), stereo),
        (key("shiftFeedback"), feedback),
        (key("shiftMix"), mix),
    ])
}

fn phase(frame: usize, hz: f64, rate: u32) -> f64 {
    TAU * frame as f64 * hz / f64::from(rate)
}

fn component(signal: &[Frame], channel: usize, hz: f64, rate: u32) -> f64 {
    let projections = signal
        .iter()
        .enumerate()
        .fold([0.; 2], |[s, c], (i, frame)| {
            let (sin, cos) = phase(i, hz, rate).sin_cos();
            let x = f64::from(frame[channel]);
            [s + sin * x, c + cos * x]
        });
    2. * projections[0].hypot(projections[1]) / signal.len() as f64
}

#[test]
fn frequency_shifter_moves_two_partials_by_the_same_signed_offset() {
    let kind = effect();
    for rate in [44_100, 48_000] {
        let frames = rate as usize;
        for shift in [-50., 50.] {
            let controls = settings(shift, 0., 0., 0., 100.);
            let mut effect = EffectUnit::new(kind, rate, 0);
            let mut shifted = Vec::with_capacity(frames);
            for i in 0..frames + frames / 10 {
                let x = 0.3 * (phase(i, 200., rate).sin() + phase(i, 400., rate).sin());
                let y = effect.process([x as f32; 2], &controls, false);
                assert_eq!(y[0], y[1]);
                if i >= frames / 10 {
                    shifted.push(y);
                }
            }
            for hz in [200., 400.] {
                let wanted = component(&shifted, 0, hz + shift, rate);
                let image = component(&shifted, 0, hz - shift, rate);
                let rejection = 20. * (wanted / image).log10();
                println!("{rate} Hz, {shift:+} Hz, {hz} Hz: {rejection:.1} dB");
                assert!((wanted - 0.3).abs() < 0.001, "{rate} Hz at {hz}: {wanted}");
                assert!(rejection > 65., "{rate} Hz at {hz}: {rejection:.1} dB");
            }
        }
    }
}

#[test]
fn frequency_shifter_stereo_spread_and_fine_offset_are_independent() {
    let kind = effect();
    let controls = settings(54., -3.5, 21., 0., 100.);
    let mut effect = EffectUnit::new(kind, RATE, 0);
    let shifted: Vec<_> = (0..100_000)
        .map(|i| effect.process([phase(i, 400., RATE).sin() as f32, 0.], &controls, false))
        .skip(4000)
        .collect();
    assert!(shifted.iter().all(|frame| frame[1] == 0.));
    assert!(component(&shifted, 0, 440., RATE) > 0.999);

    effect.reset();
    let shifted: Vec<_> = (0..100_000)
        .map(|i| effect.process([0., phase(i, 400., RATE).sin() as f32], &controls, false))
        .skip(4000)
        .collect();
    assert!(shifted.iter().all(|frame| frame[0] == 0.));
    assert!(component(&shifted, 1, 461., RATE) > 0.999);
}

#[test]
fn frequency_shifter_folds_at_dc_and_nyquist() {
    let kind = effect();
    let nyquist = f64::from(RATE) / 2.;
    for (source, shift, expected) in [(200., -500., 300.), (nyquist - 200., 500., nyquist - 300.)] {
        let controls = settings(shift, 0., 0., 0., 100.);
        let mut unit = EffectUnit::new(kind, RATE, 0);
        let output: Vec<_> = (0..52_000)
            .map(|i| unit.process([phase(i, source, RATE).sin() as f32; 2], &controls, false))
            .skip(4000)
            .collect();
        assert!(component(&output, 0, expected, RATE) > 0.999);
    }
}

fn percussion(frame: usize) -> Frame {
    if frame >= 48_000 {
        return [0.; 2];
    }
    let elapsed = frame % 8000;
    let envelope = (-(elapsed as f32) / 1300.).exp();
    [
        0.45 * envelope * phase(elapsed + 7, 235., RATE).sin() as f32,
        0.30 * envelope * phase(elapsed + 5, 845., RATE).sin() as f32,
    ]
}

#[test]
fn frequency_shifter_zero_bypass_and_splitter_keep_parallel_alignment() {
    let kind = effect();
    let mut project = Project::new("Parallel percussion");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    node.controls.insert(Param::Effect, kind.selector().unwrap() as f64);
    project.nodes.push(node.clone());
    let mut split = Splitter::for_node(&project, &node, RATE);
    let mut zero = EffectUnit::new(kind, RATE, 0);
    let mut distorted = EffectUnit::new(kind, RATE, 0);
    let zero_params = settings(0., 0., 0., 0., 100.);
    let mut wet_params = settings(180., 0., 41., 85., 100.);
    let latency = split.latency();
    assert!(latency > 0 && latency < RATE as usize / 50);
    assert_eq!(latency, zero.latency());
    let shift_hz = key("shiftHz");
    let mut modified = false;
    no_heap(|| {
        for i in 0..96_000 {
            let input = percussion(i);
            let aligned = i.checked_sub(latency).map_or([0.; 2], percussion);
            let bypass = (5000..6227).contains(&i);
            *wet_params.get_mut(&shift_hz).unwrap() = 180. * phase(i, 2., RATE).cos();
            let neutral = zero.process(input, &zero_params, false);
            let shifted = distorted.process(input, &wet_params, bypass);
            let (a, b) = split.process(input, kind, &wet_params, bypass);
            assert_eq!(neutral, aligned, "{i}");
            assert_eq!(a, shifted, "{i}");
            if bypass {
                assert_eq!((a, b), (aligned, [0.; 2]));
            } else {
                modified |= (a[0] - aligned[0]).abs() > 0.15;
            }
            for channel in 0..2 {
                assert!(a[channel].is_finite() && a[channel].abs() <= 2.);
                assert!((a[channel] + b[channel] - aligned[channel]).abs() < 2e-7);
                if i > 92_000 {
                    assert!(a[channel].abs() < 1e-4);
                }
            }
        }
    });
    assert!(modified);
}
