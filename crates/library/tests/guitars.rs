use diva_domain::*;
use diva_engine::{Instrument, Live, Sampler};
use diva_library::{Library, Sound};
use diva_storage::{ExportConsent, ExportOptions, ProjectFiles, WaveFormat};
use std::fs;

const RATE: u32 = 48_000;
const GUITARS: [(&str, u8, u8); 2] = [
    ("direct-electric-guitar", 35, 86),
    ("archtop-acoustic", 40, 84),
];

fn strike(voice: &mut Sampler, key: u8, velocity: u8) -> Vec<[f32; 2]> {
    voice.note_on(key, velocity, 0., 25.);
    let mut frames = vec![[0.; 2]; 2_400];
    voice.render(&mut frames);
    frames
}

fn peak(frames: &[[f32; 2]]) -> f32 {
    frames.iter().flatten().map(|x| x.abs()).fold(0., f32::max)
}

fn power(frames: &[[f32; 2]]) -> f32 {
    frames.iter().flatten().map(|x| x.powi(2)).sum()
}

fn bank<'a>(library: &'a Library, id: &str) -> &'a Sound {
    library
        .sound(id)
        .unwrap_or_else(|| panic!("missing Guitar instrument {id}"))
}

#[test]
fn guitar_mappings_keep_the_old_ids_and_cover_every_advertised_note() {
    let library = Library::bundled().unwrap();
    for (id, version, range) in [
        ("nylon-guitar", "2019-06-18", (29, 88)),
        ("clean-guitar", "2026-08-07", (35, 86)),
        ("jazz-guitar", "2026-08-07", (35, 86)),
    ] {
        let sound = bank(&library, id);
        assert_eq!((&*sound.version, (sound.low, sound.high)), (version, range));
    }
    for (id, low, high) in GUITARS {
        let sound = bank(&library, id);
        assert_eq!(
            (sound.category.as_str(), sound.low, sound.high),
            ("Guitar", low, high)
        );
        let mut voice = Sampler::load(&sound.sfz, RATE).unwrap();
        for key in low..=high {
            for velocity in [35, 79, 114] {
                voice.reset();
                let frames = strike(&mut voice, key, velocity);
                assert!(peak(&frames) > 0.0002, "silent {id} {key} {velocity}");
            }
        }
        for key in [low - 1, high + 1] {
            voice.reset();
            assert_eq!(peak(&strike(&mut voice, key, 100)), 0.);
        }
    }
}

#[test]
fn guitar_dynamics_change_the_attack_and_repeated_picks_alternate() {
    let library = Library::bundled().unwrap();
    for (id, _, _) in GUITARS {
        let mut voice = Sampler::load(&bank(&library, id).sfz, RATE).unwrap();
        for key in [40, 55, 64] {
            voice.reset();
            let soft = strike(&mut voice, key, 48);
            voice.reset();
            let first = strike(&mut voice, key, 114);
            voice.note_off(key);
            let mut released = vec![[0.; 2]; 28_800];
            voice.render(&mut released);
            assert_eq!(voice.active_voices(), 0, "{id} {key} release");
            assert!(peak(&released[24_000..]) < 1e-6);
            let late_release = peak(&released[3_000..8_000]);
            if id == "archtop-acoustic" {
                assert!(late_release > 1e-4, "{key} missing release sample");
            } else {
                assert!(late_release < 1e-5, "{key} direct pluck keeps ringing");
            }
            let second = strike(&mut voice, key, 114);
            assert!(power(&first) > 1.4 * power(&soft), "{id} {key} velocity");
            let similarity = first
                .iter()
                .zip(&second)
                .map(|(a, b)| a[0] * b[0] + a[1] * b[1])
                .sum::<f32>()
                / (power(&first) * power(&second)).sqrt();
            assert!(similarity < 0.999, "{id} {key} repeated the same pick");
        }
    }
}

fn effect(name: &str) -> Effect {
    Effect::ALL
        .into_iter()
        .find(|effect| effect.info().id == name)
        .unwrap_or_else(|| panic!("missing registered processor {name}"))
}

#[test]
fn guitar_chains_audition_play_and_export_from_a_relocated_project() {
    let library = Library::bundled().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let amp_kind = effect("guitar-amp");
    let cabinet_kind = effect("guitar-cabinet");
    for (id, low, high) in GUITARS {
        let sound = bank(&library, id);
        let mut files = ProjectFiles::scratch();
        let mut song = Project::new(&sound.name);
        song.bpm = 120.;
        let osc = Node::new(NodeKind::Oscillator, "Picks", 0., 0.);
        let instrument = Node::new(NodeKind::Instrument, &sound.name, 200., 30.);
        let mut amp = Node::new(NodeKind::Effect(amp_kind), "Amp", 400., 30.);
        let mut cab = Node::new(NodeKind::Effect(cabinet_kind), "Cabinet", 600., 30.);
        amp.controls.insert(amp_kind.params()[0], 2.);
        cab.controls.insert(cabinet_kind.params()[0], 1.);
        let osc_id = osc.id;
        let instrument_id = instrument.id;
        let amp_mode = Target::Node(amp.id, amp_kind.params()[0]);
        let cab_mode = Target::Node(cab.id, cabinet_kind.params()[0]);
        let mut pattern = Pattern::new("Picks", Time::ONE);
        for (i, (pitch, velocity)) in [(low, 88), (low, 110), (55, 118), (high, 48)]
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
            .push(Placement::new(osc_id, &pattern, Time::ZERO));
        song.patterns.push(pattern);
        song.connections.extend([
            Connection::new(&osc, Port::Out, &instrument, 0),
            Connection::new(&instrument, Port::Out, &amp, 0),
            Connection::new(&amp, Port::Out, &cab, 0),
            Connection::new(&cab, Port::Out, song.master(), 0),
        ]);
        song.nodes.extend([osc, instrument, amp, cab]);
        let mut session = Session::new(song).unwrap();

        // Remove the disposable source after collecting it into a saved project.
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
            .execute(Command::SetPatch(instrument_id, patch, assets))
            .unwrap();
        let opts = ExportOptions {
            start: Time::ZERO,
            end: Time::new(1, 2),
            rate: RATE,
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
            assert!(report.peak > 0.001 && report.peak < 1., "{id} {report:?}");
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
        assert!(reopened.requirements.is_empty());
        assert!(checked.paths[&instrument_id].starts_with(moved.canonicalize().unwrap()));
        assert_eq!(reopened.value(amp_mode, Time::ZERO), Some(2.));
        assert_eq!(reopened.value(cab_mode, Time::ZERO), Some(1.));
        assert!(reopened.assets.iter().all(|asset| {
            asset.path.starts_with("Assets/") && moved.join(&asset.path).is_file()
        }));
        let actual = render(&fresh, &reopened, "after");
        assert!(actual == expected, "{id} WAV changed after relocation");

        let mut live = Live::prepare(
            &reopened,
            &checked.render_paths(),
            &checked.instruments,
            RATE,
        )
        .unwrap();
        let mut frames = vec![[0.; 2]; 9_600];
        live.audition(osc_id, 55, 110);
        live.read(&mut frames).unwrap();
        assert!(peak(&frames) > 0.001, "silent audition {id}");
        assert_eq!(live.position(), 0.);
        live.stop();
        live.play();
        live.read(&mut frames).unwrap();
        assert!(peak(&frames) > 0.001, "silent playback {id}");
        assert!(live.position() > 0.);
    }
}
