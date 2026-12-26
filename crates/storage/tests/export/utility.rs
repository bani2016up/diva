use super::*;

fn utility_source() -> (tempfile::TempDir, ProjectFiles, Project, Id) {
    let dir = tempdir().unwrap();
    let source = dir.path().join("Stereo test tones.wav");
    let frames = 24_000_u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + 4 * frames).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(48_000_u32.to_le_bytes());
    wav.extend(192_000_u32.to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend((4 * frames).to_le_bytes());
    for i in 0..frames {
        let phase = std::f64::consts::TAU * f64::from(i) / 48_000.;
        let fade = (i.min(frames - 1 - i) as f64 / 960.).min(1.);
        let mid = 0.12 * (phase * 440.).sin();
        let bass = 0.32 * (phase * 60.).sin();
        let treble = 0.18 * (phase * 1330.).sin();
        let frame = [mid + bass, mid + treble];
        for sample in frame {
            wav.extend(((sample * fade * 32767.).round() as i16).to_le_bytes());
        }
    }
    fs::write(&source, wav).unwrap();

    let mut files = ProjectFiles::scratch();
    let asset = files.collect_recording(&source).unwrap();
    let mut project = Project::new("Utility export");
    project.bpm = 120.;
    let mut player = Node::new(NodeKind::AudioPlayer, "Stereo tones", 0., 0.);
    player.recordings.push(asset.id);
    let utility = Node::new(NodeKind::Effect(Effect::Utility), "Utility", 0., 0.);
    let id = utility.id;
    project.audio_placements.push(AudioPlacement::new(
        player.id,
        asset.id,
        Time::ZERO,
        Time::new(1, 4),
    ));
    project.assets.push(asset);
    project.connections.extend([
        Connection::new(&player, Port::Out, &utility, 0),
        Connection::new(&utility, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([player, utility]);
    (dir, files, project, id)
}

#[test]
fn utility_reopens_and_exports_its_committed_state_to_wav() {
    let (dir, mut files, mut project, id) = utility_source();
    let options = ExportOptions {
        end: Time::new(1, 4),
        format: WaveFormat::Float32,
        ..two_bars(&project)
    };
    let render = |files: &ProjectFiles, p: &Project, options: &ExportOptions, name: &str| {
        let path = dir.path().join(name);
        files
            .export(
                p,
                &path,
                options,
                ExportConsent {
                    silence: true,
                    ..Default::default()
                },
                |_| true,
            )
            .unwrap();
        fs::read(&path).unwrap()
    };
    let original = render(&files, &project, &options, "Original.wav");
    let settings = [
        (Param::UtilityChannel, 3.),
        (Param::UtilityMode, 1.),
        (Param::UtilityMidSide, 50.),
        (Param::UtilityBassMono, 1.),
        (Param::UtilityCrossover, 220.),
        (Param::UtilityGain, -3.),
    ];
    let node = project.nodes.iter_mut().find(|node| node.id == id).unwrap();
    node.controls.extend(settings);
    let changed = render(&files, &project, &options, "Edited.wav");
    files.save_as(&project, dir.path(), "Round trip").unwrap();
    let (files, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(changed, render(&files, &project, &options, "Reopened.wav"),);
    assert_ne!(payload(&original), payload(&changed));

    let mut session = Session::new(project).unwrap();
    let bypass = Target::Node(id, Param::Bypass);
    session.execute(Command::SetValue(bypass, 1.)).unwrap();
    let dry = render(&files, session.project(), &options, "Bypassed.wav");
    assert_eq!(original, dry);
    assert!(session.undo());
    assert_eq!(
        changed,
        render(&files, session.project(), &options, "Undo.wav")
    );
    session
        .execute(Command::SetValue(Target::Node(id, Param::UtilityMute), 1.))
        .unwrap();
    let silent = render(&files, session.project(), &options, "Mute.wav");
    assert!(payload(&silent).iter().all(|&b| b == 0));

    // Reproduce the documented WAV comparisons with one shared synthetic input.
    if let Some(output) = std::env::var_os("DIVA_UTILITY_EXAMPLES") {
        let output = std::path::PathBuf::from(output);
        fs::create_dir_all(&output).unwrap();
        let mut p = session.project().clone();
        let i = p.nodes.iter().position(|node| node.id == id).unwrap();
        let defaults = Node::new(NodeKind::Effect(Effect::Utility), "", 0., 0.).controls;
        type Variant<'a> = (&'a str, &'a [(Param, f64)]);
        let variants: &[Variant<'_>] = &[
            ("neutral", &[]),
            ("swap", &[(Param::UtilityChannel, 3.)]),
            ("mono", &[(Param::UtilityMono, 1.)]),
            (
                "side",
                &[(Param::UtilityMode, 1.), (Param::UtilityMidSide, 100.)],
            ),
            (
                "bass-mono",
                &[
                    (Param::UtilityBassMono, 1.),
                    (Param::UtilityCrossover, 220.),
                ],
            ),
        ];
        for (name, selected) in variants {
            p.nodes[i].controls = defaults.clone();
            p.nodes[i].controls.extend(selected.iter().copied());
            p.nodes[0].controls.insert(Param::Volume, 0.);
            let trial = render(&files, &p, &options, &format!("{name}-trial.wav"));
            let rms = rms_float_wav(&trial);
            let trim = 20. * (0.1 / rms).log10();
            assert!(Param::Volume.spec().accepts(trim));
            p.nodes[0].controls.insert(Param::Volume, trim);
            let matched = render(&files, &p, &options, &format!("{name}-matched.wav"));
            assert!((rms_float_wav(&matched) - 0.1).abs() < 1e-6);
            let target = output.join(format!("{name}.wav"));
            let pcm = ExportOptions {
                format: WaveFormat::Pcm16,
                ..options
            };
            files
                .export(&p, &target, &pcm, ExportConsent::default(), |_| true)
                .unwrap();
        }
    }

    // A very different Utility output still reconstructs at the default Blender gains.
    let mut p = session.project().clone();
    let node = p.nodes.iter_mut().find(|node| node.id == id).unwrap();
    node.kind = NodeKind::Splitter;
    node.controls
        .extend(Node::new(NodeKind::Splitter, "Pair", 0., 0.).controls);
    node.controls.extend(settings);
    node.controls.insert(Param::UtilityMute, 1.);
    node.controls
        .insert(Param::Effect, Effect::Utility.selector().unwrap() as f64);
    let node = node.clone();
    let mix = Node::new(NodeKind::Blender, "Recombine", 0., 0.);
    p.connections.retain(|c| c.from != id);
    p.connections.extend([
        Connection::new(&node, Port::A, &mix, 0),
        Connection::new(&node, Port::B, &mix, 0),
        Connection::new(&mix, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(mix);
    assert_eq!(original, render(&files, &p, &options, "Recombined.wav"));
}

fn rms_float_wav(wav: &[u8]) -> f64 {
    let (samples, remainder) = payload(wav).as_chunks::<4>();
    assert!(remainder.is_empty());
    let power = samples
        .iter()
        .map(|bytes| f64::from(f32::from_le_bytes(*bytes)).powi(2));
    (power.sum::<f64>() / samples.len() as f64).sqrt()
}
