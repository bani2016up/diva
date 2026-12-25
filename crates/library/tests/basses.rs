use diva_engine::{Instrument, Sampler};
use diva_library::Library;

const BASSES: [(&str, u8, u8); 3] = [
    ("hollow-bass", 23, 64),
    ("growl-bass", 25, 63),
    ("upright-bass", 21, 60),
];

fn eighth(voice: &mut Sampler, pitch: u8, velocity: u8) -> Vec<f32> {
    let mut frames = vec![[0.; 2]; 12_000];
    voice.note_on(pitch, velocity, 0., 55.);
    voice.render(&mut frames[..9_600]);
    voice.note_off(pitch);
    voice.render(&mut frames[9_600..]);
    frames
        .into_iter()
        .map(|[l, r]| {
            assert!(l.is_finite() && r.is_finite());
            (l + r) * 0.5
        })
        .collect()
}

fn energy(samples: &[f32]) -> f64 {
    samples.iter().map(|&x| f64::from(x).powi(2)).sum()
}

#[test]
fn old_basses_keep_their_ids_versions_and_registers() {
    let library = Library::bundled().unwrap();
    for (id, version, range) in [
        ("finger-bass", "2019-09-30", (26, 45)),
        ("picked-bass", "2019-09-30", (26, 46)),
        ("lately-bass", "2024-04-09", (21, 103)),
    ] {
        let sound = library.sound(id).unwrap();
        assert_eq!(sound.category, "Bass");
        assert_eq!(sound.version, version);
        assert_eq!((sound.low, sound.high), range);
        assert!(sound.sfz.ends_with(format!("{id}/patch.sfz")));
    }
}

#[test]
fn bass_layers_keep_attack_variation_and_do_not_cancel_each_other() {
    let library = Library::bundled().unwrap();
    for (id, lo, hi) in BASSES {
        let sound = library.sound(id).unwrap_or_else(|| panic!("missing {id}"));
        assert_eq!(sound.category, "Bass");
        assert_eq!((sound.low, sound.high), (lo, hi));
        let mut voice = Sampler::load(&sound.sfz, 48_000).unwrap();
        let mut worst = 0_f64;
        for key in lo..=hi {
            assert!(sound.supports(key));
            let mut max_db = [f64::NEG_INFINITY; 2];
            let mut soft = [0.; 2];
            // Compare each alternating take with itself when increasing velocity.
            for velocity in [40]
                .into_iter()
                .chain((63..=96).step_by(3))
                .chain([118, 127])
            {
                voice.reset();
                let a = eighth(&mut voice, key, velocity);
                let b = eighth(&mut voice, key, velocity);
                for (idx, strike) in [&a, &b].into_iter().enumerate() {
                    let power = energy(strike);
                    assert!(power > 1e-4, "{id} {key} {velocity} silent");
                    if velocity == 40 {
                        soft[idx] = power;
                    }
                    if velocity == 118 {
                        assert!(power > soft[idx] * 1.5, "{id} {key} lacks dynamics");
                    }
                    let level = 10. * power.log10();
                    let drop = max_db[idx] - level;
                    assert!(
                        drop <= 1.5,
                        "{id} {key} velocity {velocity} take {idx} lost {drop:.2} dB"
                    );
                    worst = worst.max(drop);
                    max_db[idx] = max_db[idx].max(level);
                }
                let residual = a
                    .iter()
                    .zip(&b)
                    .map(|(x, y)| f64::from(x - y).powi(2))
                    .sum::<f64>()
                    / energy(&a);
                assert!(
                    residual >= 0.02,
                    "{id} {key} velocity {velocity} repeats a strike, residual {residual}"
                );
            }
        }
        println!("{id} largest drop {worst:.3} dB");
    }
}

#[test]
fn bass_attacks_start_quickly_and_release_cleanly_at_both_ends_of_each_mapping() {
    let library = Library::bundled().unwrap();
    for (id, lo, hi) in BASSES {
        let sound = library.sound(id).unwrap_or_else(|| panic!("missing {id}"));
        let mut voice = Sampler::load(&sound.sfz, 44_100).unwrap();
        for key in [lo, 28, 40, hi] {
            for velocity in [40, 88, 127] {
                voice.reset();
                let mut note = vec![[0.; 2]; 44_100 * 3];
                voice.note_on(key, velocity, 0., 160.);
                for block in note.chunks_mut(127) {
                    voice.render(block);
                }
                assert!(note.iter().flatten().all(|s| s.is_finite()));
                let peak = note.iter().map(|[v, _]| v.abs()).fold(0., f32::max);
                assert!(
                    peak > 1e-4 && peak < 1.,
                    "{id} {key} {velocity} peak {peak}"
                );
                assert!(note[0][0].abs() < 1e-4);
                let onset = note
                    .iter()
                    .position(|[v, _]| v.abs() > peak * 0.05)
                    .unwrap();
                assert!(onset < 882, "{id} {key} {velocity} onset {onset}");
                // The native pan law can apply slightly different gains at centre.
                let side = note
                    .iter()
                    .map(|[l, r]| f64::from(l - r).powi(2))
                    .sum::<f64>();
                let mid = note
                    .iter()
                    .map(|[l, r]| f64::from(l + r).powi(2))
                    .sum::<f64>();
                assert!(
                    side < mid * 1e-6,
                    "{id} {key} {velocity} side/mid power {}",
                    side / mid
                );
                if key == 28 {
                    assert!(
                        note[44_100..88_200]
                            .iter()
                            .any(|[v, _]| v.abs() > peak * 0.005),
                        "{id} lost the sustained low E"
                    );
                }
                voice.note_off(key);
                voice.render(&mut note[..44_100]);
                assert!(
                    note[40_000..44_100]
                        .iter()
                        .flatten()
                        .all(|v| v.abs() < 1e-6)
                );
                assert_eq!(voice.active_voices(), 0);
            }
        }
        for key in [lo - 1, hi + 1] {
            voice.reset();
            assert!(eighth(&mut voice, key, 100).iter().all(|v| *v == 0.));
        }
    }
}
