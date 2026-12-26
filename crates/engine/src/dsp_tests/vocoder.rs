use super::*;

fn configuration() -> (Effect, Controls) {
    let effect = serde_json::from_str("\"vocoder\"").unwrap();
    let mut keys = Node::new(NodeKind::Effect(effect), "Vocoder", 0., 0.).controls;
    for (name, value) in [
        ("vocoderAttack", 4.),
        ("vocoderRelease", 20.),
        ("vocoderUnvoiced", 0.),
        ("vocoderMix", 100.),
    ] {
        let key = serde_json::from_value(serde_json::json!(name)).unwrap();
        keys.insert(key, value);
    }
    (effect, keys)
}

fn key(name: &str) -> Param {
    serde_json::from_value(serde_json::json!(name)).unwrap()
}

fn tone(index: usize, hz: f32, rate: u32) -> f32 {
    (std::f32::consts::TAU * hz * index as f32 / rate as f32).sin()
}

#[test]
fn vocoder_transfers_spectral_energy_without_transferring_the_modulator_signal() {
    let (kind, keys) = configuration();
    let mut vocoder = EffectUnit::new(kind, RATE, 0);
    assert_eq!(vocoder.latency(), 0);
    for shift in [0., 12.] {
        vocoder.reset();
        let mut keys = keys.clone();
        keys.insert(key("vocoderShift"), shift);
        let mut energy = [[0f64; 2]; 3];
        for i in 0..24_000 {
            let phases = [440., 880., 1777.].map(|hz| {
                let phase = std::f32::consts::TAU * hz * i as f32 / RATE as f32;
                phase.sin_cos()
            });
            let bands = phases.map(|(sine, _)| sine);
            // Opposite polarities prove the analyser observes stereo energy.
            let voice = 0.3 * bands[0] + 0.002 * bands[2];
            let wet = vocoder.process_keyed(
                [0.25 * (bands[0] + bands[1]), 0.],
                Some([voice, -voice]),
                &keys,
                false,
            );
            assert_eq!(wet[1], 0.);
            if i >= 12_000 {
                for (value, (sine, cosine)) in energy.iter_mut().zip(phases) {
                    value[0] += f64::from(wet[0] * sine);
                    value[1] += f64::from(wet[0] * cosine);
                }
            }
        }
        // Synthesis can rotate the carrier phase. Measure the tone's magnitude.
        let energy = energy.map(|[sine, cosine]| sine.hypot(cosine) / 12_000.);
        let focus = usize::from(shift > 0.);
        assert!(energy[focus] > 0.02, "shift {shift}, energy {energy:?}");
        assert!(
            energy[focus] > energy[1 - focus] * 2.,
            "shift {shift}, energy {energy:?}"
        );
        assert!(energy[2] < 0.002, "voice leakage {energy:?}");
    }
}

#[test]
fn vocoder_missing_inputs_bypass_and_mix_never_emit_a_dry_modulator() {
    let (kind, mut keys) = configuration();
    let mut vocoder = EffectUnit::new(kind, RATE, 0);
    keys.insert(key("vocoderUnvoiced"), 100.);
    let dry = [0.4, -0.3];
    for i in 0..3000 {
        let key = [0.5 * tone(i, 6000., RATE); 2];
        assert_eq!(
            vocoder.process_keyed([0.; 2], Some(key), &keys, false),
            [0.; 2]
        );
        assert_eq!(vocoder.process_keyed(dry, None, &keys, false), [0.; 2]);
    }
    assert_eq!(vocoder.process_keyed(dry, Some([1.; 2]), &keys, true), dry);
    keys.insert(key("vocoderMix"), 0.);
    assert_eq!(vocoder.process_keyed(dry, None, &keys, false), dry);
    keys.insert(key("vocoderMix"), 30.);
    let output = vocoder.process_keyed(dry, None, &keys, false);
    for (out, dry) in output.into_iter().zip(dry) {
        assert!((out - dry * 0.7).abs() < 1e-7);
    }
}

#[test]
fn vocoder_tracks_a_drum_envelope_and_resolves_unvoiced_detail() {
    let (kind, mut keys) = configuration();
    let mut vocoder = EffectUnit::new(kind, RATE, 0);
    let mut results = [[0.; 3]; 2];
    for (trial, unvoiced) in [0., 100.].into_iter().enumerate() {
        vocoder.reset();
        keys.insert(key("vocoderUnvoiced"), unvoiced);
        for i in 0..24_000 {
            let t = i % 12_000;
            let voice = if t < 1440 {
                (0.25 * tone(i, 360., RATE) + 0.4 * tone(i, 6200., RATE))
                    * (-(t as f32) / 540.).exp()
            } else {
                0.
            };
            let carrier = [0.35 * tone(i, 360., RATE); 2];
            let wet = vocoder.process_keyed(carrier, Some([voice; 2]), &keys, false);
            if (200..2000).contains(&t) {
                results[trial][0] += wet[0] * wet[0];
                results[trial][1] += (wet[0] - wet[1]).powi(2);
            } else if (10_000..12_000).contains(&t) {
                results[trial][2] += wet[0] * wet[0];
            }
        }
    }
    assert!(
        results[0][0] > 0.05,
        "unresponsive drum envelope: {results:?}"
    );
    assert!(
        results[0][0] > results[0][2] * 1000.,
        "insufficient gating: {results:?}"
    );
    assert_eq!(results[0][1], 0.);
    assert!(
        results[1][1] > 0.001,
        "missing consonant synthesis: {results:?}"
    );
}

#[test]
fn vocoder_preserves_both_formants_of_distinct_vowels() {
    let (kind, mut keys) = configuration();
    let mut vocoder = EffectUnit::new(kind, RATE, 0);
    keys.extend([
        (Param::VocoderBands, 3.),
        (Param::VocoderAttack, 2.),
        (Param::VocoderRelease, 16.),
    ]);
    // An open /ɑ/ and a close /i/ share a 120 Hz pitch. Their first two
    // formant centers differ, independently of the source level and rhythm.
    let vowels = [[720., 1200.], [360., 2400.]];
    let carrier: [f32; 400] = std::array::from_fn(|i| {
        (1..=64)
            .map(|h| tone(i + 73, 120. * h as f32, RATE) * 0.10 / (h as f32).sqrt())
            .sum()
    });
    let mut signatures = [[0.; 4]; 2];
    for (vowel, formants) in vowels.into_iter().enumerate() {
        let voice: [f32; 400] = std::array::from_fn(|i| {
            (1..=40)
                .map(|h| {
                    let hz = 120. * h as f32;
                    let near =
                        |center: f32, width: f32| (-0.5 * ((hz - center) / width).powi(2)).exp();
                    let envelope = near(formants[0], 82.) + 0.64 * near(formants[1], 150.);
                    0.23 * envelope * tone(i, hz, RATE)
                })
                .sum()
        });
        let mut response = [[0.; 2]; 4];
        vocoder.reset();
        for i in 0..9600 {
            let wet = vocoder.process_keyed(
                [carrier[i % 400]; 2],
                Some([voice[i % 400]; 2]),
                &keys,
                false,
            );
            if i >= 4800 {
                for (probe, hz) in response.iter_mut().zip([360., 720., 1200., 2400.]) {
                    let phase = std::f32::consts::TAU * hz * (i % 400) as f32 / RATE as f32;
                    let (sine, cosine) = phase.sin_cos();
                    probe[0] += wet[0] * sine;
                    probe[1] += wet[0] * cosine;
                }
            }
        }
        signatures[vowel] = response.map(|[sine, cosine]| sine.hypot(cosine) / 2400.);
    }
    let [open, close] = signatures;
    assert!(
        open[1] > open[0] * 2. && close[0] > close[1] * 2.,
        "F1 contrast {signatures:?}"
    );
    assert!(
        open[2] > open[3] * 3. && close[3] > close[2] * 3.,
        "F2 contrast {signatures:?}"
    );
    assert!(
        close[3] > close[0] * 0.55,
        "high formant buried under F1: {signatures:?}"
    );
}

#[test]
fn vocoder_shapes_unvoiced_noise_with_the_modulator_spectrum() {
    let (kind, mut keys) = configuration();
    let mut vocoder = EffectUnit::new(kind, RATE, 0);
    keys.extend([(Param::VocoderBands, 3.), (Param::VocoderUnvoiced, 100.)]);
    let mut bands = [[0f32; 2]; 2];
    for (trial, hz) in [2700., 6100.].into_iter().enumerate() {
        vocoder.reset();
        let mut response = [[[0.; 2]; 9]; 2];
        for i in 0..9600 {
            let carrier = tone(i, 220., RATE) * 0.3;
            let modulator = tone(i, hz, RATE) * 0.4;
            let [left, right] =
                vocoder.process_keyed([carrier; 2], Some([modulator; 2]), &keys, false);
            if i < 1600 {
                continue;
            }
            // Identical tonal carriers cancel in L–R. The difference measures
            // only the two independent generated noise signals.
            for (probes, center) in response.iter_mut().zip([2700., 6100.]) {
                for (probe, offset) in probes.iter_mut().zip(-4..=4) {
                    let phase = std::f32::consts::TAU * (center + 55. * offset as f32) * i as f32
                        / RATE as f32;
                    let (sine, cosine) = phase.sin_cos();
                    probe[0] += (left - right) * sine;
                    probe[1] += (left - right) * cosine;
                }
            }
        }
        bands[trial] = response.map(|probes| probes.iter().map(|[a, b]| a * a + b * b).sum());
    }
    for (trial, power) in bands.iter().enumerate() {
        assert!(
            power[trial] > power[1 - trial] * 8.,
            "fricative band power {bands:?}"
        );
    }
}
