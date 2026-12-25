use diva_domain::*;
use diva_storage::*;
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/cross/storage.rs"
));
use std::fs;
use tempfile::{TempDir, tempdir};

fn take(dir: &TempDir, value: i16) -> std::path::PathBuf {
    let path = dir.path().join("Sample.wav");
    let mut wav = b"RIFF".to_vec();
    let size = 48_000_u32 * 2;
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48_000_u32.to_le_bytes());
    wav.extend(96_000_u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for _ in 0..48_000 {
        wav.extend(value.to_le_bytes());
    }
    fs::write(&path, wav).unwrap();
    path
}

fn moved() -> (TempDir, ProjectFiles, Project) {
    let mut files = ProjectFiles::scratch();
    let mut p = Project::new("Portable sampler");
    p.bpm = 120.;
    let soft = files
        .collect_recording(&take(&tempdir().unwrap(), 8192))
        .unwrap();
    let hard = files
        .collect_recording(&take(&tempdir().unwrap(), 16384))
        .unwrap();
    let mut first = Node::sampler("Keys", 0., 0.);
    first.sync.clear();
    first.controls.insert(Param::Attack, 0.);
    first.controls.insert(Param::Release, 0.);
    let mut a = SampleLayer::new(soft.id, 48_000);
    a.velocity = [1, 63];
    let mut b = SampleLayer::new(hard.id, 48_000);
    b.velocity = [64, 127];
    first.sampler.as_mut().unwrap().layers.extend([a, b]);
    let mut second = Node::sampler("Second", 0., 0.);
    second
        .sampler
        .as_mut()
        .unwrap()
        .layers
        .push(SampleLayer::new(soft.id, 48_000));
    let osc = Node::new(NodeKind::Oscillator, "Line", 0., 0.);
    let mut pattern = Pattern::new("Phrase", Time::ONE);
    pattern.notes.extend([
        Note::new(60, Time::ZERO, Time::new(1, 8), 63),
        Note::new(60, Time::new(1, 8), Time::new(1, 8), 64),
    ]);
    p.placements
        .push(Placement::new(osc.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&osc, Port::Out, &first, 0),
        Connection::new(&first, Port::Out, p.master(), 0),
    ]);
    p.assets.extend([soft, hard]);
    p.nodes.extend([first, second, osc]);
    p.validate().unwrap();
    let dir = tempdir().unwrap();
    files.save_as(&p, dir.path(), "Portable").unwrap();
    let destination = tempdir().unwrap();
    let moved = destination.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    drop(files);
    drop(dir);
    let (files, reopened) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(p, reopened);
    (destination, files, reopened)
}

#[test]
fn sampler_move_export_missing_shared_recording_and_locate() {
    let (dir, files, p) = moved();
    let original = files.check(&p);
    assert!(original.is_ready());
    let soft = p.assets[0].id;
    let hard = p.assets[1].id;
    let backup = dir.path().join("Recovered.wav");
    fs::rename(&original.recordings[&soft], &backup).unwrap();
    let missing = files.check(&p);
    assert_eq!(missing.issues.len(), 1);
    assert_eq!(missing.issues[0].asset, Some(soft));
    assert_eq!(missing.issues[0].nodes, [p.nodes[1].id, p.nodes[2].id]);
    assert!(missing.render_paths().is_empty());
    assert!(missing.waveforms.contains_key(&hard));
    let mut options = ExportOptions::defaults(&p, &[]);
    options.end = Time::new(1, 4);
    options.format = WaveFormat::Float32;
    options.tail_seconds = 0.;
    let target = dir.path().join("Result.wav");
    assert!(
        files
            .export(&p, &target, &options, ExportConsent::default(), |_| true)
            .is_err()
    );
    assert!(!target.exists());
    assert!(files.locate(&p, soft, &original.recordings[&hard]).is_err());
    assert!(!files.check(&p).is_ready());
    files.locate(&p, soft, &backup).unwrap();
    assert!(files.check(&p).is_ready());
    for rate in [44_100, 48_000] {
        options.rate = rate;
        let output = dir.path().join(format!("Result-{rate}.wav"));
        files
            .export(&p, &output, &options, ExportConsent::default(), |_| true)
            .unwrap();
        let mut frames = vec![];
        diva_engine::decode_recording(&output, |data| frames.extend_from_slice(data)).unwrap();
        assert_eq!(frames.len(), rate as usize / 2);
        for (frame, level) in [
            (0, 0.25 * 63. / 127.),
            (rate as usize / 4, 0.5 * 64. / 127.),
        ] {
            assert!(
                frames[frame].iter().all(|v| (v - level).abs() < 1e-6),
                "{:?}",
                frames[frame]
            );
        }
    }
}

#[test]
fn sampler_out_of_file_region_blocks_audio_but_preserves_the_waveform_for_editing() {
    let (_dir, files, mut p) = moved();
    p.nodes[1].sampler.as_mut().unwrap().layers[0].end += 1;
    p.validate().unwrap();
    let report = files.check(&p);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].nodes, [p.nodes[1].id]);
    assert_eq!(report.issues[0].asset, None);
    assert!(report.issues[0].reason.contains("48000"));
    assert!(report.render_paths().is_empty());
    assert_eq!(report.waveforms.len(), 2);
}

#[test]
fn sampler_import_receives_the_staged_recording_length_for_its_region() {
    let source = tempdir().unwrap();
    let path = take(&source, 8192);
    let mut files = ProjectFiles::scratch();
    let (a, info) = files.collect_recording_with_info(&path).unwrap();
    drop(source);
    assert_eq!((info.sample_rate, info.frames), (48_000, 48_000));
    let mut p = Project::new("Staged");
    let mut inst = Node::sampler("One", 0., 0.);
    inst.sampler
        .as_mut()
        .unwrap()
        .layers
        .push(SampleLayer::new(a.id, info.frames));
    let id = a.id;
    p.assets.push(a);
    p.nodes.push(inst);
    assert_eq!(files.check(&p).waveforms[&id].info, info);
}

#[test]
fn sampler_separate_sync_and_free_decays_survive_save_reopen_and_wav() {
    let (dir, mut files, p) = moved();
    let node = &p.nodes[1];
    let [soft, hard] = node.layers() else {
        panic!("expected two layers")
    };
    let target = |layer: Id, key| Target::Layer(node.id, layer, key);
    let soft_decay = target(soft.id, Param::AmpDecay);
    let hard_decay = target(hard.id, Param::AmpDecay);
    let commands = vec![
        Command::SetValue(target(soft.id, Param::Sustain), 0.),
        Command::SetValue(target(hard.id, Param::Sustain), 0.),
        Command::SetDivision(soft_decay, Division::try_from([1, 16]).unwrap()),
        Command::SetValue(hard_decay, 75.),
    ];
    let mut session = Session::new(p).unwrap();
    session.execute(Command::Compound(commands)).unwrap();
    files
        .save_as(session.project(), dir.path(), "Envelope")
        .unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(&reopened, session.project());
    assert_eq!(reopened.value(soft_decay, Time::ZERO), Some(125.));
    assert_eq!(reopened.value(hard_decay, Time::ZERO), Some(75.));
    for rate in [44_100, 48_000] {
        let output = dir.path().join(format!("Envelopes-{rate}.wav"));
        let mut options = ExportOptions::defaults(&reopened, &[]);
        options.end = Time::new(1, 4);
        options.format = WaveFormat::Float32;
        options.rate = rate;
        options.tail_seconds = 0.;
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
        for (start, ms) in [(0, 125), (rate as usize / 4, 75)] {
            let duration = (rate as usize * ms + 500) / 1000;
            assert!(frames[start + duration - 1][0] > 0.);
            assert_eq!(frames[start + duration], [0.; 2]);
        }
    }
}
