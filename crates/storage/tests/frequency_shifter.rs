use diva_domain::*;
use diva_storage::*;
use std::{f64::consts::TAU, fs, path::Path};
use tempfile::tempdir;

const KIND: Effect = Effect::FrequencyShifter;
const SOURCE_RATE: u32 = 48_000;

fn write_wave(path: &Path, samples: impl IntoIterator<Item = i16>) {
    let pcm: Vec<_> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
    let size = u32::try_from(pcm.len()).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(SOURCE_RATE.to_le_bytes());
    wav.extend((SOURCE_RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    wav.extend(pcm);
    fs::write(path, wav).unwrap();
}

fn pcm(sample: f64) -> i16 {
    (sample * 32767.).round() as i16
}

fn fixture(dir: &Path, percussion: bool) -> (ProjectFiles, Project, Id, Id) {
    let path = dir.join("Synthetic source.wav");
    write_wave(
        &path,
        (0..SOURCE_RATE).flat_map(|i| {
            let time = f64::from(i) / f64::from(SOURCE_RATE);
            let sine = |hz: f64, seconds: f64| (TAU * hz * seconds).sin();
            let [left, right] = if percussion {
                let step = (time * 6.).floor() as usize;
                let t = (time * 6.).fract() / 6.;
                let gate = (t / 0.001).min(1.) * ((1. / 6. - t) / 0.015).min(1.);
                let body =
                    [0.34, 0.12, 0.28, 0.11, 0.31, 0.13][step] * sine(215., t) * (-t / 0.072).exp();
                let click = 0.075
                    * (sine(823., t) + 0.7 * sine(1913., t) + 0.4 * sine(4711., t))
                    * (-t / 0.012).exp();
                [(body + click) * gate, (body * 0.86 + click * 1.07) * gate]
            } else {
                let gate = (time / 0.008).min(1.) * ((1. - time) / 0.012).min(1.);
                [0.2 * (sine(200., time) + sine(400., time)) * gate; 2]
            };
            [pcm(left), pcm(right)]
        }),
    );
    let mut files = ProjectFiles::scratch();
    let asset = files.collect_recording(&path).unwrap();
    let mut project = Project::new("Frequency Shifter verification");
    project.bpm = 120.;
    let mut player = Node::new(NodeKind::AudioPlayer, "Synthetic source", 0., 0.);
    player.recordings.push(asset.id);
    let effect = Node::new(NodeKind::Effect(KIND), KIND.info().name, 0., 0.);
    let (source, id) = (player.id, effect.id);
    project.audio_placements.push(AudioPlacement::new(
        source,
        asset.id,
        Time::ZERO,
        Time::new(1, 2),
    ));
    project.assets.push(asset);
    project.connections.extend([
        Connection::new(&player, Port::Out, &effect, 0),
        Connection::new(&effect, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([player, effect]);
    (files, project, source, id)
}

fn export(files: &ProjectFiles, p: &Project, path: &Path, rate: u32) -> Vec<[f32; 2]> {
    let options = ExportOptions {
        end: Time::new(1, 2),
        rate,
        format: WaveFormat::Float32,
        ..ExportOptions::defaults(p, &[])
    };
    let report = files
        .export(
            p,
            path,
            &options,
            ExportConsent {
                replace: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(report.frames, u64::from(rate));
    let mut frames = Vec::new();
    let info =
        diva_engine::decode_recording(path, |chunk| frames.extend_from_slice(chunk)).unwrap();
    assert_eq!(info.sample_rate, rate);
    frames
}

#[test]
fn frequency_shifter_export_reopens_automation_and_aligns_parallel_branches() {
    let dir = tempdir().unwrap();
    let (mut files, project, source, id) = fixture(dir.path(), true);
    let mut session = Session::new(project.clone()).unwrap();
    let shift = Target::Node(id, Param::ShiftHz);
    session
        .execute(Command::Compound(vec![
            Command::SetValue(Target::Node(id, Param::ShiftFine), -0.75),
            Command::SetValue(Target::Node(id, Param::ShiftStereo), 16.),
            Command::SetValue(Target::Node(id, Param::ShiftFeedback), 22.),
            Command::AddCurve(shift),
            Command::SetPoint(shift, Time::ZERO, -50.),
            Command::SetPoint(shift, Time::new(1, 2), 50.),
        ]))
        .unwrap();
    let path = dir.path().join("Export.wav");
    let render = |files: &ProjectFiles, p: &Project, rate| export(files, p, &path, rate);
    files
        .save_as(session.project(), dir.path(), "Round trip")
        .unwrap();
    let (reopened, loaded) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(&loaded, session.project());

    session
        .execute(Command::SetValue(Target::Node(id, Param::Bypass), 1.))
        .unwrap();
    let bypassed = session.snapshot();
    assert!(session.undo());
    assert_eq!(session.project(), &loaded);

    let mut direct = project;
    let direct_edge = Connection::new(direct.node(source).unwrap(), Port::Out, direct.master(), 0);
    direct.connections = vec![direct_edge.clone()];
    direct.nodes.retain(|node| node.id != id);
    let mut parallel = loaded.clone();
    parallel.connections.push(direct_edge);

    let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    split
        .controls
        .insert(Param::Effect, KIND.selector().unwrap() as f64);
    split.controls.insert(Param::ShiftFeedback, 22.);
    let blend = Node::new(NodeKind::Blender, "Sum", 0., 0.);
    let mut recombined = direct.clone();
    recombined.connections = vec![
        Connection::new(recombined.node(source).unwrap(), Port::Out, &split, 0),
        Connection::new(&split, Port::A, &blend, 0),
        Connection::new(&split, Port::B, &blend, 0),
        Connection::new(&blend, Port::Out, recombined.master(), 0),
    ];
    recombined.nodes.extend([split, blend]);

    for rate in [44_100, 48_000] {
        let dry = render(&files, &direct, rate);
        let wet = render(&files, session.project(), rate);
        assert_eq!(render(&reopened, &loaded, rate), wet);
        assert_eq!(render(&files, &bypassed, rate), dry);
        assert!(
            wet.iter()
                .zip(&dry)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.25)
        );
        assert!(wet.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.));
        let mixed = render(&files, &parallel, rate);
        let reconstructed = render(&files, &recombined, rate);
        for (((dry, wet), mixed), reconstructed) in dry
            .iter()
            .flatten()
            .zip(wet.iter().flatten())
            .zip(mixed.iter().flatten())
            .zip(reconstructed.iter().flatten())
        {
            assert!((mixed - (dry + wet)).abs() < 3e-7);
            assert!((reconstructed - dry).abs() < 3e-7);
        }
    }
}

#[test]
fn frequency_shifter_examples_are_level_matched() {
    let dir = tempdir().unwrap();
    let output = std::env::var_os("DIVA_FREQUENCY_SHIFTER_EXAMPLES").map(std::path::PathBuf::from);
    if let Some(output) = &output {
        fs::create_dir_all(output).unwrap();
    }
    let silence = vec![0_i16; 12_000];
    for percussion in [false, true] {
        let (files, project, _, id) = fixture(dir.path(), percussion);
        let path = dir.path().join("Export.wav");
        let presets: &[(_, _, _, _)] = if percussion {
            &[(0., 0., 0., 0.), (73., 21., 45., 100.)]
        } else {
            &[(0., 0., 0., 0.), (50., 0., 0., 100.), (-50., 0., 0., 100.)]
        };
        let mut examples = Vec::new();
        for (index, &(offset, stereo, feedback, mix)) in presets.iter().enumerate() {
            if index != 0 {
                examples.extend_from_slice(&silence);
            }
            let mut session = Session::new(project.clone()).unwrap();
            let target = |key| Target::Node(id, key);
            session
                .execute(Command::Compound(vec![
                    Command::SetValue(target(Param::ShiftHz), offset),
                    Command::SetValue(target(Param::ShiftStereo), stereo),
                    Command::SetValue(target(Param::ShiftFeedback), feedback),
                    Command::SetValue(target(Param::ShiftMix), mix),
                ]))
                .unwrap();
            let frames = export(&files, session.project(), &path, SOURCE_RATE);
            let rms = (frames
                .iter()
                .flatten()
                .map(|&x| f64::from(x).powi(2))
                .sum::<f64>()
                / (frames.len() * 2) as f64)
                .sqrt();
            let matched: Vec<_> = frames
                .into_iter()
                .flatten()
                .map(|x| {
                    let matched = f64::from(x) * 0.1 / rms;
                    assert!(matched.abs() < 1.);
                    pcm(matched)
                })
                .collect();
            let actual_rms = (matched
                .iter()
                .map(|&x| (f64::from(x) / 32767.).powi(2))
                .sum::<f64>()
                / matched.len() as f64)
                .sqrt();
            assert!((actual_rms - 0.1).abs() < 2e-6);
            examples.extend(matched);
        }
        if let Some(output) = &output {
            let name = if percussion {
                "frequency-shifter-percussion.wav"
            } else {
                "frequency-shifter-partials.wav"
            };
            write_wave(&output.join(name), examples);
        }
    }
}
