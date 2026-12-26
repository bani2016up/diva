use super::*;
use std::f64::consts::TAU;

const RATE: u32 = 48_000;
const FRAMES: usize = RATE as usize * 3 / 4;

fn source(files: &mut ProjectFiles, path: &Path, input: impl Fn(usize) -> [f64; 2]) -> Asset {
    let size = FRAMES as u32 * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((4 * RATE).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for i in 0..FRAMES {
        for sample in input(i) {
            assert!(sample.abs() < 1.);
            wav.extend(((sample * 32767.).round() as i16).to_le_bytes());
        }
    }
    fs::write(path, wav).unwrap();
    files.collect_recording(path).unwrap()
}

fn signal(phase: f64, hz: f64) -> f64 {
    (phase * hz).sin()
}

fn test_tones(i: usize) -> [f64; 2] {
    let time = (i as f64 - 6000.) / f64::from(RATE);
    let fade = (time / 0.008).min((0.5 - time) / 0.008).clamp(0., 1.);
    [
        0.30 * fade * signal(TAU * time, 200.),
        0.25 * fade * signal(TAU * time, 400.),
    ]
}

fn project(input: Asset, effect: Effect) -> (Project, Id) {
    let mut project = Project::new("Pitch transposition");
    project.bpm = 120.;
    let mut player = Node::new(NodeKind::AudioPlayer, "Original", 0., 0.);
    player.recordings.push(input.id);
    let fx = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
    let id = fx.id;
    project.audio_placements.push(AudioPlacement::new(
        player.id,
        input.id,
        Time::ZERO,
        Time::new(3, 8),
    ));
    project.assets.push(input);
    project.connections.extend([
        Connection::new(&player, Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([player, fx]);
    (project, id)
}

fn variant(voice: bool) -> Effect {
    let id = if voice {
        "vocal-pitch-shifter"
    } else {
        "pitch-shifter"
    };
    Effect::ALL
        .into_iter()
        .find(|effect| effect.info().id == id)
        .unwrap_or_else(|| panic!("Library processor {id} is missing"))
}

fn export(files: &ProjectFiles, p: &Project, path: &Path, format: WaveFormat) -> Vec<[f32; 2]> {
    let options = ExportOptions {
        rate: RATE,
        format,
        start: Time::ZERO,
        end: Time::new(3, 8),
        ..ExportOptions::defaults(p, &[])
    };
    let report = files
        .export(p, path, &options, ExportConsent::default(), |_| true)
        .unwrap();
    assert_eq!(report.frames, FRAMES as u64);
    let mut output = Vec::new();
    let info =
        diva_engine::decode_recording(path, |chunk| output.extend_from_slice(chunk)).unwrap();
    assert_eq!(info.sample_rate, RATE);
    assert_eq!(info.frames, FRAMES as u64);
    output
}

#[test]
fn pitch_shifter_wav_reopens_with_automation_and_compensates_octave_onset() {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let input = source(
        &mut files,
        &dir.path().join("200 and 400 Hz.wav"),
        test_tones,
    );
    let effect = variant(false);
    let (project, id) = project(input, effect);
    let shift = Target::Node(id, effect.params()[0]);
    let cents = Target::Node(id, effect.params()[1]);
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::SetValue(shift, 12.),
            Command::AddCurve(cents),
            Command::SetPoint(cents, Time::ZERO, 0.),
            Command::SetPoint(cents, Time::new(1, 4), 0.),
            Command::SetPoint(cents, Time::new(3, 8), 50.),
        ]))
        .unwrap();
    let render = |files: &ProjectFiles, p: &Project, name: &str| {
        export(files, p, &dir.path().join(name), WaveFormat::Float32)
    };
    let wet = render(&files, session.project(), "Wet.wav");
    session
        .execute(Command::SetValue(Target::Node(id, Param::Bypass), 1.))
        .unwrap();
    let dry = render(&files, session.project(), "Dry.wav");
    assert!(session.undo());
    files
        .save_as(session.project(), dir.path(), "Portable pitch")
        .unwrap();
    let (reopened, rebuilt) = ProjectFiles::open(files.root().unwrap()).unwrap();
    let recalled = render(&reopened, &rebuilt, "Recalled.wav");
    assert_eq!(recalled, wet);
    assert_eq!(session.project(), &rebuilt);
    assert_ne!(dry, wet);

    let onset = |frames: &[[f32; 2]]| {
        frames
            .iter()
            .position(|&[left, right]| left.abs().max(right.abs()) > 0.05)
            .unwrap()
    };
    let dry_onset = onset(&dry);
    let wet_onset = onset(&wet);
    assert!(dry_onset.abs_diff(6000) < 150);
    assert!(
        wet_onset.abs_diff(dry_onset) < 480,
        "dry {dry_onset}, wet {wet_onset}"
    );
    eprintln!("tone onset at -26 dBFS: dry {dry_onset}, wet {wet_onset}");

    for (channel, hz) in [400., 800.].into_iter().enumerate() {
        let steady = &recalled[12_000..19_200];
        let amplitude = |frequency: f64| {
            let bin = steady
                .iter()
                .enumerate()
                .fold([0_f64; 2], |[s, c], (i, frame)| {
                    let v = f64::from(frame[channel]);
                    let (sin, cos) = (TAU * frequency * i as f64 / f64::from(RATE)).sin_cos();
                    [s + v * sin, c + v * cos]
                });
            2. * bin[0].hypot(bin[1]) / steady.len() as f64
        };
        assert!(amplitude(hz) > 0.15);
        assert!(amplitude(hz / 2.) < 0.01);
    }
    if let Some(output) = std::env::var_os("DIVA_PITCH_EXAMPLES") {
        write_examples(Path::new(&output));
    }
}

fn vocal(i: usize) -> [f64; 2] {
    let time = (i as f64 - 3600.) / f64::from(RATE);
    let fade = (time / 0.024).min((0.59 - time) / 0.045).clamp(0., 1.);
    let vowel = ((time - 0.24) / 0.10).clamp(0., 1.);
    let phase = TAU * 126. * time + 0.45 * (TAU * 4.7 * time).sin();
    let mut voice = 0.;
    for harmonic in 1..=34 {
        let f = 126. * f64::from(harmonic);
        let formant = |center, width| {
            let normalized: f64 = (f - center) / width;
            (-0.5 * normalized.powi(2)).exp()
        };
        let envelope = 0.85 * formant(695. - vowel * 255., 155.)
            + 0.42 * formant(2160. - vowel * 570., 245.)
            + 0.1 * (-f / 2800.).exp();
        voice += envelope * signal(phase, f64::from(harmonic));
    }
    let voice = 0.12 * fade * voice;
    [voice; 2]
}

fn chord(i: usize) -> [f64; 2] {
    let time = (i as f64 - 2800.) / f64::from(RATE);
    let fade = (time / 0.038).min((0.61 - time) / 0.042).clamp(0., 1.);
    let partials = |f| signal(time * TAU, f) + 0.32 * signal(time * TAU, 2. * f);
    let common = 0.14 * partials(196.);
    [
        fade * (common + 0.15 * partials(246.94) + 0.07 * partials(293.66)),
        fade * (common + 0.07 * partials(246.94) + 0.15 * partials(293.66)),
    ]
}

fn beat(i: usize) -> [f64; 2] {
    let mut stereo = [0.; 2];
    for (onset, pitch, level, pan) in [
        (4300, 72., 0.73, 0.2),
        (11_580, 150., 0.59, 0.85),
        (18_190, 75., 0.70, 0.2),
        (23_080, 114., 0.57, 0.7),
        (29_515, 178., 0.65, 0.6),
    ] {
        if i < onset || i - onset > 3400 {
            continue;
        }
        let time = (i - onset) as f64 / f64::from(RATE);
        let phase = TAU * (pitch * time + 3.5 * (1. - (-time / 0.008).exp()));
        let noise = (i as u32).wrapping_mul(2_989_472_131).rotate_left(11) as i32;
        let noise = f64::from(noise) / f64::from(i32::MAX);
        let body = phase.sin() * (-time / 0.012).exp();
        let click = noise * 0.4 * (-time / 0.006).exp();
        let frame = level * (body + click);
        stereo[0] += frame * (1. - 0.58 * pan);
        stereo[1] += frame * (0.42 + 0.58 * pan);
    }
    stereo
}

fn rms(frames: &[[f32; 2]]) -> f64 {
    let power = frames.iter().flatten().map(|&v| f64::from(v).powi(2));
    (power.sum::<f64>() / (2 * frames.len()) as f64).sqrt()
}

fn write_examples(output: &Path) {
    fs::create_dir_all(output).unwrap();
    let dir = tempdir().unwrap();
    type Source = (&'static str, fn(usize) -> [f64; 2]);
    let inputs: [Source; 3] = [("vowel", vocal), ("chord", chord), ("transients", beat)];
    for (name, sample) in inputs {
        let mut files = ProjectFiles::scratch();
        let input = source(&mut files, &dir.path().join(format!("{name}.wav")), sample);
        for (variation, voice, shifter) in [
            ("dry", false, false),
            ("general", false, true),
            ("vocal", true, true),
        ] {
            let effect = variant(voice);
            let (mut project, id) = project(input.clone(), effect);
            if shifter {
                let node = project.nodes.iter_mut().find(|node| node.id == id).unwrap();
                node.controls.insert(effect.params()[0], 7.);
            }
            let trial = export(
                &files,
                &project,
                &dir.path().join(format!("{name}-{variation}-trial.wav")),
                WaveFormat::Float32,
            );
            let target = 10_f64.powf(-26. / 20.);
            let trim = 20. * (target / rms(&trial)).log10();
            assert!(
                Param::Volume.spec().accepts(trim),
                "{name}-{variation}: {trim}"
            );
            project.nodes[0].controls.insert(Param::Volume, trim);
            let path = output.join(format!("{name}-{variation}.wav"));
            let matched = export(&files, &project, &path, WaveFormat::Pcm16);
            assert!((rms(&matched) - target).abs() < 3e-5);
            assert!(matched.iter().flatten().all(|v| v.abs() < 1.));
        }
    }
}
