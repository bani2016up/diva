use diva_domain::{Command::*, *};
use diva_storage::*;
use std::f64::consts::TAU;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

const RATE: u32 = 48_000;
const HALF: usize = RATE as usize / 2;

fn pcm16(path: &Path, samples: &[[f32; 2]]) {
    let size = samples.len() as u32 * 4;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 4).to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data");
    bytes.extend(size.to_le_bytes());
    for sample in samples.iter().flatten() {
        bytes.extend(((sample * 32767.).round() as i16).to_le_bytes());
    }
    fs::write(path, bytes).unwrap();
}

fn synthetic_phrases() -> Vec<[f32; 2]> {
    (0..3 * HALF)
        .map(|i| {
            let time = (i % HALF) as f64 / f64::from(RATE);
            let sine = |hz: f64| (time * TAU * hz).sin() as f32;
            let edge = ((time * 400.).min(1.) * ((0.5 - time) * 400.).min(1.)) as f32;
            let phrase = match i / HALF {
                0 => [0.35 * sine(264.); 2],
                1 => [
                    0.32 * sine(370.) * ((time * TAU * 3.2).sin() as f32 * 0.4 + 0.6),
                    0.25 * sine(553.) * ((time * TAU * 5.3).cos() as f32 * 0.4 + 0.6),
                ],
                _ => {
                    let age = time % 0.0625;
                    let stroke = if age < 0.025 {
                        (TAU * 20. * age).sin().powi(2) as f32
                    } else {
                        0.
                    };
                    [0.45 * stroke * sine(134.); 2]
                }
            };
            phrase.map(|sample| sample * edge)
        })
        .collect()
}

fn export(files: &ProjectFiles, project: &Project, path: &Path) -> Vec<[f32; 2]> {
    let options = ExportOptions {
        rate: RATE,
        format: WaveFormat::Float32,
        start: Time::ZERO,
        end: Time::new(3, 4),
        ..ExportOptions::defaults(project, &[])
    };
    let report = files
        .export(project, path, &options, ExportConsent::default(), |_| true)
        .unwrap();
    assert_eq!(report.frames, 3 * HALF as u64);
    let mut samples = Vec::new();
    diva_engine::decode_recording(path, |chunk| samples.extend_from_slice(chunk)).unwrap();
    samples
}

#[test]
fn rhythm_wav_matches_offline_after_reopen_and_undo() {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let input = dir.path().join("Source.wav");
    pcm16(&input, &synthetic_phrases());
    let asset = files.collect_recording(&input).unwrap();
    let mut dry = Vec::new();
    let mut audition = Vec::new();
    for effect in [Effect::Tremolo, Effect::AutoPan] {
        let p = Project::new(effect.info().name);
        let player = Node::new(NodeKind::AudioPlayer, "Synthetic phrases", 0., 0.);
        let fx = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
        let keys = effect.rhythm_parameters().unwrap();
        let target = |k| Target::Node(fx.id, k);
        let mut session = Session::new(p.clone()).unwrap();
        session
            .execute(Compound(vec![
                AddNode(player.clone()),
                AddNode(fx.clone()),
                Connect(Connection::new(&player, Port::Out, &fx, 0)),
                Connect(Connection::new(&fx, Port::Out, p.master(), 0)),
                SetTempo(120.),
                SetRecordings(player.id, vec![asset.id], vec![asset.clone()]),
                AddAudioPlacement(AudioPlacement::new(
                    player.id,
                    asset.id,
                    Time::ZERO,
                    Time::new(3, 4),
                )),
                SetValue(target(keys.depth), 100.),
                AddCurve(target(keys.phase)),
            ]))
            .unwrap();
        let snapshot = session.snapshot();
        session
            .execute(SetValue(target(Param::Bypass), 1.))
            .unwrap();
        let bypassed = session.snapshot();
        assert!(session.undo());
        assert_eq!(session.project(), snapshot.as_ref());

        files
            .save_as(session.project(), dir.path(), effect.info().name)
            .unwrap();
        let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
        assert_eq!(&project, snapshot.as_ref());
        let before = export(&files, session.project(), &dir.path().join("Before.wav"));
        let after = export(&reopened, &project, &dir.path().join("After.wav"));
        let bypassed = export(&reopened, &bypassed, &dir.path().join("Bypassed.wav"));
        assert_eq!(before, after);
        let (wet_passages, _) = after.as_chunks::<HALF>();
        let (dry_passages, _) = bypassed.as_chunks::<HALF>();
        for (wet, dry) in wet_passages.iter().zip(dry_passages) {
            assert!(wet.iter().zip(dry).any(|(a, b)| (a[0] - b[0]).abs() > 0.16));
            assert!(
                wet.iter()
                    .flatten()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.)
            );
        }
        let paths = reopened.check(&project).render_paths();
        let mut offline =
            diva_engine::Offline::new(&project, &paths, RATE, Time::ZERO, Time::new(3, 4), 0.)
                .unwrap();
        let mut expected = vec![[0.; 2]; after.len()];
        for chunk in expected.chunks_mut(271) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(after, expected);

        dry = bypassed;
        audition.push(after);
        fs::remove_file(dir.path().join("Before.wav")).unwrap();
        fs::remove_file(dir.path().join("After.wav")).unwrap();
        fs::remove_file(dir.path().join("Bypassed.wav")).unwrap();
    }
    let tremolo = audition.remove(0);
    let pan = audition.remove(0);
    assert_ne!(tremolo, pan);
    if let Some(output) = std::env::var_os("DIVA_RHYTHM_EXAMPLES") {
        write_level_matched(Path::new(&output), [dry, tremolo, pan]);
    }
}

fn write_level_matched(output: &Path, mut audition: [Vec<[f32; 2]>; 3]) {
    fs::create_dir_all(output).unwrap();
    for i in 0..3 {
        let section = (i * HALF)..((i + 1) * HALF);
        let rms = audition.each_ref().map(|samples| {
            let energy: f64 = samples[section.clone()]
                .iter()
                .flatten()
                .map(|v| f64::from(*v).powi(2))
                .sum();
            (energy / (2 * HALF) as f64).sqrt()
        });
        let reference = rms.into_iter().fold(f64::INFINITY, f64::min);
        for (samples, level) in audition.iter_mut().zip(rms) {
            for sample in samples[section.clone()].iter_mut().flatten() {
                *sample *= (reference / level) as f32;
            }
        }
    }
    for (name, samples) in ["dry.wav", "tremolo.wav", "auto-pan.wav"]
        .into_iter()
        .zip(audition)
    {
        pcm16(&output.join(name), &samples);
    }
}
