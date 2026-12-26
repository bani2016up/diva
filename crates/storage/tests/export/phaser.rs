use super::*;
use std::f64::consts::TAU;

const SOURCE_RATE: u32 = 24_000;
const EXPORT_RATE: u32 = 44_100;
const FRAMES: u32 = 2 * SOURCE_RATE;
const PHASER: Effect = Effect::Phaser;

#[derive(Clone, Copy)]
enum Example {
    ElectricPiano,
    SustainedSynth,
}

impl Example {
    fn name(self) -> &'static str {
        match self {
            Self::ElectricPiano => "phaser-electric-piano",
            Self::SustainedSynth => "phaser-synth",
        }
    }

    fn sample(self, time: f64) -> f64 {
        let sine = |hz: f64, time: f64| (TAU * hz * time).sin();
        let pitch = [130.81, 196.00, 246.94, 311.13];
        let tail = ((2. - time) / 0.06).clamp(0., 1.);
        match self {
            Self::ElectricPiano => {
                let t = time % 1.;
                let attack = (t / 0.008).min(1.);
                let end = ((1. - t) / 0.02).min(1.);
                let level = if time >= 1. { 0.8 } else { 1. };
                let tine: f64 = pitch
                    .into_iter()
                    .map(|hz| {
                        let body = sine(hz, t) + 0.32 * sine(2. * hz, t) + 0.12 * sine(3. * hz, t);
                        let strike = 0.4 * sine(hz * 6.93, t) + 0.18 * sine(hz * 9.02, t);
                        0.106 * (body * (-3. * t).exp() + strike * (-16. * t).exp())
                    })
                    .sum();
                tine * attack * end * level * tail
            }
            Self::SustainedSynth => {
                let attack = (time / 0.06).min(1.);
                let saw: f64 = pitch[1..]
                    .iter()
                    .map(|note| {
                        (1..=16)
                            .map(|harmonic| {
                                let n = f64::from(harmonic);
                                let hz = note * n;
                                (sine(hz, time) + 0.65 * sine(1.002 * hz, time)) / n
                            })
                            .sum::<f64>()
                    })
                    .sum();
                0.081 * saw * attack * tail
            }
        }
    }

    fn configure(self, project: &mut Project, id: Id) {
        let node = project.nodes.iter_mut().find(|node| node.id == id).unwrap();
        match self {
            Self::ElectricPiano => {
                node.controls.extend([
                    (Param::PhaserCenter, 650.),
                    (Param::PhaserSpan, 4.),
                    (Param::PhaserStereo, 65.),
                ]);
            }
            Self::SustainedSynth => {
                node.controls.extend([
                    (Param::PhaserCenter, 950.),
                    (Param::PhaserSpan, 5.),
                    (Param::PhaserStages, 2.),
                    (Param::PhaserFeedback, -18.),
                    (Param::PhaserSweep, 1.),
                ]);
                let target = Target::Node(id, Param::PhaserPosition);
                let mut curve = Curve::new(target, node.controls[&Param::PhaserPosition]);
                // Equal-time point pairs jump to the next hold level.
                curve.points = [
                    (Time::ZERO, 15.),
                    (Time::new(1, 4), 15.),
                    (Time::new(1, 4), 82.),
                    (Time::new(1, 2), 82.),
                    (Time::new(1, 2), 40.),
                    (Time::new(3, 4), 40.),
                    (Time::new(3, 4), 98.),
                ]
                .into_iter()
                .map(|(time, value)| Point::new(time, value))
                .collect();
                project.curves.push(curve);
            }
        }
    }
}

fn source_wave(example: Example) -> Vec<u8> {
    let payload = FRAMES * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + payload).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(SOURCE_RATE.to_le_bytes());
    wav.extend((SOURCE_RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(payload.to_le_bytes());
    for i in 0..FRAMES {
        let sample = example.sample(f64::from(i) / f64::from(SOURCE_RATE));
        assert!(sample.abs() < 1.);
        wav.extend(((sample * 32767.).round() as i16).to_le_bytes());
    }
    wav
}

fn fixture(dir: &Path, example: Example) -> (ProjectFiles, Project, Id) {
    let recording = dir.join("Original exercise.wav");
    fs::write(&recording, source_wave(example)).unwrap();
    let mut files = ProjectFiles::scratch();
    let asset = files.collect_recording(&recording).unwrap();
    let mut project = Project::new(example.name());
    project.bpm = 120.;
    let mut source = Node::new(NodeKind::AudioPlayer, "Exercise", 0., 0.);
    source.recordings.push(asset.id);
    let phaser = Node::new(NodeKind::Effect(PHASER), "Phaser", 0., 0.);
    let id = phaser.id;
    project.audio_placements.push(AudioPlacement::new(
        source.id,
        asset.id,
        Time::ZERO,
        Time::ONE,
    ));
    project.assets.push(asset);
    project.connections.extend([
        Connection::new(&source, Port::Out, &phaser, 0),
        Connection::new(&phaser, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([source, phaser]);
    (files, project, id)
}

fn export(files: &ProjectFiles, project: &Project, path: &Path, format: WaveFormat) {
    let options = ExportOptions {
        end: Time::ONE,
        rate: EXPORT_RATE,
        format,
        ..ExportOptions::defaults(project, &[])
    };
    let report = files
        .export(
            project,
            path,
            &options,
            ExportConsent {
                replace: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(report.frames, 2 * u64::from(EXPORT_RATE));
}

fn samples(files: &ProjectFiles, project: &Project, path: &Path) -> Vec<f32> {
    export(files, project, path, WaveFormat::Float32);
    let wav = fs::read(path).unwrap();
    let (words, tail) = payload(&wav).as_chunks::<4>();
    assert!(tail.is_empty());
    assert_eq!(words.len(), 4 * EXPORT_RATE as usize);
    words.iter().map(|word| f32::from_le_bytes(*word)).collect()
}

#[test]
fn phaser_export_reopens_automation_and_aligns_parallel_and_splitter_routes() {
    let dir = tempdir().unwrap();
    let example = Example::SustainedSynth;
    let (mut files, mut project, id) = fixture(dir.path(), example);
    let source = project.nodes[1].clone();
    let mut dry = project.clone();
    dry.connections.clear();
    dry.connections
        .push(Connection::new(&source, Port::Out, dry.master(), 0));
    dry.nodes.retain(|node| node.id != id);
    let wav = dir.path().join("Check.wav");
    let direct = samples(&files, &dry, &wav);
    example.configure(&mut project, id);
    let wet = samples(&files, &project, &wav);
    assert_ne!(wet, direct);

    files.save_as(&project, dir.path(), "Round trip").unwrap();
    let (files, loaded) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(samples(&files, &loaded, &wav), wet);
    let mut session = Session::new(loaded).unwrap();
    session
        .execute(Command::SetValue(Target::Node(id, Param::Bypass), 1.))
        .unwrap();
    assert_eq!(samples(&files, session.project(), &wav), direct);
    assert!(session.undo());
    assert_eq!(samples(&files, session.project(), &wav), wet);

    let mut parallel = session.project().clone();
    parallel
        .connections
        .push(Connection::new(&source, Port::Out, parallel.master(), 0));
    let mixed = samples(&files, &parallel, &wav);
    assert!(
        mixed
            .iter()
            .zip(&wet)
            .zip(&direct)
            .all(|((&mix, &a), &b)| (mix - (a + b)).abs() < 2e-7)
    );

    let node = parallel
        .nodes
        .iter_mut()
        .find(|node| node.id == id)
        .unwrap();
    let settings = std::mem::take(&mut node.controls);
    let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    split.id = id;
    split.controls.extend(settings);
    split
        .controls
        .insert(Param::Effect, PHASER.selector().unwrap() as f64);
    *node = split.clone();
    parallel.connections.clear();
    parallel.connections.extend([
        Connection::new(&source, Port::Out, &split, 0),
        Connection::new(&split, Port::A, parallel.master(), 0),
        Connection::new(&split, Port::B, parallel.master(), 0),
    ]);
    let reconstructed = samples(&files, &parallel, &wav);
    assert!(
        reconstructed
            .iter()
            .zip(&direct)
            .all(|(&x, &y)| (x - y).abs() < 2e-7)
    );
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

#[test]
fn phaser_level_matched_audio_examples() {
    let dir = tempdir().unwrap();
    let output = std::env::var_os("DIVA_PHASER_EXAMPLES").map(std::path::PathBuf::from);
    if let Some(output) = &output {
        fs::create_dir_all(output).unwrap();
    }
    for example in [Example::ElectricPiano, Example::SustainedSynth] {
        let (files, mut project, id) = fixture(dir.path(), example);
        example.configure(&mut project, id);
        let master = project.master().id;
        let mut session = Session::new(project).unwrap();
        let volume = Target::Node(master, Param::Volume);
        let bypass = Target::Node(id, Param::Bypass);
        let wave = dir.path().join("Trial.wav");
        for (is_dry, label) in [(true, "dry"), (false, "wet")] {
            session
                .execute(Command::SetValue(bypass, f64::from(u8::from(is_dry))))
                .unwrap();
            session.execute(Command::SetValue(volume, 0.)).unwrap();
            let original = rms(&samples(&files, session.project(), &wave));
            let correction = 20. * (0.05 / original).log10();
            session
                .execute(Command::SetValue(volume, correction))
                .unwrap();
            let matched = samples(&files, session.project(), &wave);
            assert!((rms(&matched) - 0.05).abs() < 1e-6);
            assert!(matched.iter().all(|sample| sample.abs() < 1.));
            if let Some(output) = &output {
                let path = output.join(format!("{}-{label}.wav", example.name()));
                export(&files, session.project(), &path, WaveFormat::Pcm16);
            }
        }
    }
}
