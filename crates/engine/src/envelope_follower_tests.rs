use crate::{
    AudioStatus, Offline, PatchPaths,
    live::{Action, Controller},
    live_tests::no_heap,
    render::{Plan, Player},
};
use diva_domain::*;
use sha2::{Digest, Sha256};
use std::path::Path;
use tempfile::tempdir;

const RATE: u32 = 48_000;
const CYCLE: usize = 4_800;

fn player(
    p: &mut Project,
    paths: &mut PatchPaths,
    dir: &Path,
    name: &str,
    sample: impl Fn(usize) -> [i16; 2],
) -> Node {
    let path = dir.join(format!("{name}.wav"));
    let size = CYCLE as u32 * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    for i in 0..CYCLE {
        for channel in sample(i) {
            wav.extend(channel.to_le_bytes());
        }
    }
    std::fs::write(&path, &wav).unwrap();
    let id = Id::new();
    p.assets.push(Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/{name}.wav"),
        bytes: wav.len() as u64,
        checksum: format!("{:x}", Sha256::digest(&wav)),
        patches: vec![],
    });
    paths.insert(id, path);
    let mut node = Node::new(NodeKind::AudioPlayer, name, 0., 0.);
    node.recordings.push(id);
    for start in [Time::ZERO, Time::new(1, 20)] {
        p.audio_placements
            .push(AudioPlacement::new(node.id, id, start, Time::new(1, 20)));
    }
    node
}

struct Fixture {
    project: Project,
    paths: PatchPaths,
    detector: Id,
    kick: Id,
    tone: Id,
    route: Id,
}

fn fixture(dir: &Path, sidechain: impl Fn(usize) -> [i16; 2]) -> Fixture {
    let mut project = Project::new("Follower test");
    project.bpm = 120.;
    let mut paths = PatchPaths::new();
    let kick = player(&mut project, &mut paths, dir, "Detector input", sidechain);
    let tone = player(&mut project, &mut paths, dir, "Tone", |_| [8_192, 0]);
    let mut detector = Node::new(NodeKind::EnvelopeFollower, "Envelope Follower", 0., 0.);
    for (param, value) in [(Param::FollowerAttack, 10.), (Param::FollowerRelease, 20.)] {
        detector.sync.remove(&param);
        detector.controls.insert(param, value);
    }
    let modulate =
        Connection::modulation(&detector, &tone, Target::Node(tone.id, Param::Volume), -1.);
    let route = modulate.id;
    project.connections.extend([
        Connection::new(&kick, Port::Out, &detector, 0),
        Connection::new(&tone, Port::Out, project.master(), 0),
        modulate,
    ]);
    let (kick_id, tone_id, detector_id) = (kick.id, tone.id, detector.id);
    project.nodes.extend([kick, tone, detector]);
    Fixture {
        project,
        paths,
        detector: detector_id,
        kick: kick_id,
        tone: tone_id,
        route,
    }
}

fn live(project: &Project, paths: &PatchPaths, block: usize, n: usize) -> Vec<[f32; 2]> {
    let mut player = Player::new(Plan::new(project, paths, RATE, None).unwrap());
    player.play();
    let mut samples = vec![[0.; 2]; n];
    for frames in samples.chunks_mut(block) {
        no_heap(|| player.read(frames).unwrap());
    }
    samples
}

fn pulses(i: usize) -> [i16; 2] {
    match i {
        0..960 => [0, -16_384],
        1_920..2_880 => [16_384, 8_192],
        _ => [0, 0],
    }
}

fn attenuated(envelope: f64) -> f32 {
    let db = Param::Volume.spec().modulated(0., -envelope);
    0.25 * 10_f32.powf(db as f32 / 20.)
}

#[test]
fn envelope_follower_links_channels_and_ducks_with_sample_timed_attack_and_release() {
    let dir = tempdir().unwrap();
    let f = fixture(dir.path(), pulses);
    let output = live(&f.project, &f.paths, 91, CYCLE);
    let rising = |n: f64| 0.5 * (1. - (-n / 480.).exp());
    let release = |n: f64| rising(960.) * (-n / 960.).exp();
    for (i, env) in [
        (0, rising(1.)),
        (479, rising(480.)),
        (959, rising(960.)),
        (960, release(1.)),
        (1_919, release(960.)),
        (
            2_399,
            0.5 - (0.5 - release(960.)) * std::f64::consts::E.recip(),
        ),
    ] {
        assert!((output[i][0] - attenuated(env)).abs() < 1e-6, "frame {i}");
    }
    assert!(output.iter().all(|sample| sample[1] == 0.));

    let mut solo = f.project.clone();
    solo.nodes
        .iter_mut()
        .find(|n| n.id == f.tone)
        .unwrap()
        .controls
        .insert(Param::Solo, 1.);
    let output = live(&solo, &f.paths, 73, CYCLE);
    assert!(output.iter().all(|&sample| sample == [0.25, 0.]));

    // A real parallel branch still reaches Master at its original stereo level.
    let mut parallel = f.project.clone();
    parallel.connections.retain(|cable| cable.id != f.route);
    parallel.connections.push(Connection::new(
        parallel.node(f.kick).unwrap(),
        Port::Out,
        parallel.master(),
        0,
    ));
    let output = live(&parallel, &f.paths, 145, CYCLE);
    assert_eq!(output[0], [0.25, -0.5]);
    assert_eq!(output[1920], [0.75, 0.25]);
}

#[test]
fn envelope_follower_quiet_input_sensitivity_range_and_live_trace_without_target() {
    let dir = tempdir().unwrap();
    let mut f = fixture(dir.path(), |i| if i < 960 { [0, 32] } else { [0, 0] });
    let settings = &mut f.project.nodes.last_mut().unwrap().controls;
    settings.insert(Param::FollowerSensitivity, 6.);
    settings.insert(Param::FollowerAttack, 0.);
    settings.insert(Param::FollowerRelease, 0.);
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    let mut status = AudioStatus::default();
    let mut frames = [[0.; 2]; 480];
    ui.update(&f.project, &f.paths).unwrap();
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut frames));
    ui.poll(&mut status);
    let expected = 10_f64.powf(6. / 20.) / 1024.;
    assert!((status.modulation[&f.route].source - expected).abs() < 1e-10);
    assert!((frames[0][0] - attenuated(expected)).abs() < 1e-6);
    no_heap(|| audio.render(&mut frames));
    no_heap(|| audio.render(&mut frames));
    ui.poll(&mut status);
    assert_eq!(status.modulation[&f.route].source, 0.);
    assert_eq!(frames[0], [0.25, 0.]);

    // Park the Modulation output while still monitoring the Audio input.
    f.project.connections.retain(|cable| cable.id != f.route);
    f.project
        .nodes
        .last_mut()
        .unwrap()
        .controls
        .insert(Param::FollowerPolarity, 1.);
    ui.update(&f.project, &f.paths).unwrap();
    ui.action(Action::PlayFrom(Time::ZERO));
    for _ in 0..3 {
        no_heap(|| audio.render(&mut frames));
    }
    ui.poll(&mut status);
    let trace = &status.envelopes[&f.detector];
    assert!(
        trace
            .iter()
            .any(|&value| (f64::from(value) - (2. * expected - 1.)).abs() < 1e-6)
    );
    assert_eq!(trace.last(), Some(&-1.));
    assert!(frames.iter().all(|&sample| sample == [0.25, 0.]));
    ui.action(Action::Seek(Time::new(1, 40)));
    no_heap(|| audio.render(&mut frames));
    ui.poll(&mut status);
    assert!(
        status.envelopes[&f.detector]
            .iter()
            .all(|&value| value == -1.)
    );
}

#[test]
fn envelope_follower_drum_transients_match_on_seek_wrap_reopen_and_offline() {
    let dir = tempdir().unwrap();
    let mut f = fixture(dir.path(), |i| {
        let local = i % (CYCLE / 3);
        let t = local as f64 / f64::from(RATE);
        let kick = 22_000. * (-160. * t).exp() * ((61. * t + 0.15) * std::f64::consts::TAU).sin();
        [kick as i16, -(kick as i16)]
    });
    let division = Division::try_from([1, 128]).unwrap();
    let node = f.project.nodes.last_mut().unwrap();
    node.sync.insert(Param::FollowerAttack, division);
    node.sync
        .insert(Param::FollowerRelease, Division::try_from([1, 64]).unwrap());
    let start = Time::new(1, 20);
    let mut session = Session::new(f.project.clone()).unwrap();
    let depth = Target::Connection(f.route, Param::Depth);
    session.execute(Command::SetValue(depth, -0.7)).unwrap();
    let p: Project =
        serde_json::from_slice(&serde_json::to_vec(session.project()).unwrap()).unwrap();
    p.validate().unwrap();
    assert_eq!(
        p.division(Target::Node(f.detector, Param::FollowerAttack), Time::ZERO),
        Some(division)
    );
    let render_bars = [Time::ZERO, start];
    let mut expected = Vec::new();
    for from in render_bars {
        let mut player = Player::new(Plan::new(&p, &f.paths, RATE, None).unwrap());
        player.seek(from);
        player.play();
        let mut samples = vec![[0.; 2]; CYCLE];
        player.read(&mut samples).unwrap();
        assert!(samples.iter().any(|s| s[0] < 0.23));
        for size in [1, 37, 512] {
            let mut export = Offline::new(&p, &f.paths, RATE, from, from + start, 0.).unwrap();
            let mut exported = vec![[0.; 2]; CYCLE];
            for block in exported.chunks_mut(size) {
                assert_eq!(export.read(block).unwrap(), block.len());
            }
            assert_eq!(samples, exported);
        }
        expected = samples;
    }
    let mut looping = p;
    looping.loop_range = LoopRange {
        enabled: true,
        start,
        end: Time::new(1, 10),
    };
    for block in [1, 79, 1_027] {
        let cycles = live(&looping, &f.paths, block, 3 * CYCLE);
        for cycle in cycles.chunks(CYCLE) {
            assert_eq!(cycle, expected);
        }
    }
}

#[test]
fn envelope_follower_sync_scales_the_time_constant_with_tempo() {
    let dir = tempdir().unwrap();
    let mut f = fixture(dir.path(), |_| [0, -16_384]);
    let division = Division::try_from([1, 128]).unwrap();
    f.project
        .nodes
        .last_mut()
        .unwrap()
        .sync
        .insert(Param::FollowerAttack, division);
    for tempo in [60., 120., 240.] {
        f.project.bpm = tempo;
        let tau = division.seconds(tempo) * f64::from(RATE);
        let sample = live(&f.project, &f.paths, 1, 1)[0][0];
        let expected = attenuated(0.5 * (1. - (-1. / tau).exp()));
        assert!((sample - expected).abs() < 1e-7);
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn envelope_follower_aligns_a_delayed_tap_without_delaying_a_monitor_only_master() {
    let dir = tempdir().unwrap();
    let mut f = fixture(dir.path(), pulses);
    f.project.loop_range = LoopRange {
        enabled: true,
        start: Time::new(1, 20),
        end: Time::new(1, 10),
    };
    let reference = live(&f.project, &f.paths, 61, 2 * CYCLE);
    let mut effect = Node::new(NodeKind::Effect(Effect::Hollow), "Latency", 0., 0.);
    effect.controls.insert(Param::Bypass, 1.);
    f.project.connections[0].to = effect.id;
    f.project.connections.push(Connection::new(
        &effect,
        Port::Out,
        f.project.node(f.detector).unwrap(),
        0,
    ));
    f.project.nodes.push(effect);
    let latency = crate::dsp::technical_latency(Effect::Hollow, RATE, 0);
    assert!(latency > 0);
    for block in [1, 77, 1024] {
        let aligned = live(&f.project, &f.paths, block, 2 * CYCLE + latency);
        assert!(aligned[..latency].iter().all(|&s| s == [0.; 2]));
        assert_eq!(&aligned[latency..], reference.as_slice());
    }

    f.project.connections.retain(|cable| cable.id != f.route);
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    let mut buffer = vec![[0.; 2]; 2 * CYCLE];
    let mut status = AudioStatus::default();
    ui.update(&f.project, &f.paths).unwrap();
    ui.action(Action::Play);
    for block in buffer.chunks_mut(71) {
        no_heap(|| audio.render(block));
    }
    ui.poll(&mut status);
    assert!(
        status.envelopes[&f.detector]
            .iter()
            .any(|&value| value > 0.1)
    );
    assert!(buffer.iter().all(|&sample| sample == [0.25, 0.]));
}

#[test]
fn lfo_drives_follower_sensitivity_without_mixing_the_detector_into_master() {
    let dir = tempdir().unwrap();
    let mut f = fixture(dir.path(), |_| [0, 8_192]);
    let detector = f.project.nodes.last_mut().unwrap();
    detector.controls.insert(Param::FollowerAttack, 0.);
    detector.controls.insert(Param::FollowerRelease, 0.);
    let mut lfo = Node::new(NodeKind::Lfo, "Sensitivity sweep", 0., 0.);
    lfo.controls.insert(Param::LfoPhase, 90.);
    let route = Connection::modulation(
        &lfo,
        detector,
        Target::Node(f.detector, Param::FollowerSensitivity),
        0.1,
    );
    let (source, cable) = (lfo.id, route.id);
    f.project.connections.push(route);
    f.project.nodes.push(lfo);
    let reference = live(&f.project, &f.paths, 1, CYCLE);
    assert_eq!(reference, live(&f.project, &f.paths, 257, CYCLE));
    // The quarter-note sine starts at its peak. A depth of 0.1 spans 6 dB.
    for i in [0, 79, 257, 2048, CYCLE - 1] {
        let phase = (i as f64 / 24_000.) * std::f64::consts::TAU;
        let level = 0.25 * 10_f64.powf(6. * phase.cos() / 20.);
        assert!((reference[i][0] - attenuated(level)).abs() < 1e-6);
        assert_eq!(reference[i][1], 0.);
    }
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    let mut status = AudioStatus::default();
    let mut frames = [[0.; 2]; 480];
    ui.update(&f.project, &f.paths).unwrap();
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut frames));
    ui.poll(&mut status);
    assert_eq!(frames, reference[..480]);
    assert!((status.lfo_phases[&source] - (0.25 + 479. / 24_000.)).abs() < 1e-10);
    assert!(status.modulation[&cable].value > 5.9);
    assert!(!status.envelopes[&f.detector].is_empty());
}

#[test]
fn follower_monitor_keeps_master_limiter_lookahead_and_meter_preroll() {
    let dir = tempdir().unwrap();
    let mut f = fixture(dir.path(), pulses);
    f.project.connections.retain(|cable| cable.id != f.route);
    let master = f
        .project
        .nodes
        .iter_mut()
        .find(|node| node.kind == NodeKind::Master)
        .unwrap();
    master.controls.insert(Param::Limiter, 2.);
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    let mut status = AudioStatus::default();
    let mut frames = [[0.; 2]; 960];
    ui.update(&f.project, &f.paths).unwrap();
    ui.action(Action::Play);
    for block in frames.chunks_mut(64) {
        no_heap(|| audio.render(block));
    }
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 960 - 240);
    assert!(frames[..240].iter().all(|&s| s == [0.; 2]));
    assert!(frames[240..].iter().all(|&s| s == [0.25, 0.]));
    assert!(status.envelopes[&f.detector].iter().any(|&v| v > 0.1));
}
