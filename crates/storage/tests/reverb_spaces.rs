use diva_domain::{Command::*, *};
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

fn collect_probe(files: &mut ProjectFiles) -> Asset {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Probe.wav");
    let count = 4800_u32;
    let size = count * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(48_000_u32.to_le_bytes());
    wav.extend(192_000_u32.to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for i in 0..count {
        let t = f64::from(i) / f64::from(count);
        let envelope = (std::f64::consts::PI * t).sin();
        for frequency in [430., 1967.] {
            let tone = (std::f64::consts::TAU * frequency * t * 0.1).cos();
            wav.extend(((tone * envelope * 9200.) as i16).to_le_bytes());
        }
    }
    fs::write(&path, wav).unwrap();
    files.collect_recording(&path).unwrap()
}

fn graph(recording: Asset, splitter: bool) -> (Session, Id) {
    let p = Project::new("Portable reverb");
    let player = Node::new(NodeKind::AudioPlayer, "Probe", 0., 0.);
    let fx = Node::new(
        if splitter {
            NodeKind::Splitter
        } else {
            NodeKind::Effect(Effect::ReverbHall)
        },
        "Hall",
        0.,
        0.,
    );
    let id = fx.id;
    let output = if splitter { Port::A } else { Port::Out };
    let mut setup = vec![
        AddNode(player.clone()),
        AddNode(fx.clone()),
        Connect(Connection::new(&player, Port::Out, &fx, 0)),
        Connect(Connection::new(&fx, output, p.master(), 0)),
        SetTempo(120.),
        SetRecordings(player.id, vec![recording.id], vec![recording.clone()]),
        AddAudioPlacement(AudioPlacement::new(
            player.id,
            recording.id,
            Time::ZERO,
            Time::new(1, 8),
        )),
    ];
    if splitter {
        setup.extend([
            Connect(Connection::new(&fx, Port::B, p.master(), 0)),
            SetValue(
                Target::Node(id, Param::Effect),
                Effect::ReverbHall.selector().unwrap() as f64,
            ),
        ]);
    }
    let mut session = Session::new(p).unwrap();
    session.execute(Compound(setup)).unwrap();
    (session, id)
}

fn offline(files: &ProjectFiles, p: &Project, rate: u32, chunk: usize) -> Vec<[f32; 2]> {
    let report = files.check(p);
    let paths = report.render_paths();
    let mut render =
        diva_engine::Offline::new(p, &paths, rate, Time::ZERO, Time::new(1, 8), 0.7).unwrap();
    let count = (95 * rate / 100) as usize;
    let mut pcm = vec![[0.; 2]; count];
    for block in pcm.chunks_mut(chunk) {
        assert_eq!(render.read(block).unwrap(), block.len());
    }
    assert_eq!(render.read(&mut [[0.; 2]]).unwrap(), 0);
    pcm
}

#[test]
fn reverb_spaces_keep_automation_pcm_and_requested_export_tail_after_reopening() {
    let mut files = ProjectFiles::scratch();
    let asset = collect_probe(&mut files);
    let (mut session, id) = graph(asset.clone(), false);
    let keys = Effect::ReverbHall.reverb_keys().unwrap();
    let key = |param| Target::Node(id, param);
    session
        .execute(Compound(vec![
            SetValue(key(keys.mix), 100.),
            SetValue(key(keys.decay), 1.9),
            SetDivision(key(keys.pre_delay), Division::try_from([1, 64]).unwrap()),
        ]))
        .unwrap();
    let constant = session.snapshot();
    session
        .execute(Compound(vec![
            AddCurve(key(keys.pre_delay)),
            SetPoint(key(keys.pre_delay), Time::new(1, 32), 1. / 32.),
            AddCurve(key(keys.decay)),
            SetPoint(key(keys.decay), Time::new(1, 8), 2.4),
        ]))
        .unwrap();
    let active = session.snapshot();
    session.execute(SetValue(key(Param::Bypass), 1.)).unwrap();
    let bypassed = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.project(), active.as_ref());

    let dir = tempdir().unwrap();
    files.save_as(&active, dir.path(), "Portable").unwrap();
    let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(project, *active);

    let (mut split, split_id) = graph(asset, true);
    split
        .execute(SetValue(Target::Node(split_id, keys.mix), 100.))
        .unwrap();
    for rate in [44_100, 48_000] {
        let path = dir.path().join(format!("Hall-{rate}.wav"));
        let options = ExportOptions {
            rate,
            format: WaveFormat::Float32,
            start: Time::ZERO,
            end: Time::new(1, 8),
            tail_seconds: 0.7,
            ..ExportOptions::defaults(&project, &[])
        };
        let report = reopened
            .export(&project, &path, &options, ExportConsent::default(), |_| {
                true
            })
            .unwrap();
        assert_eq!(report.frames, u64::from(95 * rate / 100));
        let mut wave = Vec::new();
        diva_engine::decode_recording(&path, |chunk| wave.extend_from_slice(chunk)).unwrap();
        assert_eq!(wave, offline(&files, &active, rate, 271));
        assert_eq!(wave, offline(&reopened, &project, rate, 1024));
        assert_ne!(wave, offline(&files, &constant, rate, 509));
        assert_eq!(wave[0], [0.; 2]);
        let rms = |frames: &[[f32; 2]]| {
            (frames.iter().flatten().map(|&x| x * x).sum::<f32>() / (2 * frames.len()) as f32)
                .sqrt()
        };
        let source_end = (rate / 4) as usize;
        let after_source = &wave[source_end..source_end + (rate / 10) as usize];
        let quiet_tail = &wave[wave.len() - (rate / 10) as usize..];
        assert!(rms(after_source) > 0.0001);
        assert!(rms(quiet_tail) > 1e-6 && rms(quiet_tail) < rms(after_source) / 4.);
        assert!(wave.iter().flatten().all(|sample| sample.is_finite()));

        let dry = offline(&files, &bypassed, rate, 257);
        let reconstructed = offline(&files, split.project(), rate, 511);
        for (a, b) in dry.into_iter().zip(reconstructed) {
            assert!((a[0] - b[0]).abs() < 1e-7 && (a[1] - b[1]).abs() < 1e-7);
        }
    }
}
