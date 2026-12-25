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

#[test]
fn bass_library_reopens_and_exports_from_the_moved_project() {
    use diva_domain::*;
    use diva_storage::{ExportConsent, ExportOptions, ProjectFiles, WaveFormat};
    use std::fs;

    let library = Library::bundled().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for (id, low, high) in BASSES {
        let sound = library.sound(id).unwrap_or_else(|| panic!("missing {id}"));
        let mut files = ProjectFiles::scratch();
        let mut song = Project::new(&sound.name);
        song.bpm = 120.;
        let source = Node::new(NodeKind::Oscillator, "Bass phrase", 0., 0.);
        let instrument = Node::new(NodeKind::Instrument, &sound.name, 200., 30.);
        let target = instrument.id;
        let mut pattern = Pattern::new("Bass", Time::ONE);
        for (i, (pitch, velocity)) in [(low, 88), (low, 88), (28, 118), (high, 40)]
            .into_iter()
            .enumerate()
        {
            pattern.notes.push(Note::new(
                pitch,
                Time::new(i as i64, 16),
                Time::new(1, 16),
                velocity,
            ));
        }
        song.placements
            .push(Placement::new(source.id, &pattern, Time::ZERO));
        song.patterns.push(pattern);
        song.connections
            .push(Connection::new(&source, Port::Out, &instrument, 0));
        song.connections
            .push(Connection::new(&instrument, Port::Out, song.master(), 0));
        song.nodes.extend([source, instrument]);
        let mut session = Session::new(song).unwrap();

        // Import a disposable copy so the test can remove the source after saving.
        let source_root = dir.path().join("Source");
        let patch_dir = sound.sfz.parent().unwrap();
        fs::create_dir_all(source_root.join("samples")).unwrap();
        for entry in fs::read_dir(patch_dir.join("samples")).unwrap() {
            let entry = entry.unwrap();
            fs::copy(
                entry.path(),
                source_root.join("samples").join(entry.file_name()),
            )
            .unwrap();
        }
        let source_patch = source_root.join("patch.sfz");
        fs::copy(&sound.sfz, &source_patch).unwrap();
        let (patch, assets) = files
            .collect(&source_patch, &sound.name, &sound.version)
            .unwrap();
        session
            .execute(Command::SetPatch(target, patch, assets))
            .unwrap();
        let opts = ExportOptions {
            start: Time::ZERO,
            end: Time::new(1, 2),
            rate: 48_000,
            format: WaveFormat::Float32,
            tail_seconds: 0.,
            normalize: false,
        };
        let render = |files: &ProjectFiles, song: &Project, suffix| {
            let path = dir.path().join(format!("{id}-{suffix}.wav"));
            let report = files
                .export(song, &path, &opts, ExportConsent::default(), |_| true)
                .unwrap();
            assert_eq!(report.frames, 48_000);
            assert!(report.peak > 0.001 && report.peak < 1.);
            fs::read(path).unwrap()
        };
        let expected = render(&files, session.project(), "before");
        files.save_as(session.project(), dir.path(), id).unwrap();
        let moved = dir.path().join(format!("{id}-moved"));
        fs::rename(files.root().unwrap(), &moved).unwrap();
        drop(files);
        fs::remove_dir_all(&source_root).unwrap();

        let (fresh, reopened) = ProjectFiles::open(&moved).unwrap();
        let checked = fresh.check(&reopened);
        assert!(checked.is_ready());
        assert!(checked.paths[&target].starts_with(moved.canonicalize().unwrap()));
        assert!(reopened.assets.iter().all(|asset| {
            asset.path.starts_with("Assets/") && moved.join(&asset.path).is_file()
        }));
        let actual = render(&fresh, &reopened, "after");
        assert!(actual == expected, "{id} WAV changed after relocation");
    }
}
