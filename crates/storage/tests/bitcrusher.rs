use diva_domain::{Command::*, *};
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

fn source(files: &mut ProjectFiles) -> Asset {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Lead.wav");
    let frames = 24_000u32;
    let size = frames * 4;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(192_000_u32.to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data");
    bytes.extend(size.to_le_bytes());
    for i in 0..frames {
        let phase = i as f32 * std::f32::consts::TAU * 1723. / 48_000.;
        let v = (phase.sin() * 14_000.) as i16;
        bytes.extend(v.to_le_bytes());
        bytes.extend((-v / 2).to_le_bytes());
    }
    fs::write(&path, bytes).unwrap();
    files.collect_recording(&path).unwrap()
}

#[test]
fn bitcrusher_wav_reopens_with_automation_and_repeats_sample_exactly() {
    let mut files = ProjectFiles::scratch();
    let recording = source(&mut files);
    let p = Project::new("Clock");
    let player = Node::new(NodeKind::AudioPlayer, "Lead", 0., 0.);
    let fx = Node::new(NodeKind::Effect(Effect::Bitcrusher), "Bitcrusher", 0., 0.);
    let player_id = player.id;
    let fx_id = fx.id;
    let mut session = Session::new(p.clone()).unwrap();
    let target = |k| Target::Node(fx_id, k);
    session
        .execute(Compound(vec![
            AddNode(player.clone()),
            AddNode(fx.clone()),
            Connect(Connection::new(&player, Port::Out, &fx, 0)),
            Connect(Connection::new(&fx, Port::Out, p.master(), 0)),
            SetTempo(120.),
            SetRecordings(player_id, vec![recording.id], vec![recording.clone()]),
            AddAudioPlacement(AudioPlacement::new(
                player_id,
                recording.id,
                Time::ZERO,
                Time::new(1, 4),
            )),
            SetValue(target(Param::CrusherDepth), 5.),
            SetValue(target(Param::CrusherHold), 1.),
            SetValue(target(Param::CrusherRate), 8073.25),
            SetValue(target(Param::CrusherJitter), 18.),
            SetValue(target(Param::CrusherDrive), 2.),
            SetValue(target(Param::CrusherTrim), -2.),
            AddCurve(target(Param::CrusherPostFilter)),
            SetPoint(target(Param::CrusherPostFilter), Time::ZERO, 300.),
            SetPoint(target(Param::CrusherPostFilter), Time::new(1, 4), 5500.),
        ]))
        .unwrap();
    let snapshot = session.snapshot();
    let bypass = target(Param::Bypass);
    session.execute(SetValue(bypass, 1.)).unwrap();
    let bypassed = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.project(), snapshot.as_ref());

    let dir = tempdir().unwrap();
    files
        .save_as(session.project(), dir.path(), "Portable")
        .unwrap();
    let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(&project, snapshot.as_ref());
    let export = |files: &ProjectFiles, p: &Project, rate: u32, name: &str| {
        let options = ExportOptions {
            rate,
            format: WaveFormat::Float32,
            start: Time::ZERO,
            end: Time::new(1, 4),
            ..ExportOptions::defaults(p, &[])
        };
        let path = dir.path().join(format!("{rate}-{name}"));
        let report = files
            .export(p, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        assert_eq!(report.frames, u64::from(rate / 2));
        let mut frames = Vec::new();
        let info =
            diva_engine::decode_recording(&path, |chunk| frames.extend_from_slice(chunk)).unwrap();
        assert_eq!(info.sample_rate, rate);
        assert_eq!(info.frames, report.frames);
        frames
    };
    for rate in [44_100, 48_000] {
        let before = export(&files, session.project(), rate, "Before.wav");
        let after = export(&reopened, &project, rate, "After.wav");
        let bypassed = export(&files, &bypassed, rate, "Bypassed.wav");
        assert_eq!(before, after);
        assert!(
            after
                .iter()
                .zip(bypassed)
                .any(|(wet, dry)| (wet[0] - dry[0]).abs() > 0.1)
        );
        assert!(
            after
                .iter()
                .flatten()
                .all(|sample| sample.is_finite() && sample.abs() <= 1.)
        );
        let report = reopened.check(&project);
        let paths = report.render_paths();
        let mut offline =
            diva_engine::Offline::new(&project, &paths, rate, Time::ZERO, Time::new(1, 4), 0.)
                .unwrap();
        let mut expected = vec![[0.; 2]; after.len()];
        for chunk in expected.chunks_mut(271) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(after, expected);
    }
}
