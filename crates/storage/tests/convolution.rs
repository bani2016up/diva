use diva_domain::*;
use diva_storage::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

fn mono(dir: &Path, name: &str, samples: &[i16]) -> PathBuf {
    let path = dir.join(name);
    let bytes = 2 * samples.len() as u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    for sample in samples {
        wav.extend(sample.to_le_bytes());
    }
    fs::write(&path, wav).unwrap();
    path
}

#[test]
fn convolution_replacement_undo_relocation_repair_and_float_export() {
    let source = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let project = Project::new("Portable IR");
    let hit = files
        .collect_recording(&mono(source.path(), "Hit.wav", &[16384]))
        .unwrap();
    let mut capture = vec![0; 40_000];
    capture[32] = 8192;
    capture[32_032] = 16384;
    let room = files
        .collect_recording(&mono(source.path(), "Room.wav", &capture))
        .unwrap();
    let hall = files
        .collect_recording(&mono(source.path(), "Hall.wav", &[8192]))
        .unwrap();
    let mut song = project;
    song.bpm = 120.;
    let mut input = Node::new(NodeKind::AudioPlayer, "Input", 0., 0.);
    input.recordings.push(hit.id);
    song.audio_placements.push(AudioPlacement::new(
        input.id,
        hit.id,
        Time::ZERO,
        Time::new(1, 4),
    ));
    song.assets.push(hit);
    let mut fx = Node::new(
        NodeKind::Effect(Effect::ConvolutionReverb),
        "Convolution Reverb",
        0.,
        0.,
    );
    fx.sync.clear();
    fx.controls.insert(Param::ConvolutionPreDelay, 0.);
    fx.controls.insert(Param::ConvolutionMix, 100.);
    let id = fx.id;
    song.connections.extend([
        Connection::new(&input, Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, song.master(), 0),
    ]);
    song.nodes.extend([input, fx]);
    let mut session = Session::new(song).unwrap();
    let response = ImpulseResponse {
        recording: room.id,
        start: 32,
        end: Some(32_033),
        decay_db: 20.,
    };
    session
        .execute(Command::SetImpulseResponse(
            id,
            Some(response),
            Some(room.clone()),
        ))
        .unwrap();
    let before = session.snapshot();
    let empty = Command::SetImpulseResponse(
        id,
        Some(ImpulseResponse {
            start: 10,
            end: Some(10),
            ..response
        }),
        None,
    );
    assert!(session.execute(empty).is_err());
    session
        .execute(Command::SetImpulseResponse(
            id,
            Some(ImpulseResponse::new(hall.id)),
            Some(hall.clone()),
        ))
        .unwrap();
    assert!(!session.project().assets.contains(&room));
    assert!(session.undo());
    assert_eq!(session.project(), before.as_ref());

    let saved = tempdir().unwrap();
    files
        .save_as(session.project(), saved.path(), "Capture")
        .unwrap();
    let dest = tempdir().unwrap();
    let relocated = dest.path().join("Moved");
    fs::rename(files.root().unwrap(), &relocated).unwrap();
    drop((source, saved, files));
    let (files, reopened) = ProjectFiles::open(&relocated).unwrap();
    assert_eq!(&reopened, before.as_ref());
    let report = files.check(&reopened);
    assert!(report.is_ready(), "{:?}", report.issues);
    let ir_path = &report.recordings[&room.id];
    let backup = dest.path().join("Backup.wav");
    fs::rename(ir_path, &backup).unwrap();
    let missing = files.check(&reopened);
    assert!(!missing.is_ready());
    assert_eq!(missing.issues[0].asset, Some(room.id));
    assert_eq!(missing.issues[0].nodes, [id]);
    assert!(
        files
            .locate(
                &reopened,
                room.id,
                &report.recordings[&reopened.assets[0].id]
            )
            .is_err()
    );
    files.locate(&reopened, room.id, &backup).unwrap();
    assert!(files.check(&reopened).is_ready());

    let output = dest.path().join("Export.wav");
    let mut options = ExportOptions::defaults(&reopened, &[]);
    options.end = Time::new(1, 4);
    options.format = WaveFormat::Float32;
    options.tail_seconds = 0.4;
    files
        .export(
            &reopened,
            &output,
            &options,
            ExportConsent::default(),
            |_| true,
        )
        .unwrap();
    let mut frames = vec![];
    diva_engine::decode_recording(&output, |data| frames.extend_from_slice(data)).unwrap();
    assert_eq!(frames.len(), 43_200);
    for (i, frame) in frames.iter().enumerate() {
        let expected = match i {
            0 => 0.125,
            32_000 => 0.025,
            _ => 0.,
        };
        assert!(
            frame.iter().all(|v| (v - expected).abs() < 3e-6),
            "{i} {frame:?}"
        );
    }
}
