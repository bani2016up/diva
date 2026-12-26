use super::*;
use crate::dsp::EffectUnit;
use diva_domain::Controls;

const RATE: u32 = 48_000;

fn controls() -> Controls {
    Node::new(NodeKind::Effect(Effect::Compressor), "Compressor", 0., 0.).controls
}

#[test]
fn legacy_peak_when_reopened_in_free_mode_matches_every_sample_bit() {
    for rate in [44_100, RATE, 96_000] {
        // Force preparation-time expf. Constant folding can round the release
        // coefficient differently from the runtime coefficient on macOS.
        let rate = std::hint::black_box(rate);
        let mut fx = EffectUnit::new(Effect::Compressor, rate, 0);
        let mut settings = controls();
        let mut envelope = 0.;
        let mut bypass = false;
        let time_constant = |seconds: f32| 1. - (-1. / (rate as f32 * seconds)).exp();
        let attack = time_constant(0.002);
        let release = time_constant(0.080);
        for i in 0..2 * rate {
            let t = i as f32 / rate as f32;
            let x = [(t * 156.7).sin() * 0.6, (t * 72.3).cos() * 0.7];
            let db = f64::from((t * 7.).sin()) * 4. - 21.;
            let ratio = f64::from((t * 19.).cos()) + 4.;
            settings.extend([(Param::Threshold, db), (Param::Ratio, ratio)]);
            let next = i % (rate * 3 / 4) >= rate * 5 / 8;
            if next != bypass {
                envelope = 0.;
                bypass = next;
            }
            let expected = if bypass {
                x
            } else {
                let peak = x[0].abs().max(x[1].abs());
                let coefficient = if peak > envelope { attack } else { release };
                envelope += coefficient * (peak - envelope);
                let threshold = amplitude(db);
                if envelope <= threshold {
                    x
                } else {
                    let gain = (envelope / threshold).powf(1. / ratio as f32 - 1.);
                    x.map(|value| value * gain)
                }
            };
            assert_eq!(
                fx.process(x, &settings, bypass).map(f32::to_bits),
                expected.map(f32::to_bits),
                "legacy output at {rate} Hz, sample {i}"
            );
        }
    }
}

#[test]
fn known_step_obeys_attack_release_threshold_ratio_and_meter() {
    let mut fx = EffectUnit::new(Effect::Compressor, RATE, 0);
    let mut settings = controls();
    settings.extend([
        (Param::Threshold, -20.),
        (Param::Ratio, 4.),
        (Param::CompressorAttack, 20.),
    ]);
    let program = [0.25, -0.5];
    assert_eq!(
        fx.process_keyed(program, Some([0.05; 2]), &settings, false),
        program
    );
    fx.reset();
    let mut value = program;
    for _ in 0..960 {
        value = fx.process_keyed(program, Some([0., -1.]), &settings, false);
    }
    let gain = |level: f32| (level / 0.1).powf(-0.75);
    let at_attack = gain(1. - (-1f32).exp());
    assert!((value[0] / program[0] - at_attack).abs() < 3e-6);
    assert_eq!(value[1] / program[1], fx.compressor_gain().unwrap());
    for _ in 0..12_000 {
        value = fx.process_keyed(program, Some([0., -1.]), &settings, false);
    }
    assert!((value[0] / program[0] - amplitude(-15.)).abs() < 2e-5);
    for _ in 0..3840 {
        value = fx.process_keyed(program, Some([0.; 2]), &settings, false);
    }
    assert!((value[0] / program[0] - gain((-1f32).exp())).abs() < 3e-4);
    assert_eq!(
        fx.process_keyed(program, Some([0.; 2]), &settings, true),
        program
    );
    assert_eq!(fx.compressor_gain(), None);
}

#[test]
fn soft_knee_has_a_continuous_transfer_and_ratio_one_is_unity() {
    let threshold = -20.;
    for (input, expected) in [(-26., -26.), (-20., -21.125), (-14., -18.5), (0., -15.)] {
        let actual = compressor_output_db(input, threshold, 4., 12., false);
        assert_eq!(actual, expected);
        assert_eq!(compressor_output_db(input, threshold, 1., 12., true), input);
    }
}

#[test]
fn parallel_mix_uses_delayed_dry_and_makeup_does_not_change_reduction() {
    let mut fx = EffectUnit::with_lookahead(Effect::Compressor, RATE, 0, 144);
    let mut settings = controls();
    settings.extend([
        (Param::CompressorLookahead, 2.),
        (Param::CompressorMakeup, 6.),
        (Param::CompressorMix, 50.),
    ]);
    for i in 0..=144 {
        let sample = if i == 0 { [0.25, -0.125] } else { [0.; 2] };
        let rendered = fx.process_keyed(sample, Some([0.; 2]), &settings, false);
        assert_eq!(fx.compressor_gain(), Some(1.));
        if i < 144 {
            assert_eq!(rendered, [0.; 2]);
        } else {
            assert_eq!(
                rendered,
                [0.25, -0.125].map(|x| (x + x * amplitude(6.)) * 0.5)
            );
        }
    }
}

#[test]
fn lookahead_anticipates_without_shifting_parallel_program_or_sounding_the_key() {
    let mut fx = EffectUnit::with_lookahead(Effect::Compressor, RATE, 0, 480);
    let mut settings = controls();
    settings.insert(Param::Threshold, -24.);
    let mut render = |choice| {
        settings.insert(Param::CompressorLookahead, choice);
        fx.reset();
        let mut last = [0.; 2];
        for i in 0..=480 {
            let program = if i == 0 { [0.25, -0.125] } else { [0.; 2] };
            let hit = if i < 240 { 1. } else { 0. };
            last = fx.process_keyed(program, Some([hit, 0.]), &settings, false);
            if i < 480 {
                assert_eq!(last, [0.; 2]);
            }
        }
        last
    };
    assert_eq!(render(0.), [0.25, -0.125]);
    let anticipated = render(3.);
    assert!(anticipated[0] < 0.075);
    assert_eq!(anticipated[1], -0.5 * anticipated[0]);
}

#[test]
fn high_pass_rejects_bass_in_the_detector_without_filtering_program() {
    let settings = controls();
    let render = |cut: f64, frequency: f32| {
        let mut fx = EffectUnit::new(Effect::Compressor, RATE, 0);
        let mut settings = settings.clone();
        settings.insert(Param::SidechainHighPass, cut);
        let mut output = [0.; 2];
        for i in 0..RATE {
            let t = i as f32 / RATE as f32;
            let key = (std::f32::consts::TAU * frequency * t).sin();
            output = fx.process_keyed([0.25, -0.125], Some([key; 2]), &settings, false);
        }
        output[0]
    };
    assert!(render(0., 30.) < 0.10);
    assert_eq!(render(500., 30.), 0.25);
    assert!(render(500., 2_000.) < 0.10);
}

#[test]
fn response_modes_keep_distinct_envelopes_on_matched_drums_and_vocal_proxy() {
    for drums in [true, false] {
        let tone = |hz: f32, t: f32| (std::f32::consts::TAU * hz * t).sin();
        let mut input: Vec<_> = (0..2 * RATE)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                if drums {
                    let u = t % 0.25;
                    (-18. * u).exp() * tone(60., u)
                        + 0.35 * (-70. * u).exp() * (tone(2600., u) + tone(7200., u))
                } else {
                    let phrase = if t < 1. { 0.35 } else { 1. };
                    phrase
                        * (1. + 0.18 * tone(4., t))
                        * (tone(130., t)
                            + 0.35 * tone(260., t)
                            + 0.24 * tone(650., t)
                            + 0.14 * tone(1170., t))
                }
            })
            .collect();
        let rms = (input.iter().map(|x| x * x).sum::<f32>() / input.len() as f32).sqrt();
        for sample in &mut input {
            *sample *= 0.1 / rms;
        }
        let envelopes: Vec<Vec<f32>> = (0..=4)
            .map(|mode| {
                let mut fx = EffectUnit::new(Effect::Compressor, RATE, 0);
                let mut values = controls();
                values.extend([
                    (Param::CompressorResponse, f64::from(mode)),
                    (Param::Threshold, -28.),
                ]);
                input
                    .iter()
                    .map(|&sample| fx.process([sample; 2], &values, false)[0])
                    .collect()
            })
            .collect();
        for (index, output) in envelopes.iter().enumerate() {
            assert!(output.iter().all(|sample| sample.is_finite()));
            assert!(
                output
                    .iter()
                    .zip(&input)
                    .all(|(processed, dry)| processed.abs() <= dry.abs())
            );
            for previous in &envelopes[..index] {
                let difference = previous
                    .iter()
                    .zip(output)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                assert!(
                    difference > 0.001,
                    "{drums}: response {index} differs by {difference}"
                );
            }
        }
    }
}
