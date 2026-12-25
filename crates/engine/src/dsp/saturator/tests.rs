use crate::{
    AudioStatus, Offline,
    dsp::{EffectUnit, Splitter, amplitude},
    live::{Action, Controller},
    live_tests::no_heap,
};
use diva_domain::{
    Connection, Controls, Curve, Effect, Node, NodeKind, Param, Point, Port, Project, Target, Time,
};
use std::f64::consts::TAU;

const RATES: [u32; 2] = [44_100, 48_000];
const CURVES: [&str; 6] = ["Tanh", "Soft", "Hard", "Tube", "Tape", "Fold"];

fn controls(curve: usize) -> Controls {
    let mut fx = Node::new(NodeKind::Effect(Effect::Saturator), "Drive", 0., 0.);
    fx.controls.extend([
        (Param::Drive, 18.),
        (Param::SaturatorMix, 100.),
        (Param::SaturatorCurve, curve as f64),
    ]);
    fx.controls
}

fn unit(rate: u32) -> EffectUnit {
    EffectUnit::new(Effect::Saturator, rate, 0)
}

#[test]
fn legacy_automation_is_bit_exact_even_when_the_new_controls_are_present() {
    for rate in RATES {
        let mut fx = unit(rate);
        assert_eq!(fx.latency(), 0);
        let mut c = controls(0);
        for i in 0..5000 {
            let drive = (i % 241) as f64 / 10.;
            let wet = (i % 101) as f64;
            let x = [(i as f32 * 0.017).sin(), (i as f32 * 0.83).cos() * -2.];
            c.extend([(Param::Drive, drive), (Param::SaturatorMix, wet)]);
            let amount = (wet / 100.) as f32;
            assert_eq!(
                fx.process(x, &c, false),
                x.map(|v| { v * (1. - amount) + amount * (v * amplitude(drive)).tanh() })
            );
        }
    }
}

#[test]
fn curves_survive_silence_extreme_drive_bypass_reset_and_zero_mix() {
    assert_eq!(Param::SaturatorCurve.spec().choices, CURVES);
    for rate in RATES {
        for curve in 0..CURVES.len() {
            for quality in [0., 1.] {
                let mut fx = unit(rate);
                let mut c = controls(curve);
                c.extend([
                    (Param::Drive, 24.),
                    (Param::SaturatorQuality, quality),
                    (Param::SaturatorOutput, 12.),
                    (Param::SaturatorTreble, 9.),
                    (Param::SaturatorBass, -9.),
                ]);
                for _ in 0..128 {
                    assert_eq!(fx.process([0.; 2], &c, false), [0.; 2], "{curve}/{quality}");
                }
                let x = [0.02, -0.02];
                let first = fx.process(x, &c, false);
                assert!(first[0] > 0., "no lookahead for {curve}");
                for i in 0..1024 {
                    let y = fx.process([8. * (i as f32).sin(), -5.], &c, false);
                    assert!(y.iter().all(|v| v.is_finite() && v.abs() < 40.));
                }
                assert_eq!(fx.process(x, &c, true), x);
                assert_eq!(fx.process(x, &c, false), first, "{curve}/{quality}");
                c.insert(Param::SaturatorMix, 0.);
                assert_eq!(fx.process(x, &c, false), x);
                fx.reset();
                c.insert(Param::SaturatorMix, 100.);
                assert_eq!(fx.process([0.; 2], &c, false), [0.; 2]);
            }
        }
    }
}

fn render(rate: u32, c: &Controls, frames: usize, signal: impl Fn(usize) -> f64) -> Vec<f64> {
    let mut fx = unit(rate);
    (0..frames)
        .map(|i| f64::from(fx.process([signal(i) as f32, 0.], c, false)[0]))
        .collect()
}

fn rms(samples: &[f64]) -> f64 {
    (samples.iter().map(|x| x * x).sum::<f64>() / samples.len() as f64).sqrt()
}

fn bin(samples: &[f64], cycles: usize) -> f64 {
    let mut re = 0.;
    let mut im = 0.;
    for (i, &v) in samples.iter().enumerate() {
        let angle = TAU * (i * cycles) as f64 / samples.len() as f64;
        re += v * angle.cos();
        im += v * angle.sin();
    }
    2. * re.hypot(im) / samples.len() as f64
}

#[test]
fn measure_harmonics_dc_peak_and_folded_energy_over_a_stepped_sweep() {
    for rate in RATES {
        let mut signatures: Vec<(f64, f64)> = Vec::new();
        for (curve, name) in CURVES.iter().enumerate() {
            let mut c = controls(curve);
            let n = 4096;
            let y = render(rate, &c, 6 * n, |i| {
                0.24 * (TAU * 37. * i as f64 / n as f64).sin()
            });
            let y = &y[5 * n..];
            let dc = y.iter().sum::<f64>() / n as f64;
            let peak = y.iter().copied().map(f64::abs).fold(0., f64::max);
            let h1 = bin(y, 37);
            let h2 = bin(y, 74) / h1;
            let h3 = bin(y, 111) / h1;
            assert!(
                dc.abs() < 0.0001 && peak < 1.6 && peak > 0.2,
                "{name} {dc} {peak}"
            );
            if *name == "Tube" {
                assert!(h2 > 0.02);
            } else {
                assert!(h2 < 0.002);
            }
            assert!(h3 > 0.003, "{name} H3 {h3}");
            for &(a, b) in &signatures {
                assert!((h1 - a).abs() + (h3 - b).abs() > 0.005);
            }
            signatures.push((h1, h3));

            // Each fundamental is above Fs/4. All harmonics must fold.
            // Normalize to the actual fundamental so a quieter path cannot pass.
            let alias = [0., 1.].map(|quality| {
                c.insert(Param::SaturatorQuality, quality);
                let mut sum = 0.;
                for cycles in [277, 307, 331, 359, 389, 409, 443, 461] {
                    let y = render(rate, &c, 8192, |i| {
                        0.24 * (TAU * cycles as f64 * i as f64 / 1024.).sin()
                    });
                    let y = &y[7168..];
                    let power = bin(y, cycles).powi(2) / 2.;
                    let mean = y.iter().sum::<f64>() / y.len() as f64;
                    sum += (rms(y).powi(2) - power - mean * mean).max(0.) / power;
                }
                10. * (sum / 8.).log10()
            });
            println!(
                "{rate} {name} peak {peak:.4} DC {dc:.6} H2 {:.2} H3 {:.2} dBc, aliases {:.2} -> {:.2} dBc",
                20. * h2.log10(),
                20. * h3.log10(),
                alias[0],
                alias[1]
            );
            assert!(alias[1] < alias[0] - 3., "{name} {alias:?}");
        }
    }
}

#[test]
fn bands_tone_output_and_tape_history_change_the_audio_independently() {
    for rate in RATES {
        let mut c = controls(2);
        let response = |controls: &Controls, hz: f64| {
            let signal = render(rate, controls, 4096, |i| {
                0.04 * (TAU * hz * i as f64 / f64::from(rate)).sin()
            });
            rms(&signal[2048..])
        };
        c.insert(Param::SaturatorCrossover, 780.);
        c.insert(Param::SaturatorBand, 1.);
        assert!(response(&c, 65.) > 4. * response(&c, 8500.));
        c.insert(Param::SaturatorBand, 2.);
        assert!(response(&c, 8500.) > 4. * response(&c, 65.));
        c.insert(Param::SaturatorBand, 3.);
        let low = response(&c, 65.);
        c.insert(Param::SaturatorLowDrive, -18.);
        assert!(low > 4. * response(&c, 65.));
        c.insert(Param::SaturatorBand, 0.);
        c.insert(Param::SaturatorBass, 9.);
        c.insert(Param::SaturatorTreble, -9.);
        assert!(response(&c, 65.) > 3. * response(&c, 8500.));
        let before = response(&c, 880.);
        c.insert(Param::SaturatorOutput, -12.);
        assert!((response(&c, 880.) / before - 10f64.powf(-0.6)).abs() < 1e-5);

        let c = controls(4);
        let mut fx = unit(rate);
        let start = fx.process([0.6, 0.03], &c, false);
        for _ in 0..4096 {
            fx.process([0.6, 0.03], &c, false);
        }
        let held = fx.process([0.6, 0.03], &c, false);
        assert!(held[1] < start[1] * 0.8, "linked tape {start:?} {held:?}");
        for _ in 0..rate {
            fx.process([0.; 2], &c, false);
        }
        assert!((fx.process([0.6, 0.03], &c, false)[1] - start[1]).abs() < 0.001);
    }
}

#[test]
fn stepped_curve_band_and_quality_automation_crossfade_without_breaking_a_plus_b() {
    let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    split.controls.insert(Param::Effect, 4.);
    for rate in RATES {
        let mut pair = Splitter::for_node(&Project::new("Drive"), &split, rate);
        assert_eq!(pair.latency(), 0);
        let mut fx = unit(rate);
        let mut c = controls(2);
        let x = [0.6, -0.5];
        let mut last = [1., -1.];
        for i in 0..3000 {
            match i {
                800 => {
                    c.insert(Param::SaturatorCurve, 5.);
                }
                1400 => {
                    c.insert(Param::SaturatorBand, 2.);
                }
                2000 => {
                    c.insert(Param::SaturatorQuality, 1.);
                }
                _ => {}
            }
            let y = fx.process(x, &c, false);
            let (a, b) = pair.process(x, Effect::Saturator, &c, false);
            assert_eq!(a, y);
            for j in 0..2 {
                assert!((a[j] + b[j] - x[j]).abs() < 2e-7);
                assert!((a[j] - last[j]).abs() < 0.08, "{i} {last:?} -> {a:?}");
            }
            if i == 1200 {
                assert!(y[0] < -0.8);
            }
            if i == 1900 {
                assert!((y[0] - x[0]).abs() < 0.001);
            }
            last = a;
        }
    }
}

#[test]
fn automated_live_audio_and_meter_match_the_offline_render_across_blocks() {
    let dir = tempfile::tempdir().unwrap();
    for split in [false, true] {
        let (mut project, paths) = crate::audio_player_tests::song(dir.path());
        let kind = if split {
            NodeKind::Splitter
        } else {
            NodeKind::Effect(Effect::Saturator)
        };
        let mut fx = Node::new(kind, "Shape", 0., 0.);
        if split {
            fx.controls.insert(Param::Effect, 4.);
        }
        fx.controls.extend(controls(2));
        fx.controls.insert(Param::Drive, 6.);
        fx.controls.insert(Param::SaturatorOutput, -3.);
        let id = fx.id;
        let mut curve = Curve::new(Target::Node(id, Param::SaturatorCurve), 2.);
        curve.points.push(Point::new(Time::new(1, 20), 4.));
        project.curves.push(curve);
        let mut bypass = Curve::new(Target::Node(id, Param::Bypass), 0.);
        bypass.points.push(Point::new(Time::new(1, 12), 1.));
        project.curves.push(bypass);
        let player = project.connections.pop().unwrap().from;
        project.connections.extend([
            Connection::new(project.node(player).unwrap(), Port::Out, &fx, 0),
            Connection::new(
                &fx,
                if split { Port::A } else { Port::Out },
                project.master(),
                0,
            ),
        ]);
        project.nodes.push(fx);
        for rate in RATES {
            let mut export =
                Offline::new(&project, &paths, rate, Time::ZERO, Time::new(1, 8), 0.).unwrap();
            let mut expected = vec![[0.; 2]; export.frames() as usize];
            for chunk in expected.chunks_mut(97) {
                assert_eq!(export.read(chunk).unwrap(), chunk.len());
            }
            for block in [17, 128, 511] {
                let (mut control, mut callback) = Controller::channel(rate).unwrap();
                control.update(&project, &paths).unwrap();
                control.action(Action::Play);
                let mut status = AudioStatus::default();
                let mut out = vec![[0.; 2]; expected.len()];
                for (i, chunk) in out.chunks_mut(block).enumerate() {
                    no_heap(|| callback.render(chunk));
                    if i == 1 {
                        control.poll(&mut status);
                        let reading = status.saturators[&id];
                        assert!((reading.change_db - 3.).abs() < 0.01);
                        let peak = chunk.last().unwrap()[0].abs() / amplitude(-3.);
                        assert!((reading.shaper_peak - peak).abs() < 0.00001);
                    }
                }
                assert!(out == expected, "{rate} Hz, {block} frames, {kind:?}");
                control.poll(&mut status);
                assert!(!status.saturators.contains_key(&id), "bypassed meter");
            }
        }
    }
}

#[test]
fn matched_bass_drums_and_chord_keep_distinct_shapes() {
    for rate in RATES {
        let n = rate as usize;
        for kind in ["bass", "drums", "chord"] {
            let tone = |hz: f64, t: f64| (TAU * hz * t).sin();
            let material = (0..n)
                .map(|i| {
                    let t = i as f64 / n as f64;
                    let u = t % 0.25;
                    match kind {
                        "bass" => tone(55., t) + 0.3 * tone(110., t),
                        "drums" => {
                            (-18. * u).exp() * tone(60., u)
                                + 0.35 * (-70. * u).exp() * (tone(2600., u) + tone(7200., u))
                        }
                        _ => tone(220., t) + tone(277., t) + tone(330., t),
                    }
                })
                .collect::<Vec<_>>();
            let input_gain = 0.1 / rms(&material);
            let mut outputs: Vec<Vec<f64>> = vec![];
            for (index, name) in CURVES.iter().enumerate() {
                let mut c = controls(index);
                let raw = render(rate, &c, n, |i| material[i] * input_gain);
                let trim = 20. * (0.1 / rms(&raw)).log10();
                assert!(Param::SaturatorOutput.spec().accepts(trim));
                c.insert(Param::SaturatorOutput, trim);
                let matched = render(rate, &c, n, |i| material[i] * input_gain);
                let peak = matched.iter().copied().map(f64::abs).fold(0., f64::max);
                println!(
                    "{rate} {kind} {name} trim {trim:.2} matched peak {:.2} dBFS",
                    20. * peak.log10()
                );
                assert!((rms(&matched) - 0.1).abs() < 1e-6);
                for previous in &outputs {
                    let distance = previous
                        .iter()
                        .zip(&matched)
                        .map(|(a, b)| (a - b).abs())
                        .sum::<f64>()
                        / n as f64;
                    assert!(distance > 0.0005, "{name} too close on {kind}: {distance}");
                }
                outputs.push(matched);
            }
        }
    }
}
