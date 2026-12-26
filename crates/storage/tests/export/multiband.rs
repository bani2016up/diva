use super::*;
use std::f64::consts::TAU;

const KIND: Effect = Effect::MultibandDynamics;
const SOURCE_RATE: u32 = 24_000;
const EXAMPLE_RATE: u32 = 44_100;
const FRAMES: u32 = SOURCE_RATE * 2;

#[derive(Clone, Copy)]
enum Example {
    BassControl,
    DetailLift,
}

impl Example {
    fn name(self) -> &'static str {
        match self {
            Self::BassControl => "bass-control",
            Self::DetailLift => "detail-lift",
        }
    }

    fn frame(self, t: f64) -> [f64; 2] {
        let beat = t * 2.;
        let step = beat.floor() as usize % 4;
        let within = beat.fract() / 2.;
        let sine = |hz: f64| (TAU * hz * within).sin();
        let onset = (within / 0.008).min(1.);
        let tail = ((0.5 - within) / 0.018).min(1.);
        let gate = onset * tail;
        let (bass, body, detail) = match self {
            Self::BassControl => (
                [0.39, 0.11, 0.29, 0.16][step]
                    * sine([55., 65.41, 73.42, 49.][step])
                    * (-within / 0.31).exp(),
                0.09 * sine([392., 523.25, 587.33, 329.63][step]) * (-within / 0.16).exp(),
                0.075 * (sine(5450.) + 0.65 * sine(6710.)) * (-within / 0.04).exp(),
            ),
            Self::DetailLift => (
                [0.18, 0.35, 0.24, 0.33][step] * sine([82.41, 73.42, 98., 65.41][step]),
                0.055 * (sine([660., 780., 930., 520.][step]) + 0.28 * sine(1030.)),
                [0.009, 0.04, 0.011, 0.035][step]
                    * (sine(4800.) + 0.52 * sine(6060.))
                    * (-within / 0.125).exp(),
            ),
        };
        [
            (bass + body + detail) * gate,
            (bass * 0.94 + body * 0.86 - detail * 0.78) * gate,
        ]
    }

    fn configure(self, node: &mut Node) {
        let low = MultibandBand::Low.parameters();
        let high = MultibandBand::High.parameters();
        node.controls.extend(match self {
            Self::BassControl => [
                (low.down_threshold, -23.),
                (low.down_ratio, 3.),
                (high.up_threshold, -30.),
                (high.up_ratio, 1.),
            ],
            Self::DetailLift => [
                (low.down_threshold, -26.),
                (low.down_ratio, 6.),
                (high.up_threshold, -29.),
                (high.up_ratio, 5.),
            ],
        });
    }
}

fn source_wav(example: Example) -> Vec<u8> {
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + 4 * FRAMES).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(SOURCE_RATE.to_le_bytes());
    wav.extend((SOURCE_RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend((4 * FRAMES).to_le_bytes());
    for i in 0..FRAMES {
        let t = f64::from(i) / f64::from(SOURCE_RATE);
        for sample in example.frame(t) {
            wav.extend(((sample * 32767.).round() as i16).to_le_bytes());
        }
    }
    wav
}

fn fixture(dir: &Path, example: Example) -> (ProjectFiles, Project, Id) {
    let recording = dir.join("Original exercise.wav");
    fs::write(&recording, source_wav(example)).unwrap();
    let mut files = ProjectFiles::scratch();
    let asset = files.collect_recording(&recording).unwrap();
    let mut project = Project::new(example.name());
    project.bpm = 120.;
    let mut player = Node::new(NodeKind::AudioPlayer, "Exercise", 0., 0.);
    player.recordings.push(asset.id);
    let effect = Node::new(NodeKind::Effect(KIND), KIND.info().name, 0., 0.);
    let id = effect.id;
    project.audio_placements.push(AudioPlacement::new(
        player.id,
        asset.id,
        Time::ZERO,
        Time::ONE,
    ));
    project.assets.push(asset);
    project.connections.extend([
        Connection::new(&player, Port::Out, &effect, 0),
        Connection::new(&effect, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([player, effect]);
    (files, project, id)
}

fn export(
    files: &ProjectFiles,
    p: &Project,
    target: &Path,
    rate: u32,
    format: WaveFormat,
) -> ExportReport {
    let options = ExportOptions {
        end: Time::ONE,
        rate,
        format,
        ..ExportOptions::defaults(p, &[])
    };
    files
        .export(
            p,
            target,
            &options,
            ExportConsent {
                replace: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap()
}

fn samples(files: &ProjectFiles, p: &Project, dir: &Path, name: &str, rate: u32) -> Vec<f32> {
    let target = dir.join(format!("{name}.wav"));
    let report = export(files, p, &target, rate, WaveFormat::Float32);
    assert_eq!(report.frames, u64::from(rate) * 2);
    let bytes = fs::read(target).unwrap();
    let (words, tail) = payload(&bytes).as_chunks::<4>();
    assert!(tail.is_empty());
    words
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect()
}

fn node(p: &mut Project, id: Id) -> &mut Node {
    p.nodes.iter_mut().find(|node| node.id == id).unwrap()
}

#[test]
fn multiband_export_reopens_processing_and_aligns_parallel_and_splitter_routes() {
    let dir = tempdir().unwrap();
    let (mut files, mut project, id) = fixture(dir.path(), Example::BassControl);
    let render = |files: &ProjectFiles, project: &Project, name: &str| {
        samples(files, project, dir.path(), name, 48_000)
    };
    let neutral = render(&files, &project, "Neutral");
    let source = project
        .nodes
        .iter()
        .find(|node| node.kind == NodeKind::AudioPlayer)
        .unwrap()
        .clone();
    let mut dry = project.clone();
    dry.connections.clear();
    dry.connections
        .push(Connection::new(&source, Port::Out, dry.master(), 0));
    dry.nodes.retain(|n| n.id != id);
    assert!(
        render(&files, &dry, "Direct") == neutral,
        "neutral versus direct"
    );

    Example::BassControl.configure(node(&mut project, id));
    let wet = render(&files, &project, "Wet");
    assert!(wet != neutral, "processed versus neutral");
    files.save_as(&project, dir.path(), "Round trip").unwrap();
    let (files, loaded) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert!(render(&files, &loaded, "Loaded") == wet, "project reopen");

    let mut session = Session::new(loaded).unwrap();
    session
        .execute(Command::SetValue(Target::Node(id, Param::Bypass), 1.))
        .unwrap();
    assert!(
        render(&files, session.project(), "Bypass") == neutral,
        "node bypass"
    );
    assert!(session.undo());
    assert!(
        render(&files, session.project(), "Undo") == wet,
        "bypass undo"
    );

    // Keep an independent dry path around the FIR and compare it sample by sample.
    let mut parallel = session.project().clone();
    parallel
        .connections
        .push(Connection::new(&source, Port::Out, parallel.master(), 0));
    let mixed = render(&files, &parallel, "Parallel");
    assert!(
        mixed
            .iter()
            .zip(&wet)
            .zip(&neutral)
            .all(|((&mix, &a), &b)| (mix - (a + b)).abs() < 3e-7)
    );

    let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    split
        .controls
        .insert(Param::Effect, KIND.selector().unwrap() as f64);
    Example::BassControl.configure(&mut split);
    let blend = Node::new(NodeKind::Blender, "Sum", 0., 0.);
    parallel
        .connections
        .retain(|c| c.to != id && c.from != id && c.from != source.id);
    parallel.connections.extend([
        Connection::new(&source, Port::Out, &split, 0),
        Connection::new(&split, Port::A, &blend, 0),
        Connection::new(&split, Port::B, &blend, 0),
        Connection::new(&blend, Port::Out, parallel.master(), 0),
    ]);
    parallel.nodes.retain(|n| n.id != id);
    parallel.nodes.extend([split, blend]);
    let reconstructed = render(&files, &parallel, "Reconstructed");
    assert!(
        reconstructed
            .iter()
            .zip(&neutral)
            .all(|(&x, &y)| (x - y).abs() < 3e-7)
    );
}

#[test]
fn multiband_examples_match_rms_with_independent_master_gain() {
    let output = std::env::var_os("DIVA_MULTIBAND_EXAMPLES").map(std::path::PathBuf::from);
    if let Some(output) = &output {
        fs::create_dir_all(output).unwrap();
    }
    let dir = tempdir().unwrap();
    for example in [Example::BassControl, Example::DetailLift] {
        let (files, mut project, id) = fixture(dir.path(), example);
        for (suffix, processed) in [("dry", false), ("processed", true)] {
            if processed {
                example.configure(node(&mut project, id));
            }
            let master = project.master().id;
            node(&mut project, master)
                .controls
                .insert(Param::Volume, 0.);
            let rms = |samples: Vec<f32>| {
                let n = samples.len() as f64;
                (samples
                    .into_iter()
                    .map(|x| f64::from(x).powi(2))
                    .sum::<f64>()
                    / n)
                    .sqrt()
            };
            let trial = rms(samples(&files, &project, dir.path(), "Trial", EXAMPLE_RATE));
            let correction = 20. * (0.10 / trial).log10();
            assert!(Param::Volume.spec().accepts(correction));
            node(&mut project, master)
                .controls
                .insert(Param::Volume, correction);
            let matched = rms(samples(&files, &project, dir.path(), "Match", EXAMPLE_RATE));
            assert!((matched - 0.10).abs() < 1e-6);
            if let Some(output) = &output {
                let path = output.join(format!("{}-{suffix}.wav", example.name()));
                export(&files, &project, &path, EXAMPLE_RATE, WaveFormat::Pcm16);
            }
        }
    }
}
