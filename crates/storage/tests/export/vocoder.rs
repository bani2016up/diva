use super::*;

const RATE: u32 = 48_000;

fn tone(seconds: f32, hz: f32) -> f32 {
    (std::f32::consts::TAU * hz * seconds).sin()
}

fn chord(seconds: f32) -> f32 {
    let mut sample = 0.;
    for hz in [110., 130.813, 164.814] {
        for harmonic in 1..=48 {
            sample += tone(seconds, hz * harmonic as f32) / harmonic as f32;
        }
    }
    0.075 * sample * (seconds * 100.).min(1.)
}

fn drum(seconds: f32) -> f32 {
    let beat = seconds % 0.5;
    let transient = (tone(beat, 2700.) + tone(beat, 4421.) + tone(beat, 6789.)) / 3.;
    0.4 * tone(beat, 72. - 38. * beat) * (-35. * beat).exp()
        + 0.45 * transient * (-82. * beat).exp()
}

fn recorded(path: &Path, sample: impl Fn(f32) -> f32) {
    let count = 4 * RATE;
    let size = count * 2;
    let mut wave = b"RIFF".to_vec();
    wave.extend((36 + size).to_le_bytes());
    wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wave.extend(RATE.to_le_bytes());
    wave.extend((2 * RATE).to_le_bytes());
    wave.extend(b"\x02\0\x10\0data");
    wave.extend(size.to_le_bytes());
    for i in 0..count {
        let value = sample(i as f32 / RATE as f32);
        wave.extend(((value.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes());
    }
    fs::write(path, wave).unwrap();
}

fn samples(data: &[u8]) -> impl Iterator<Item = f32> {
    payload(data)
        .chunks_exact(8)
        .map(|pair| f32::from_le_bytes(pair[..4].try_into().unwrap()))
}

#[test]
fn vocoder_collects_both_sources_and_exports_the_reopened_project() {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let mut project = Project::new("Vocoder demonstration");
    project.bpm = 120.;
    project.length = Time::bars(2);
    project.loop_range.end = project.length;
    let effect = serde_json::from_str("\"vocoder\"").unwrap();
    let vocoder = Node::new(NodeKind::Effect(effect), "Vocoder", 492., 180.);
    let effect = vocoder.id;
    let mut inputs = Vec::new();
    for (index, (name, synth)) in [
        ("A minor chord", chord as fn(f32) -> f32),
        ("Percussion", drum),
    ]
    .into_iter()
    .enumerate()
    {
        let source = dir.path().join(format!("{name}.wav"));
        recorded(&source, synth);
        let asset = files.collect_recording(&source).unwrap();
        let mut player = Node::new(NodeKind::AudioPlayer, name, 12., (index * 315) as f64);
        player.recordings.push(asset.id);
        project.audio_placements.push(AudioPlacement::new(
            player.id,
            asset.id,
            Time::ZERO,
            project.length,
        ));
        project.assets.push(asset);
        inputs.push(Connection::new(&player, Port::Out, &vocoder, index as u8));
        project.nodes.push(player);
        fs::remove_file(source).unwrap();
    }
    project.connections.append(&mut inputs);
    project
        .connections
        .push(Connection::new(&vocoder, Port::Out, project.master(), 0));
    project.nodes.push(vocoder);
    let render = |files: &ProjectFiles, project: &Project, name: &str| {
        let destination = dir.path().join(format!("{name}.wav"));
        let options = ExportOptions {
            rate: RATE,
            format: WaveFormat::Float32,
            ..two_bars(project)
        };
        files
            .export(
                project,
                &destination,
                &options,
                ExportConsent {
                    silence: true,
                    ..Default::default()
                },
                |_| true,
            )
            .unwrap();
        fs::read(destination).unwrap()
    };
    let wet = render(&files, &project, "Wet");
    let peak = samples(&wet).map(f32::abs).fold(0., f32::max);
    assert!(peak > 0.01);
    let energy = |offset, frames| {
        samples(&wet)
            .skip(offset)
            .take(frames)
            .map(|value| value * value)
            .sum::<f32>()
    };
    assert!(energy(0, 3600) > energy(20_000, 3600) * 10.);
    files
        .save_as(&project, dir.path(), "Vocoder demonstration")
        .unwrap();
    let (mut files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(wet, render(&files, &reopened, "Reopened"));

    let mut session = Session::new(reopened).unwrap();
    session
        .execute(Command::SetValue(Target::Node(effect, Param::Bypass), 1.))
        .unwrap();
    let dry = render(&files, session.project(), "Bypassed");
    assert_ne!(dry, wet);
    assert!(session.undo());
    assert_eq!(wet, render(&files, session.project(), "Undo"));

    let mut missing_carrier = session.project().clone();
    missing_carrier
        .connections
        .retain(|c| c.to != effect || c.input != 0);
    assert!(
        samples(&render(&files, &missing_carrier, "Modulator only")).all(|sample| sample == 0.)
    );

    if let (Some(root), Some(speech)) = (
        std::env::var_os("DIVA_VOCODER_EXAMPLES"),
        std::env::var_os("DIVA_VOCODER_SPEECH"),
    ) {
        let root = std::path::PathBuf::from(root);
        fs::create_dir_all(&root).unwrap();
        let mut demo = session.project().clone();
        add_speech(&mut demo, &mut files, effect, Path::new(&speech));
        files.save_as(&demo, &root, "Speech and drums").unwrap();
        let (files, demo) = ProjectFiles::open(files.root().unwrap()).unwrap();
        for (name, settings) in [
            ("01-vocoder", &[][..]),
            ("02-without-unvoiced", &[(Param::VocoderUnvoiced, 0.)]),
            ("03-shifted", &[(Param::VocoderShift, 7.)]),
            ("04-dry-carrier", &[(Param::Bypass, 1.)]),
        ] {
            let mut variant = demo.clone();
            variant
                .nodes
                .iter_mut()
                .find(|node| node.id == effect)
                .unwrap()
                .controls
                .extend(settings.iter().copied());
            let mut data = render(&files, &variant, name);
            match_level(&mut data);
            fs::write(root.join(format!("{name}.wav")), data).unwrap();
        }
        let mut speech_only = demo.clone();
        speech_only
            .connections
            .retain(|route| route.to != effect || route.input != 0);
        let absent = render(&files, &speech_only, "Speech and drums without a carrier");
        assert!(samples(&absent).all(|sample| sample == 0.));
    }
}

fn add_speech(project: &mut Project, files: &mut ProjectFiles, effect: Id, source: &Path) {
    let player = project
        .connections
        .iter()
        .find(|route| route.to == effect && route.input == 1)
        .unwrap()
        .from;
    let recording = files.collect_recording(source).unwrap();
    let player_node = project
        .nodes
        .iter_mut()
        .find(|node| node.id == player)
        .unwrap();
    player_node.name = "Speech and percussion".into();
    player_node.recordings.push(recording.id);
    let drums = project
        .audio_placements
        .iter_mut()
        .find(|clip| clip.player == player)
        .unwrap();
    drums.start = Time::ONE;
    drums.duration = Time::ONE;
    project.audio_placements.push(AudioPlacement::new(
        player,
        recording.id,
        Time::ZERO,
        Time::ONE,
    ));
    project.assets.push(recording);
    let node = project
        .nodes
        .iter_mut()
        .find(|node| node.id == effect)
        .unwrap();
    node.controls
        .extend([(Param::VocoderBands, 3.), (Param::VocoderUnvoiced, 60.)]);
    for (key, milliseconds) in [(Param::VocoderAttack, 5.), (Param::VocoderRelease, 35.)] {
        node.sync.remove(&key);
        node.controls.insert(key, milliseconds);
    }
    let master = project
        .nodes
        .iter_mut()
        .find(|node| node.kind == NodeKind::Master)
        .unwrap();
    master.x = 888.;
    master.y = 182.;
}

fn match_level(wave: &mut [u8]) {
    let frames = payload(wave);
    let start = wave.len() - frames.len();
    let (power, peak) = frames
        .chunks_exact(4)
        .fold((0., 0f64), |(power, peak), sample| {
            let value = f64::from(f32::from_le_bytes(sample.try_into().unwrap()));
            (power + value * value, peak.max(value.abs()))
        });
    let rms = (power / (frames.len() / 4) as f64).sqrt();
    let factor = (10f64.powf(-25. / 20.) / rms).min(0.98 / peak) as f32;
    for sample in wave[start..].chunks_exact_mut(4) {
        let value = f32::from_le_bytes(sample.try_into().unwrap());
        sample.copy_from_slice(&(value * factor).to_le_bytes());
    }
}
