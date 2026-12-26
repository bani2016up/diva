use diva_domain::*;
use diva_engine::{Layout, Live, RecordingInfo, decode_recording};
use diva_storage::*;
use std::{
    f64::consts::TAU,
    fs,
    path::{Path, PathBuf},
};
use tempfile::tempdir;

const RATE: u32 = 48_000;
const SOURCE_RATE: u32 = 24_000;
type Frame = [f32; 2];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sweep {
    Bass,
    Drum,
}

struct Rig {
    files: ProjectFiles,
    project: Project,
    carrier: Node,
    filter: Node,
    modulation: Id,
}

fn pcm16(rate: u32, frames: &[Frame]) -> Vec<u8> {
    let size = u32::try_from(frames.len() * 4).unwrap();
    let mut buffer = b"RIFF".to_vec();
    buffer.extend((36 + size).to_le_bytes());
    buffer.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    buffer.extend(rate.to_le_bytes());
    buffer.extend((4 * rate).to_le_bytes());
    buffer.extend(b"\x04\0\x10\0data");
    buffer.extend(size.to_le_bytes());
    for x in frames.iter().flatten() {
        buffer.extend(((x * 32767.).round() as i16).to_le_bytes());
    }
    buffer
}

fn add_player(
    project: &mut Project,
    files: &mut ProjectFiles,
    directory: &Path,
    name: &str,
    signal: impl Fn(f64) -> [f64; 2],
) -> Node {
    let path = directory.join(format!("{name}.wav"));
    let samples: Vec<_> = (0..SOURCE_RATE)
        .map(|i| signal(f64::from(i) / f64::from(SOURCE_RATE)).map(|x| x as f32))
        .collect();
    fs::write(&path, pcm16(SOURCE_RATE, &samples)).unwrap();
    let asset = files.collect_recording(&path).unwrap();
    let mut player = Node::new(NodeKind::AudioPlayer, name, 0., 0.);
    player.recordings.push(asset.id);
    project.audio_placements.push(AudioPlacement::new(
        player.id,
        asset.id,
        Time::ZERO,
        Time::new(1, 2),
    ));
    project.assets.push(asset);
    project.nodes.push(player.clone());
    player
}

fn wave(freq: f64, seconds: f64) -> f64 {
    (TAU * freq * seconds).sin()
}

fn fixture(dir: &Path, sweep: Sweep) -> Rig {
    let mut files = ProjectFiles::scratch();
    let mut project = Project::new("Filter exercise");
    project.bpm = 120.;
    let carrier = add_player(&mut project, &mut files, dir, "Synth carrier", |t| {
        let gate = (t / 0.008).min(1.) * ((1. - t) / 0.015).min(1.);
        let (body, detail) = match sweep {
            Sweep::Bass => (
                (1..=8)
                    .map(|n| 0.34 * wave(80. * f64::from(n), t) / f64::from(n))
                    .sum::<f64>(),
                0.14 * wave(800., t) + 0.06 * wave(1600., t),
            ),
            Sweep::Drum => (
                0.16 * wave(200., t),
                0.23 * wave(1000., t) + 0.13 * wave(1700., t) + 0.045 * wave(3100., t),
            ),
        };
        [(body + detail) * gate, (body - 0.7 * detail) * gate]
    });

    let mut filter = Node::new(NodeKind::Effect(Effect::AutoFilter), "Auto Filter", 0., 0.);
    let cutoff = Target::Node(filter.id, Param::AutoFilterCutoff);
    let anchor = if sweep == Sweep::Bass { 740. } else { 220. };
    filter.controls.extend([
        (Param::AutoFilterCutoff, anchor),
        (Param::AutoFilterSlope, 1.),
        (Param::AutoFilterResonance, 50.),
    ]);
    let (source, depth) = match sweep {
        Sweep::Bass => (
            Node::new(NodeKind::Lfo, "Quarter-note sweep", 0., 0.),
            0.030,
        ),
        Sweep::Drum => {
            let drum = add_player(&mut project, &mut files, dir, "Synth drum trigger", |t| {
                let position = (t % 0.5) - 0.125;
                let signal = if position >= 0. {
                    0.74 * wave(55., position)
                        * (-position / 0.054).exp()
                        * (position / 0.003).min(1.)
                } else {
                    0.
                };
                [signal, 0.6 * signal]
            });
            let mut follower = Node::new(NodeKind::EnvelopeFollower, "Drum envelope", 0., 0.);
            follower.controls.insert(Param::FollowerSensitivity, 12.);
            project
                .connections
                .push(Connection::new(&drum, Port::Out, &follower, 0));
            (follower, 0.13)
        }
    };
    let route = Connection::modulation(&source, &filter, cutoff, depth);
    let modulation = route.id;
    project.connections.extend([
        Connection::new(&carrier, Port::Out, &filter, 0),
        Connection::new(&filter, Port::Out, project.master(), 0),
        route,
    ]);
    project.nodes.extend([filter.clone(), source]);
    project.validate().unwrap();
    Rig {
        files,
        project,
        carrier,
        filter,
        modulation,
    }
}

fn export(
    files: &ProjectFiles,
    project: &Project,
    dir: &Path,
    name: &str,
    rate: u32,
) -> Vec<Frame> {
    let target = dir.join(format!("{name}.wav"));
    let options = ExportOptions {
        end: Time::new(1, 2),
        rate,
        format: WaveFormat::Float32,
        ..ExportOptions::defaults(project, &[])
    };
    let report = files
        .export(
            project,
            &target,
            &options,
            ExportConsent {
                replace: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(report.frames, u64::from(rate));
    assert!(report.peak < 1.);
    let mut samples = Vec::new();
    let info = decode_recording(&target, |frames| samples.extend_from_slice(frames)).unwrap();
    assert_eq!(
        info,
        RecordingInfo {
            sample_rate: rate,
            frames: u64::from(rate),
            layout: Layout::Stereo,
        }
    );
    samples
}

fn rms(samples: &[Frame]) -> f64 {
    let squares = samples
        .iter()
        .flatten()
        .map(|&x| f64::from(x).powi(2))
        .sum::<f64>();
    (squares / (2 * samples.len()) as f64).sqrt()
}

fn component(samples: &[Frame], time: f64, seconds: f64, hz: f64, rate: u32) -> f64 {
    let begin = (time * f64::from(rate)).round() as usize;
    let length = (seconds * f64::from(rate)).round() as usize;
    let mut sin = 0.;
    let mut cos = 0.;
    for (i, sample) in samples[begin..begin + length].iter().enumerate() {
        let (s, c) = (TAU * hz * i as f64 / f64::from(rate)).sin_cos();
        sin += s * f64::from(sample[0]);
        cos += c * f64::from(sample[0]);
    }
    2. * sin.hypot(cos) / length as f64
}

#[test]
fn auto_filter_drum_routing_preserves_automation_and_wav_matches_live_after_reopen() {
    let dir = tempdir().unwrap();
    let Rig {
        mut files,
        project,
        carrier,
        filter,
        modulation,
    } = fixture(dir.path(), Sweep::Drum);
    let cutoff = Target::Node(filter.id, Param::AutoFilterCutoff);
    let mut session = Session::new(project).unwrap();
    for command in [
        Command::AddCurve(cutoff),
        Command::SetPoint(cutoff, Time::ZERO, 220.),
        Command::SetPoint(cutoff, Time::new(1, 2), 320.),
    ] {
        session.execute(command).unwrap();
    }
    let project = session.project();
    let expected = export(&files, project, dir.path(), "before reopen", RATE);
    files.save_as(project, dir.path(), "Drum sweep").unwrap();
    let (files, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(project, *session.project());
    assert_eq!(
        export(&files, &project, dir.path(), "reopened", RATE),
        expected
    );

    let dependencies = files.check(&project);
    let mut live = Live::prepare(
        &project,
        &dependencies.render_paths(),
        &dependencies.instruments,
        RATE,
    )
    .unwrap();
    let mut live_samples = vec![[0.; 2]; expected.len()];
    live.play();
    for chunk in live_samples.chunks_mut(157) {
        live.read(chunk).unwrap();
    }
    assert_eq!(live_samples, expected);
    let open = component(&expected, 0.15, 0.05, 1000., RATE);
    let closed = component(&expected, 0.05, 0.05, 1000., RATE);
    assert!(open > 0.03 && open > 8. * closed, "{open} vs {closed}");

    let curve = project.curve(cutoff).unwrap().clone();
    session.execute(Command::Disconnect(modulation)).unwrap();
    let disconnected = session.project();
    assert_eq!(disconnected.curve(cutoff), Some(&curve));
    assert_eq!(
        disconnected.node(filter.id).unwrap().controls[&Param::AutoFilterCutoff],
        220.
    );
    let no_mod = export(&files, disconnected, dir.path(), "without drums", RATE);
    assert!(component(&no_mod, 0.15, 0.05, 1000., RATE) < 0.10 * open);
    assert!(session.undo());

    let bypass = Target::Node(filter.id, Param::Bypass);
    session.execute(Command::SetValue(bypass, 1.)).unwrap();
    let dry = export(&files, session.project(), dir.path(), "bypass", RATE);
    let mut direct = project.clone();
    direct.connections.retain(|edge| edge.from != filter.id);
    direct
        .connections
        .push(Connection::new(&carrier, Port::Out, direct.master(), 0));
    assert_eq!(export(&files, &direct, dir.path(), "direct", RATE), dry);
    assert!(session.undo());
    assert_eq!(
        export(&files, session.project(), dir.path(), "undo bypass", RATE),
        expected
    );

    let mut parallel = session.project().clone();
    parallel
        .connections
        .push(Connection::new(&carrier, Port::Out, parallel.master(), 0));
    let sum = export(&files, &parallel, dir.path(), "parallel", RATE);
    for ((wet, dry), sum) in expected.iter().zip(dry).zip(sum) {
        assert_eq!(std::array::from_fn(|i| wet[i] + dry[i]), sum);
    }
}

fn compare(first: Vec<Frame>, second: Vec<Frame>) -> Vec<Frame> {
    let matched = [first, second].map(|mut frames| {
        let gain = 0.1 / rms(&frames);
        for x in frames.iter_mut().flatten() {
            *x *= gain as f32;
            assert!(x.abs() < 1.);
        }
        assert!((rms(&frames) - 0.1).abs() < 1e-6);
        frames
    });
    let difference: f64 = matched[0]
        .iter()
        .flatten()
        .zip(matched[1].iter().flatten())
        .map(|(&a, &b)| f64::from(a - b).powi(2))
        .sum();
    assert!(
        difference > 1.,
        "Level-matched variants should sound different"
    );
    let [mut first, second] = matched;
    first.resize(first.len() + (RATE / 8) as usize, [0.; 2]);
    first.extend(second);
    first
}

#[test]
fn auto_filter_examples_compare_clean_and_driven_bass_and_drum_controlled_filter() {
    let dir = tempdir().unwrap();
    let output = std::env::var_os("DIVA_AUTO_FILTER_EXAMPLES").map(PathBuf::from);
    if let Some(output) = &output {
        fs::create_dir_all(output).unwrap();
    }
    for (sweep, name) in [
        (Sweep::Bass, "auto-filter-bass"),
        (Sweep::Drum, "auto-filter-drum-envelope"),
    ] {
        let Rig {
            files,
            project,
            filter,
            modulation,
            ..
        } = fixture(dir.path(), sweep);
        let mut session = Session::new(project).unwrap();
        let data = match sweep {
            Sweep::Bass => {
                let clean = export(&files, session.project(), dir.path(), "clean", RATE);
                let top = component(&clean, 0.0875, 0.075, 800., RATE);
                let bottom = component(&clean, 0.3375, 0.075, 800., RATE);
                assert!(top > 0.05 && top > 8. * bottom, "{top} vs {bottom}");
                session
                    .execute(Command::SetValue(
                        Target::Node(filter.id, Param::AutoFilterDrive),
                        20.,
                    ))
                    .unwrap();
                let driven = export(&files, session.project(), dir.path(), "driven", RATE);
                compare(clean, driven)
            }
            Sweep::Drum => {
                let triggered = export(&files, session.project(), dir.path(), "triggered", RATE);
                session.execute(Command::Disconnect(modulation)).unwrap();
                let static_cutoff = export(&files, session.project(), dir.path(), "static", RATE);
                compare(static_cutoff, triggered)
            }
        };
        if let Some(output) = &output {
            fs::write(output.join(format!("{name}.wav")), pcm16(RATE, &data)).unwrap();
        }
    }
}
