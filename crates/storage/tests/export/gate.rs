use super::*;
use std::f64::consts::TAU;

const SAMPLE_RATE: u32 = 48_000;
const COMPARISON_RMS: f64 = 0.05;

fn tone(hz: f64, time: f64) -> f64 {
    (TAU * hz * time).sin()
}

fn drums(time: f64) -> [f64; 2] {
    let hit = [(0.08, 1.), (0.38, 0.36), (0.68, 0.85)]
        .into_iter()
        .filter_map(|(start, velocity)| {
            let time = time - start;
            (time >= 0.).then(|| {
                let body = 0.52 * (-24. * time).exp() * tone(155., time);
                let strike = 0.27 * (-210. * time).exp() * (TAU * 1900. * time).cos();
                velocity * (body + strike)
            })
        })
        .sum::<f64>();
    let spill = 0.027 * tone(2500., time) + 0.009 * tone(48., time);
    [0.80 * hit + spill, 0.71 * hit - 0.8 * spill]
}

fn sustain(time: f64) -> [f64; 2] {
    let fade = (time.min(1. - time) * 100.).clamp(0., 1.);
    let signal = 0.16 * tone(217., time) * fade;
    [signal, -0.5 * signal]
}

fn kicks(time: f64) -> [f64; 2] {
    let key = [0.125, 0.5, 0.75]
        .into_iter()
        .filter_map(|start| {
            let time = time - start;
            (time >= 0.).then(|| 0.55 * (-55. * time).exp() * tone(82., time))
        })
        .sum();
    [key, 0.]
}

fn audio_node(
    dir: &Path,
    files: &mut ProjectFiles,
    project: &mut Project,
    name: &str,
    signal: impl Fn(f64) -> [f64; 2],
) -> Node {
    let source = dir.join(format!("{name}.wav"));
    let size = SAMPLE_RATE * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(SAMPLE_RATE.to_le_bytes());
    wav.extend((SAMPLE_RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for i in 0..SAMPLE_RATE {
        for sample in signal(f64::from(i) / f64::from(SAMPLE_RATE)) {
            wav.extend(((sample * 32767.).round() as i16).to_le_bytes());
        }
    }
    fs::write(&source, wav).unwrap();
    let asset = files.collect_recording(&source).unwrap();
    let mut node = Node::new(NodeKind::AudioPlayer, name, 0., 0.);
    node.recordings.push(asset.id);
    project.audio_placements.push(AudioPlacement::new(
        node.id,
        asset.id,
        Time::ZERO,
        Time::new(1, 2),
    ));
    project.assets.push(asset);
    node
}

fn frames(wav: &[u8]) -> impl Iterator<Item = [f32; 2]> + '_ {
    let (frames, remainder) = payload(wav).as_chunks::<8>();
    assert!(remainder.is_empty());
    frames.iter().map(|bytes| {
        let (left, right) = bytes.split_at(4);
        [
            f32::from_le_bytes(left.try_into().unwrap()),
            f32::from_le_bytes(right.try_into().unwrap()),
        ]
    })
}

fn rms(wav: &[u8], start_ms: usize, end_ms: usize) -> f64 {
    let at = |ms| ms * SAMPLE_RATE as usize / 1000;
    let count = at(end_ms) - at(start_ms);
    (frames(wav)
        .skip(at(start_ms))
        .take(count)
        .flatten()
        .map(|v| f64::from(v).powi(2))
        .sum::<f64>()
        / (2 * count) as f64)
        .sqrt()
}

#[test]
fn gate_exports_isolated_keys_and_reopens_with_undoable_bypass() {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let mut project = Project::new("Gate export");
    project.bpm = 120.;
    let drum_source = audio_node(
        dir.path(),
        &mut files,
        &mut project,
        "Hits and spill",
        drums,
    );
    let sustain_source = audio_node(
        dir.path(),
        &mut files,
        &mut project,
        "Sustained program",
        sustain,
    );
    let kick_source = audio_node(dir.path(), &mut files, &mut project, "Key kicks", kicks);
    project.nodes.extend([
        drum_source.clone(),
        sustain_source.clone(),
        kick_source.clone(),
    ]);
    let options = ExportOptions {
        end: Time::new(1, 2),
        format: WaveFormat::Float32,
        tail_seconds: 0.,
        ..two_bars(&project)
    };
    let configure = |effect: Effect, external: bool| {
        let mut p = project.clone();
        let mut gate = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
        let [threshold, .., high, _] = effect.params() else {
            unreachable!("gate test settings");
        };
        gate.controls
            .extend([(*threshold, -24.), (*high, if external { 0. } else { 80. })]);
        let source = if external {
            &sustain_source
        } else {
            &drum_source
        };
        p.connections.extend([
            Connection::new(source, Port::Out, &gate, AudioInput::Program.index()),
            Connection::new(&gate, Port::Out, p.master(), 0),
        ]);
        if external {
            p.connections.push(Connection::new(
                &kick_source,
                Port::Out,
                &gate,
                AudioInput::Sidechain.index(),
            ));
        }
        let id = gate.id;
        p.nodes.push(gate);
        (p, id)
    };
    let render = |files: &ProjectFiles, p: &Project, name: &str| {
        let path = dir.path().join(format!("{name}.wav"));
        files
            .export(p, &path, &options, ExportConsent::default(), |_| true)
            .unwrap();
        fs::read(&path).unwrap()
    };

    let (clean, clean_id) = configure(Effect::Gate, false);
    let (drum, drum_id) = configure(Effect::DrumGate, false);
    let (keyed, keyed_id) = configure(Effect::Gate, true);
    let set_bypass = |p: &Project, id: Id| {
        let mut session = Session::new(p.clone()).unwrap();
        session
            .execute(Command::SetValue(Target::Node(id, Param::Bypass), 1.))
            .unwrap();
        session
    };

    let dry_drums = set_bypass(&clean, clean_id);
    let dry_sustain = set_bypass(&keyed, keyed_id);
    let dry = render(&files, dry_drums.project(), "dry");
    let clean_audio = render(&files, &clean, "gate");
    let drum_audio = render(&files, &drum, "drum-gate");
    let key_audio = render(&files, &keyed, "keyed");
    let program = render(&files, dry_sustain.project(), "unkeyed");
    assert_ne!(payload(&clean_audio), payload(&dry));
    assert_ne!(payload(&clean_audio), payload(&drum_audio));
    for wet in [&clean_audio, &drum_audio] {
        let spill = rms(wet, 0, 60);
        let ghost = rms(wet, 380, 420);
        assert!(spill < 0.02 * rms(&dry, 0, 60), "spill RMS {spill}");
        assert!(ghost > 10. * spill, "ghost hit RMS {ghost}, spill {spill}");
    }
    assert_eq!(frames(&key_audio).count(), SAMPLE_RATE as usize);

    let closed = 10_f64.powf(-48. / 20.) as f32;
    for (i, (wet, dry)) in frames(&key_audio).zip(frames(&program)).enumerate() {
        let ms = i * 1000 / SAMPLE_RATE as usize;
        assert!(wet[0].abs() <= dry[0].abs() + 1e-8);
        assert!(wet[1].abs() <= dry[1].abs() + 1e-8);
        assert_eq!(wet[0].signum(), dry[0].signum());
        if (20..110).contains(&ms) || (365..490).contains(&ms) {
            assert_eq!(wet, dry.map(|v| v * closed), "key gate closed at {ms} ms");
        } else if (145..150).contains(&ms) {
            assert_eq!(wet, dry, "first kick let through original program");
        }
    }

    files.save_as(&drum, dir.path(), "Gate round trip").unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(drum, reopened);
    assert_eq!(drum_audio, render(&files, &reopened, "reopened"));
    let mut bypass = set_bypass(&reopened, drum_id);
    assert_eq!(dry, render(&files, bypass.project(), "bypassed"));
    assert!(bypass.undo());
    assert_eq!(drum_audio, render(&files, bypass.project(), "undone"));

    if let Some(output) = std::env::var_os("DIVA_GATE_EXAMPLES") {
        let output = std::path::PathBuf::from(output);
        fs::create_dir_all(&output).unwrap();
        for (name, p, source) in [
            ("dry-drums", dry_drums.project(), dry),
            ("gate", &clean, clean_audio),
            ("drum-gate", &drum, drum_audio),
            ("dry-program", dry_sustain.project(), program),
            ("keyed-gate", &keyed, key_audio),
        ] {
            let mut matched = p.clone();
            let trim = 20. * (COMPARISON_RMS / rms(&source, 0, 1000)).log10();
            assert!(Param::Volume.spec().accepts(trim));
            matched.nodes[0].controls.insert(Param::Volume, trim);
            let comparison = render(&files, &matched, &format!("{name}-test-match"));
            assert!((rms(&comparison, 0, 1000) - COMPARISON_RMS).abs() < 1e-6);
            let pcm = ExportOptions {
                format: WaveFormat::Pcm16,
                ..options
            };
            files
                .export(
                    &matched,
                    &output.join(format!("{name}.wav")),
                    &pcm,
                    ExportConsent::default(),
                    |_| true,
                )
                .unwrap();
        }
    }
}
