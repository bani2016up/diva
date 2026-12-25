use diva_engine::{Instrument, Sampler};
use diva_library::Library;

fn hit(voice: &mut Sampler, key: u8, velocity: u8) -> (f64, f64) {
    voice.reset();
    let mut total = 0.;
    let mut side = 0.;
    voice.note_on(key, velocity, 0., 180.);
    for _ in 0..94 {
        let mut block = [[0.; 2]; 128];
        voice.render(&mut block);
        for [l, r] in block {
            assert!(l.is_finite() && r.is_finite());
            total += f64::from(l).powi(2) + f64::from(r).powi(2);
            side += f64::from(l - r).powi(2);
        }
    }
    voice.note_off(key);
    (total, side)
}

#[test]
fn piano_library_keeps_the_starters_and_adds_expressive_acoustic_keys() {
    let library = Library::bundled().unwrap();
    assert!(library.sound("upright-piano").is_some() && library.sound("fm-piano").is_some());
    let candidates: Vec<_> = library
        .sounds
        .iter()
        .filter(|s| {
            s.category == "Keys"
                && s.id != "upright-piano"
                && s.aliases.iter().any(|a| a == "acoustic piano")
        })
        .collect();
    assert!(
        !candidates.is_empty(),
        "no additional acoustic piano in the Library"
    );
    for sound in candidates {
        assert_eq!((sound.low, sound.high), (21, 108));
        let mut instrument = Sampler::load(&sound.sfz, 48_000).unwrap();
        for key in [21, 36, 48, 60, 69, 84, 96, 108] {
            let soft = hit(&mut instrument, key, 36);
            let hard = hit(&mut instrument, key, 116);
            assert!(
                soft.0 > 1e-8 && hard.0 > soft.0 * 1.5,
                "{} {key}: {soft:?} → {hard:?}",
                sound.id
            );
            assert!(
                hard.1 > hard.0 * 1e-6,
                "{} key {key} has no stereo response",
                sound.id
            );
        }
    }
}

#[test]
fn piano_library_reopens_and_exports_both_instruments_from_the_moved_folder() {
    use diva_domain::*;
    use diva_storage::{ExportConsent, ExportOptions, ProjectFiles, WaveFormat};
    use std::fs;
    use tempfile::tempdir;
    for id in ["concert-grand", "soft-piano"] {
        let library = Library::bundled().unwrap();
        let sound = library.sound(id).expect("stable piano ID");
        let mut files = ProjectFiles::scratch();
        let mut song = Project::new("Keyboard");
        song.bpm = 120.;
        let source = Node::new(NodeKind::Oscillator, "Notes", 0., 0.);
        let instrument = Node::new(NodeKind::Instrument, &sound.name, 200., 30.);
        let mut pattern = Pattern::new("Test", Time::ONE);
        for (i, key) in [36, 60, 67, 72, 84].into_iter().enumerate() {
            pattern.notes.push(Note::new(
                key,
                Time::new(i as i64, 32),
                Time::new(1, 8),
                60 + i as u8 * 12,
            ));
        }
        song.placements
            .push(Placement::new(source.id, &pattern, Time::ZERO));
        song.patterns.push(pattern);
        song.connections
            .push(Connection::new(&source, Port::Out, &instrument, 0));
        song.connections
            .push(Connection::new(&instrument, Port::Out, song.master(), 0));
        let target = instrument.id;
        song.nodes.extend([source, instrument]);
        let mut session = Session::new(song).unwrap();
        let (patch, assets) = files
            .collect(&sound.sfz, &sound.name, &sound.version)
            .unwrap();
        session
            .execute(Command::SetPatch(target, patch, assets))
            .unwrap();
        let dir = tempdir().unwrap();
        let opts = ExportOptions {
            start: Time::ZERO,
            end: Time::new(1, 2),
            rate: 48000,
            format: WaveFormat::Float32,
            tail_seconds: 0.,
            normalize: false,
        };
        let render = |files: &ProjectFiles, p: &Project, label: &str| {
            let path = dir.path().join(label);
            let report = files
                .export(p, &path, &opts, ExportConsent::default(), |_| true)
                .unwrap();
            assert_eq!(report.frames, 48000);
            assert!(report.peak > 0.001 && report.peak < 1.);
            fs::read(path).unwrap()
        };
        let expected = render(&files, session.project(), "before.wav");
        files
            .save_as(session.project(), dir.path(), "Keys")
            .unwrap();
        let moved = dir.path().join("Moved");
        fs::rename(files.root().unwrap(), &moved).unwrap();
        drop(files);
        drop(library);
        let (fresh, reopened) = ProjectFiles::open(&moved).unwrap();
        let checked = fresh.check(&reopened);
        assert!(checked.is_ready());
        assert!(checked.paths[&target].starts_with(moved.canonicalize().unwrap()));
        assert!(
            reopened
                .assets
                .iter()
                .all(|a| moved.join(&a.path).is_file() && a.path.starts_with("Assets/"))
        );
        let mut moved_voice = Sampler::load(&checked.paths[&target], 48_000).unwrap();
        let (energy, stereo) = hit(&mut moved_voice, 60, 110);
        assert!(energy > 1e-4 && stereo > 1e-7);
        let actual = render(&fresh, &reopened, "after.wav");
        assert!(expected == actual, "{id} WAV changed after relocation");
    }
}

#[test]
fn piano_library_crossfades_are_playable_through_the_velocity_range() {
    let library = Library::bundled().unwrap();
    for id in ["concert-grand", "soft-piano"] {
        let mut voice = Sampler::load(&library.sound(id).unwrap().sfz, 48000).unwrap();
        for key in [36, 60, 72] {
            let mut last = None::<f64>;
            let mut worst: f64 = 0.;
            for v in 24..=127 {
                let (energy, _) = hit(&mut voice, key, v);
                let db = 10. * energy.log10();
                if let Some(old) = last {
                    worst = worst.max((db - old).abs());
                }
                last = Some(db);
            }
            println!("{id} key {key} largest adjacent velocity change {worst:.3} dB");
            assert!(
                worst < 1.5,
                "{id} {key} velocity discontinuity {worst:.2} dB"
            );
        }
    }
}

#[test]
fn piano_library_releases_decay_to_silence_even_after_dense_chords() {
    let library = Library::bundled().unwrap();
    for id in ["concert-grand", "soft-piano"] {
        let mut voice = Sampler::load(&library.sound(id).unwrap().sfz, 48_000).unwrap();
        let mut block = [[0.; 2]; 128];
        let mut voices = 0;
        for i in 0..6 {
            for pitch in 32..48 {
                voice.note_on(pitch + i * 6, 90, 0., 640.);
            }
            for _ in 0..12 {
                voice.render(&mut block);
                voices = voices.max(voice.active_voices());
                assert!(block.iter().flatten().all(|v| v.is_finite()));
            }
            for pitch in 32..48 {
                voice.note_off(pitch + i * 6);
            }
        }
        let mut early = 0f64;
        let mut late = 0f64;
        for chunk in 0..2250 {
            voice.render(&mut block);
            voices = voices.max(voice.active_voices());
            for &sample in block.iter().flatten() {
                assert!(sample.is_finite());
                if (30..80).contains(&chunk) {
                    early += f64::from(sample).powi(2);
                }
                if chunk >= 2200 {
                    late += f64::from(sample).powi(2);
                }
            }
        }
        println!("{id}: peak {voices} voices, release energies {early} and {late}");
        assert!((16..=64).contains(&voices) && early > 1e-5);
        assert!(late < 1e-8 && voice.active_voices() == 0);
    }
}

#[test]
fn piano_library_trimmed_samples_start_smoothly_at_zero_attack() {
    let library = Library::bundled().unwrap();
    let mut voice = Sampler::load(&library.sound("soft-piano").unwrap().sfz, 48_000).unwrap();
    for key in 21..=108 {
        for velocity in [40, 127] {
            voice.reset();
            voice.note_on(key, velocity, 0., 180.);
            let mut out = [[0.; 2]; 128];
            voice.render(&mut out);
            for channel in 0..2 {
                let first = out[0][channel].abs();
                let adjacent = out
                    .windows(2)
                    .map(|p| (p[1][channel] - p[0][channel]).abs())
                    .fold(0., f32::max);
                assert!(
                    first <= adjacent.max(1e-5),
                    "key {key} velocity {velocity} channel {channel}: first {first}, next {adjacent}"
                );
            }
            voice.note_off(key);
        }
    }
}

#[test]
fn piano_layers_avoid_cumulative_cancellation_across_the_keyboard() {
    let library = Library::bundled().unwrap();
    let mut failures = Vec::new();
    for (id, ranges) in [
        ("concert-grand", &[(35, 65), (80, 110)][..]),
        ("soft-piano", &[(52, 87)][..]),
    ] {
        let sound = library.sound(id).unwrap();
        let mut voice = Sampler::load(&sound.sfz, 48_000).unwrap();
        let mut worst = (0., 0, 0);
        for key in sound.low..=sound.high {
            for &(start, end) in ranges {
                let mut peak = f64::NEG_INFINITY;
                let mut loss = (0., start);
                for velocity in (start..end).step_by(3).chain([end]) {
                    let level = 10. * hit(&mut voice, key, velocity).0.log10();
                    assert!(level.is_finite(), "{id} {key} {velocity} silent");
                    if peak - level > loss.0 {
                        loss = (peak - level, velocity);
                    }
                    peak = peak.max(level);
                }
                if loss.0 > worst.0 {
                    worst = (loss.0, key, loss.1);
                }
                if loss.0 > 1.5 {
                    failures.push(format!(
                        "{id} key {key} lost {:.2} dB at velocity {}",
                        loss.0, loss.1
                    ));
                }
            }
        }
        println!(
            "{id} largest loss {:.3} dB on key {} at velocity {}",
            worst.0, worst.1, worst.2
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
