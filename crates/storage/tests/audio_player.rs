use diva_domain::{Command::*, *};
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

// Both source paths have the same leaf name and disappear before Save As.
fn take(files: &mut ProjectFiles, sample: i16) -> Asset {
    let dir = tempdir().unwrap();
    let path = dir.path().join("take.wav");
    let mut bytes = b"RIFF".to_vec();
    let frames = 9600u32;
    bytes.extend((36 + 2 * frames).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend((frames * 2).to_le_bytes());
    for i in 0..frames {
        let v = if i < 4800 { sample } else { -sample };
        bytes.extend(v.to_le_bytes());
    }
    fs::write(&path, bytes).unwrap();
    files.collect_recording(&path).unwrap()
}

fn moved() -> (tempfile::TempDir, ProjectFiles, Project) {
    let mut files = ProjectFiles::scratch();
    let a = take(&mut files, 8192);
    let b = take(&mut files, 16384);
    let p = Project::new("Solo");
    let master = p.master();
    let player = Node::new(NodeKind::AudioPlayer, "Voice", 0., 0.);
    let id = player.id;
    let clips =
        [a.id, b.id, a.id].map(|key| AudioPlacement::new(id, key, Time::ZERO, Time::new(1, 8)));
    let cable = Connection::new(&player, Port::Out, master, 0);
    let mut session = Session::new(p).unwrap();
    session
        .execute(Compound(vec![
            SetTempo(120.),
            AddNode(player),
            Connect(cable),
            SetRecordings(id, vec![a.id, b.id], vec![a.clone(), b]),
            AddAudioPlacement(clips[0].clone()),
            AddAudioPlacement(AudioPlacement {
                start: Time::new(1, 8),
                ..clips[1].clone()
            }),
            AddAudioPlacement(AudioPlacement {
                start: Time::new(1, 4),
                offset_nanos: 100_000_000,
                ..clips[2].clone()
            }),
        ]))
        .unwrap();
    let original = session.snapshot();
    session
        .execute(ReplaceRecording(clips[1].id, a.id))
        .unwrap();
    assert_eq!(
        session.project().audio_placements[0],
        original.audio_placements[0]
    );
    assert_eq!(
        session.project().audio_placements[2],
        original.audio_placements[2]
    );
    assert!(session.undo());
    let parent = tempdir().unwrap();
    files
        .save_as(session.project(), parent.path(), "Portable")
        .unwrap();
    let other = tempdir().unwrap();
    let moved = other.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    drop(files);
    drop(parent);
    let (files, reopened) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(&reopened, original.as_ref());
    assert!(files.check(&reopened).is_ready());
    (other, files, reopened)
}

#[test]
fn export_reopened_a_b_a_and_a_range_starting_inside_b_without_the_originals() {
    let (dir, files, project) = moved();
    let mut options = ExportOptions::defaults(
        &project,
        &project
            .audio_placements
            .iter()
            .map(|p| p.id)
            .collect::<Vec<_>>(),
    );
    assert_eq!((options.start, options.end), (Time::ZERO, Time::new(3, 8)));
    options.format = WaveFormat::Float32;
    for rate in [44_100, 48_000] {
        options.rate = rate;
        for (start, expected) in [
            (
                Time::ZERO,
                vec![
                    (0, 0.25),
                    (100, -0.25),
                    (200, 0.),
                    (250, 0.5),
                    (350, -0.5),
                    (450, 0.),
                    (500, -0.25),
                    (600, 0.),
                ],
            ),
            (
                Time::new(7, 40),
                vec![(0, -0.5), (100, 0.), (150, -0.25), (250, 0.)],
            ),
        ] {
            options.start = start;
            let target = dir.path().join(format!("mix-{rate}-{}.wav", start.num()));
            let report = files
                .export(
                    &project,
                    &target,
                    &options,
                    ExportConsent::default(),
                    |_| true,
                )
                .unwrap();
            let mut out = Vec::new();
            let info =
                diva_engine::decode_recording(&target, |frames| out.extend_from_slice(frames))
                    .unwrap();
            assert_eq!(info.sample_rate, rate);
            assert_eq!(report.frames, info.frames);
            for (ms, value) in expected {
                assert_eq!(out[ms * rate as usize / 1000], [value; 2]);
            }
        }
    }
}

#[test]
fn the_dependency_worker_builds_bounded_waveforms_from_the_verified_copies() {
    let (_dir, files, project) = moved();
    let report = files.check(&project);
    let paths = report.render_paths();
    assert_eq!(report.waveforms.len(), 2);
    for (asset, amplitude) in project.assets.iter().zip([0.25, 0.5]) {
        assert_eq!(paths[&asset.id], report.recordings[&asset.id]);
        let wave = &report.waveforms[&asset.id];
        assert_eq!(wave.info.frames, 9600);
        assert_eq!(wave.info.sample_rate, 48_000);
        assert!(wave.peaks.len() <= 1024);
        assert_eq!(
            wave.peaks.len() as u64,
            wave.info.frames.div_ceil(wave.frames_per_bin)
        );
        assert_eq!(wave.peaks[0], [amplitude; 2]);
        assert_eq!(*wave.peaks.last().unwrap(), [-amplitude; 2]);
    }
    fs::remove_file(&paths[&project.assets[0].id]).unwrap();
    let blocked = files.check(&project);
    assert!(!blocked.is_ready());
    assert!(blocked.render_paths().is_empty());
    assert!(!blocked.waveforms.contains_key(&project.assets[0].id));
}

#[test]
fn audio_warp_reopens_without_changing_the_source_and_exports_the_selected_frames() {
    let (dir, files, mut project) = moved();
    let clip = project.audio_placements[0].clone();
    let path = files.check(&project).recordings[&clip.recording].clone();
    let original = fs::read(&path).unwrap();
    let mut node = serde_json::to_value(&project.nodes[1]).unwrap();
    node["audioWarps"] = serde_json::json!({clip.recording.to_string():{
        "enabled":true, "sourceBpm":120., "firstBeat":4800
    }});
    project.nodes[1] = serde_json::from_value(node).unwrap();
    project.bpm = 100.;
    files.save(&project).unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(reopened, project);
    let mut options = ExportOptions::defaults(&reopened, &[clip.id]);
    options.format = WaveFormat::Float32;
    options.start = Time::new(1, 40);
    for rate in [44_100, 48_000] {
        options.rate = rate;
        let target = dir.path().join(format!("warp-{rate}.wav"));
        let report = files
            .export(
                &reopened,
                &target,
                &options,
                ExportConsent::default(),
                |_| true,
            )
            .unwrap();
        let mut out = Vec::new();
        diva_engine::decode_recording(&target, |frames| out.extend_from_slice(frames)).unwrap();
        assert_eq!(report.frames, u64::from(rate) * 24 / 100);
        assert_eq!(report.frames as usize, out.len());
        // The second half of A lasts 120 ms. Export starts 60 ms into A.
        let end = rate as usize * 6 / 100;
        assert!(out[..end].iter().all(|v| *v == [-0.25; 2]));
        assert!(out[end..].iter().all(|v| *v == [0.; 2]));
    }
    assert_eq!(fs::read(path).unwrap(), original);
}
