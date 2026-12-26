use super::*;

const STYLES: [&str; 2] = ["chorus-classic", "chorus-ensemble"];

fn style(id: &str) -> Effect {
    Effect::ALL
        .into_iter()
        .find(|effect| effect.info().id == id)
        .unwrap_or_else(|| panic!("missing Chorus Library entry {id}"))
}

fn key(effect: Effect, label: &str) -> Param {
    *effect
        .params()
        .iter()
        .find(|param| param.spec().name == label)
        .unwrap_or_else(|| panic!("{effect:?} is missing {label}"))
}

fn settings(effect: Effect, overrides: &[(&str, f64)]) -> Controls {
    let mut values = Node::new(NodeKind::Effect(effect), "Chorus", 0., 0.).controls;
    for &(label, value) in overrides {
        values.insert(key(effect, label), value);
    }
    values
}

#[test]
fn chorus_voices_are_delayed_without_technical_latency_or_dry_leakage() {
    for (id, nominal_delays_ms) in STYLES.into_iter().zip([&[12, 14][..], &[16, 23, 30]]) {
        let effect = style(id);
        let wet = settings(effect, &[("Mix", 100.), ("Depth", 0.), ("Low cut", 0.)]);
        let dry = settings(effect, &[("Mix", 0.)]);
        let mut unit = EffectUnit::new(effect, RATE, 0);
        assert_eq!(unit.latency(), 0);
        let wave: Vec<_> = (0..1600)
            .map(|i| unit.process(if i == 0 { [0.5; 2] } else { [0.; 2] }, &wet, false))
            .collect();
        let onsets: Vec<_> = wave
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.iter().any(|sample| sample.abs() > 1e-6).then_some(i))
            .collect();
        assert_eq!(
            onsets,
            nominal_delays_ms
                .iter()
                .map(|ms| ms * 48)
                .collect::<Vec<_>>()
        );
        assert_eq!(wave[0], [0.; 2]);
        assert_eq!(unit.process(impulse(0), &dry, false), impulse(0));
        assert_eq!(unit.process(impulse(0), &wet, true), impulse(0));
        for _ in 0..1600 {
            assert_eq!(unit.process([0.; 2], &wet, false), [0.; 2]);
        }
    }
}

fn power(frames: &[[f32; 2]]) -> f64 {
    frames
        .iter()
        .flatten()
        .map(|&sample| f64::from(sample).powi(2))
        .sum()
}

fn rms(frames: &[[f32; 2]]) -> f64 {
    (power(frames) / (2 * frames.len()) as f64).sqrt()
}

fn side_fraction(frames: &[[f32; 2]]) -> f64 {
    let side: f64 = frames.iter().map(|&[l, r]| f64::from(l - r).powi(2)).sum();
    side / (2. * power(frames))
}

fn chord(count: usize, stereo: bool) -> Vec<[f32; 2]> {
    use std::f64::consts::TAU;
    (0..count)
        .map(|frame| {
            let t = frame as f64 / f64::from(RATE);
            let left = [130.81, 155.56, 196., 246.94]
                .into_iter()
                .map(|f| f * TAU * t)
                .map(|phase| phase.sin() + (phase * 2.).sin() * 0.24 + (phase * 3.).sin() * 0.16)
                .sum::<f64>()
                * 0.05;
            let envelope = (15. * t)
                .min(1.)
                .min(16. * (count as f64 / f64::from(RATE) - t));
            let right = if stereo {
                0.88 * left + 0.043 * (TAU * 523.25 * t + 0.6).sin()
            } else {
                left
            };
            [(left * envelope) as f32, (right * envelope) as f32]
        })
        .collect()
}

fn process(effect: Effect, values: &Controls, input: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut unit = EffectUnit::new(effect, RATE, 0);
    input
        .iter()
        .map(|&frame| unit.process(frame, values, false))
        .collect()
}

#[test]
fn chorus_ensemble_adds_width_with_comparable_level_and_audible_mono_fold_down() {
    let [classic, ensemble] = STYLES.map(style);
    let dry = chord(2 * RATE as usize, false);
    let pairs = [classic, ensemble].map(|effect| {
        let values = settings(effect, &[]);
        let insert = process(effect, &values, &dry);
        let wet = process(effect, &settings(effect, &[("Mix", 100.)]), &dry);
        let centered = process(effect, &settings(effect, &[("Width", 0.)]), &dry);
        println!(
            "{effect:?}: insert/dry {:.2} dB, insert side {:.2}%, wet side {:.2}%",
            20. * (rms(&insert) / rms(&dry)).log10(),
            100. * side_fraction(&insert),
            100. * side_fraction(&wet)
        );
        assert!(side_fraction(&wet) > 0.1);
        assert!(side_fraction(&insert) > 0.005);
        assert!(centered.iter().all(|&[l, r]| l == r));
        assert!(rms(&centered) > 0.5 * rms(&dry));
        for (pair, mono) in insert.iter().zip(centered.iter()) {
            assert!((0.5 * (pair[0] + pair[1]) - mono[0]).abs() < 5e-8);
        }
        (rms(&insert), side_fraction(&insert))
    });
    assert!(pairs[1].1 > 1.25 * pairs[0].1);
    assert!((20. * (pairs[0].0 / pairs[1].0).log10()).abs() < 1.);

    let stereo = chord(RATE as usize, true);
    for effect in [classic, ensemble] {
        let open = settings(effect, &[("Mix", 100.), ("Low cut", 0.)]);
        let filtered = settings(effect, &[("Mix", 100.), ("Low cut", 600.)]);
        assert!(
            rms(&process(effect, &filtered, &stereo))
                < 0.55 * rms(&process(effect, &open, &stereo))
        );
    }
}

#[test]
fn chorus_oscillation_tracks_synced_period_and_restarts_at_same_phase() {
    for effect in STYLES.map(style) {
        let rate = key(effect, "Rate");
        let timing = rate.timing().unwrap();
        for bpm in [90., 180.] {
            let division = Division::try_from([1, 4]).unwrap();
            let hz = timing.unit.resolve(Some(division), 0., bpm);
            let period = (f64::from(RATE) / hz).round() as usize;
            let values = settings(
                effect,
                &[
                    ("Rate", hz),
                    ("Mix", 100.),
                    ("Depth", 100.),
                    ("Low cut", 0.),
                ],
            );
            let input: Vec<_> = (0..3 * period)
                .map(|i| {
                    let x = (std::f32::consts::TAU * 80. * (i % period) as f32 / period as f32)
                        .sin()
                        * 0.5;
                    [x; 2]
                })
                .collect();
            let mut unit = EffectUnit::new(effect, RATE, 0);
            let wave: Vec<_> = input
                .iter()
                .map(|&frame| unit.process(frame, &values, false))
                .collect();
            for i in period..2 * period {
                assert!((wave[i][0] - wave[i + period][0]).abs() < 2e-6);
            }
            assert!(
                (period..2 * period).any(|i| (wave[i][0] - wave[i + period / 2][0]).abs() > 0.1)
            );
            unit.process([0.; 2], &values, true);
            for (&expected, &frame) in wave.iter().zip(&input) {
                assert_eq!(unit.process(frame, &values, false), expected);
            }
            unit.reset();
            for (&expected, &frame) in wave.iter().zip(&input) {
                assert_eq!(unit.process(frame, &values, false), expected);
            }
        }
    }
}

#[test]
fn chorus_rate_automation_keeps_a_steady_tone_continuous_in_splitter() {
    let p = Project::new("Rate step");
    for effect in STYLES.map(style) {
        let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        node.controls
            .insert(Param::Effect, effect.selector().unwrap() as f64);
        let mut split = Splitter::for_node(&p, &node, RATE);
        let mut standalone = EffectUnit::new(effect, RATE, 0);
        assert_eq!(split.latency(), 0);
        let mut values = settings(
            effect,
            &[
                ("Mix", 100.),
                ("Rate", 0.4),
                ("Depth", 100.),
                ("Low cut", 0.),
            ],
        );
        let mut last = [0.; 2];
        let mut peak_step = 0_f32;
        let mut settled = 0_f32;
        for i in 0..24_000 {
            if i == 9401 {
                values.insert(key(effect, "Rate"), 128.);
            }
            let tone = [(std::f32::consts::TAU * 330. * i as f32 / RATE as f32).sin() * 0.5; 2];
            let (a, b) = split.process(tone, effect, &values, false);
            assert_eq!(a, standalone.process(tone, &values, false));
            for c in 0..2 {
                assert!((a[c] + b[c] - tone[c]).abs() < 1e-7);
                if i > 2000 {
                    peak_step = peak_step.max((a[c] - last[c]).abs());
                    settled = settled.max(a[c].abs());
                }
            }
            last = a;
        }
        assert!(
            peak_step < 0.05 && settled > 0.2,
            "{effect:?}: {peak_step} / {settled}"
        );
    }
}

#[test]
#[ignore = "writes the original, level-matched Chorus listening examples"]
fn chorus_listening_fixture() {
    use std::{env, f64::consts::TAU, fs, path::PathBuf};

    let folder = PathBuf::from(env::var_os("DIVA_CHORUS_AUDIO").expect("set DIVA_CHORUS_AUDIO"));
    fs::create_dir_all(&folder).unwrap();
    let musical_frames = RATE as usize * 27 / 10;
    let gap_frames = RATE as usize * 3 / 10;
    let bpm = 120.;
    let dry_keys = chord(musical_frames, false)
        .into_iter()
        .enumerate()
        .map(|(i, [l, r])| {
            let t = i as f32 / RATE as f32;
            let envelope = 0.94 * (-2.8 * t).exp() + 0.06;
            [l * envelope, r * envelope]
        })
        .collect::<Vec<_>>();
    let tone = (0..musical_frames)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let envelope = (25. * t).min(1.).min(25. * (2.7 - t));
            [(0.15 * envelope * (TAU * 330. * t).sin()) as f32; 2]
        })
        .collect::<Vec<_>>();
    let pad = chord(musical_frames, true);
    let mut reel = Vec::new();
    for (name, mut dry) in [
        ("Mono keys", dry_keys),
        ("Steady sine", tone),
        ("Stereo pad", pad),
    ] {
        dry.resize(musical_frames + gap_frames, [0.; 2]);
        reel.extend_from_slice(&dry);
        for effect in STYLES.map(style) {
            let rate = key(effect, "Rate");
            let timing = rate.timing().unwrap();
            let hz = timing
                .unit
                .resolve(Some(timing.default), rate.spec().default, bpm);
            let values = settings(effect, &[("Rate", hz)]);
            let insert = process(effect, &values, &dry);
            let gain = rms(&dry) / rms(&insert);
            println!(
                "{name} / {effect:?}: {:+.2} dB match gain, {:.2}% side",
                20. * gain.log10(),
                100. * side_fraction(&insert)
            );
            reel.extend(
                insert
                    .into_iter()
                    .map(|frame| frame.map(|sample| sample * gain as f32)),
            );
        }
    }

    let size = reel.len() as u32 * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for sample in reel.into_iter().flatten() {
        assert!(sample.is_finite() && sample.abs() <= 1.);
        wav.extend(((sample * 32767.) as i16).to_le_bytes());
    }
    fs::write(folder.join("chorus-ab.wav"), wav).unwrap();
}
