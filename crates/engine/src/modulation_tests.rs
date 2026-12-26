#![cfg(feature = "registry-fixtures")]

use crate::{
    AudioStatus, Offline, PatchPaths,
    audio_player_tests::song,
    fixtures::automation,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
    render::{Plan, Player},
};
use diva_domain::*;
use tempfile::tempdir;

fn source(level: f64, bipolar: bool) -> Node {
    let mut node = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar,
        },
        "Source",
        0.,
        0.,
    );
    node.controls.insert(Param::FixtureLevel, level);
    node
}

fn play(p: &Project, paths: &PatchPaths, block: usize) -> Vec<[f32; 2]> {
    let mut live = Player::new(Plan::new(p, paths, 48000, None).unwrap());
    live.play();
    let mut out = vec![[0.; 2]; 9600];
    for frames in out.chunks_mut(block) {
        no_heap(|| live.read(frames).unwrap());
    }
    out
}

fn export(p: &Project, paths: &PatchPaths, block: usize) -> Vec<[f32; 2]> {
    let mut offline = Offline::new(p, paths, 48000, Time::ZERO, Time::new(1, 10), 0.).unwrap();
    let mut out = vec![[0.; 2]; offline.frames() as usize];
    for frames in out.chunks_mut(block) {
        assert_eq!(offline.read(frames).unwrap(), frames.len());
    }
    out
}

#[test]
fn modulation_sums_before_clamping_and_preserves_a_negative_sample_and_signed_depth() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let a = source(1., false);
    let b = source(-1., true);
    let player = &p.nodes[1];
    let volume = Target::Node(player.id, Param::Volume);
    let pan = Target::Node(player.id, Param::Pan);
    let routes = [
        Connection::modulation(&a, player, volume, 1.),
        Connection::modulation(&b, player, volume, 1.),
        Connection::modulation(&b, player, pan, -1.),
    ];
    p.nodes.extend([a, b]);
    let reference = play(&p, &paths, 128);
    p.connections.extend(routes);
    let result = play(&p, &paths, 17);
    for (sample, original) in result.iter().zip(reference) {
        assert!(sample[0].abs() < 1e-7);
        assert_eq!(sample[1], original[1]);
    }
    p.connections.pop();
    p.connections.pop();
    let result = play(&p, &paths, 7);
    let gain = 10.0_f32.powf(6. / 20.);
    assert!((result[0][0] - gain / 32768.).abs() < 1e-9);
}

#[test]
fn modulation_follows_live_override_resume_and_depth_without_rewriting_the_curve() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let node = source(0.5, false);
    let target = Target::Node(p.master().id, Param::Volume);
    let cable = Connection::modulation(&node, p.master(), target, -0.5);
    let depth = Target::Connection(cable.id, Param::Depth);
    let id = cable.id;
    p.nodes.push(node.clone());
    p.connections.push(cable);
    automation(&mut p, target, &[(Time::ZERO, -6.), (Time::ONE, -6.)]);
    let original = p.curve(target).unwrap().clone();
    let mut edits = Session::new(p).unwrap();
    let (mut ui, mut audio) = Controller::channel(48000).unwrap();
    let mut status = AudioStatus::default();
    let mut out = [[0.; 2]; 512];
    ui.update(edits.project(), &paths).unwrap();
    ui.action(Action::Play);
    for (i, (command, base, expected)) in [
        (None, -6., -15.),
        (Some(Command::SetValue(target, 0.)), 0., -9.),
        (Some(Command::ResumeAutomation(Some(target))), -6., -15.),
        (Some(Command::SetValue(depth, 0.25)), -6., -1.5),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(command) = command {
            edits.execute(command).unwrap();
            assert_ne!(ui.update(edits.project(), &paths).unwrap(), Edit::Plan);
        }
        no_heap(|| audio.render(&mut out));
        ui.poll(&mut status);
        let reading = status.modulation[&id];
        assert_eq!(
            (reading.source, reading.base, reading.value),
            (0.5, base, expected)
        );
        let input = (256 * (i + 1)) as f32 + 0.5;
        let level = input / 32768. * 10_f32.powf(expected as f32 / 20.);
        assert!((out[511][0] - level).abs() < 1e-6);
        assert!(!status.signals.contains_key(&id));
    }
    assert_eq!(edits.project().curve(target), Some(&original));
    edits.execute(Command::Disconnect(id)).unwrap();
    assert_eq!(edits.project().curve(target), Some(&original));
    let out = play(edits.project(), &paths, 128);
    assert!((out[0][0] - 10_f32.powf(-6. / 20.) / 32768.).abs() < 1e-9);
}

#[test]
fn modulation_is_sample_accurate_on_seek_wrap_reopen_and_offline_render() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let node = source(0., true);
    let send = Target::Connection(p.connections[0].id, Param::Send);
    let route = Connection::modulation(&node, p.master(), send, 0.25);
    let depth = Target::Connection(route.id, Param::Depth);
    p.connections.push(route);
    p.nodes.push(node.clone());
    let begin = Time::new(1, 40);
    let end = Time::new(1, 20);
    automation(
        &mut p,
        Target::Node(node.id, Param::FixtureLevel),
        &[(Time::ZERO, -1.), (end, 1.)],
    );
    automation(&mut p, depth, &[(Time::ZERO, 0.25), (end, -0.25)]);
    let audio = play(&p, &paths, 1);
    assert!((audio[0][0] - 10_f32.powf(-15. / 20.) / 32768.).abs() < 1e-9);
    assert_eq!(audio[2400][0], 1201. / 32768.);
    let loaded: Project = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    for size in [11, 128, 511] {
        assert_eq!(play(&loaded, &paths, size), audio);
        assert_eq!(export(&loaded, &paths, size), audio);
    }
    let mut live = Player::new(Plan::new(&p, &paths, 48000, None).unwrap());
    live.play();
    live.seek(begin);
    let mut block = [[0.; 2]; 97];
    live.read(&mut block).unwrap();
    assert_eq!(block, audio[2400..2497]);
    p.loop_range = LoopRange {
        enabled: true,
        start: begin,
        end,
    };
    let wrapped = play(&p, &paths, 51);
    for chunk in wrapped.chunks(2400) {
        assert_eq!(chunk, &audio[2400..4800]);
    }
}

#[test]
fn delayed_control_and_direct_audio_meet_at_the_same_frame_without_detector_leakage() {
    let dir = tempdir().unwrap();
    let (project, paths) = song(dir.path());
    let targets = [
        Target::Node(project.nodes[1].id, Param::Volume),
        Target::Connection(project.connections[0].id, Param::Send),
    ];
    for target in targets {
        let mut p = project.clone();
        let mut tap = p.nodes[1].clone();
        tap.id = Id::new();
        let mut clip = p.audio_placements[0].clone();
        clip.id = Id::new();
        clip.player = tap.id;
        p.audio_placements.push(clip);
        let detector = Node::new(
            NodeKind::ModulationFixture {
                audio: true,
                bipolar: false,
            },
            "Detector",
            0.,
            0.,
        );
        let mut delayed = Node::new(NodeKind::Effect(Effect::Hollow), "Latency", 0., 0.);
        delayed.controls.insert(Param::Bypass, 1.);
        let dest = if target.param() == Param::Send {
            p.master()
        } else {
            &p.nodes[1]
        };
        let route = Connection::modulation(&detector, dest, target, -1.);
        p.connections
            .extend([Connection::new(&tap, Port::Out, &detector, 0), route]);
        p.nodes.extend([tap.clone(), detector.clone()]);
        let reference = export(&p, &paths, 13);
        let input = 4800.5_f32 / 32768.;
        let gain = target.param().spec().modulated(0., -f64::from(input));
        assert!((reference[9599][0] - input * 10_f32.powf(gain as f32 / 20.)).abs() < 1e-6);
        p.connections[1].to = delayed.id;
        p.connections
            .push(Connection::new(&delayed, Port::Out, &detector, 0));
        p.nodes.push(delayed);
        for size in [1, 41, 128, 1024] {
            assert_eq!(export(&p, &paths, size), reference);
        }
    }
}

#[test]
fn modulation_applies_to_the_selected_eq_band_after_another_band_is_removed() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let mut eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    eq.bands.extend([EqBand::default(), EqBand::default()]);
    let first = eq.bands[0].id;
    let held = Target::Band(eq.id, eq.bands[1].id, Param::Gain);
    eq.bands[0].controls.insert(Param::Frequency, 100.);
    eq.bands[1].controls.insert(Param::Frequency, 1000.);
    p.connections[0].to = eq.id;
    p.connections
        .push(Connection::new(&eq, Port::Out, p.master(), 0));
    let source = source(0.5, false);
    let cable = Connection::modulation(&source, &eq, held, -0.5);
    p.nodes.push(source);
    p.nodes.push(eq.clone());
    let mut reference = p.clone();
    reference.nodes.last_mut().unwrap().bands[1]
        .controls
        .insert(Param::Gain, Param::Gain.spec().modulated(0., -0.25));
    let expected = play(&reference, &paths, 31);
    p.connections.push(cable);
    assert_eq!(play(&p, &paths, 21), expected);

    let mut session = Session::new(p).unwrap();
    session.execute(Command::DeleteBand(eq.id, first)).unwrap();
    assert_eq!(
        session.project().connections.last().unwrap().target,
        Some(held)
    );
    reference.nodes.last_mut().unwrap().bands.remove(0);
    assert_eq!(
        play(session.project(), &paths, 101),
        play(&reference, &paths, 128)
    );
}

#[test]
fn modulation_fanout_does_not_allocate_or_mix_control_signals_as_audio() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let expected = play(&p, &paths, 128);
    let node = source(1., false);
    p.connections.clear();
    for _ in 0..32 {
        let fx = Node::new(NodeKind::Blender, "Return", 0., 0.);
        let route = Connection::new(&fx, Port::Out, p.master(), 0);
        let send = Target::Connection(route.id, Param::Send);
        p.connections.extend([
            Connection::new(&p.nodes[1], Port::Out, &fx, 0),
            route,
            Connection::modulation(&node, p.master(), send, -0.5),
        ]);
        p.nodes.push(fx);
    }
    p.nodes.push(node);
    let actual = play(&p, &paths, 63);
    for (sample, raw) in actual.iter().zip(expected) {
        assert!((sample[0] - raw[0] * 32. * 10_f32.powf(-30. / 20.)).abs() < 1e-6);
    }
}

#[test]
fn modulation_utility_gain_preserves_hard_silence_and_can_raise_its_ramped_base() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let utility = Node::new(NodeKind::Effect(Effect::Utility), "Utility", 0., 0.);
    p.connections[0].to = utility.id;
    p.connections
        .push(Connection::new(&utility, Port::Out, p.master(), 0));
    let modulator = source(1., false);
    let target = Target::Node(utility.id, Param::UtilityGain);
    let route = Connection::modulation(&modulator, &utility, target, -1.);
    let id = route.id;
    p.connections.push(route);
    p.nodes.extend([utility, modulator]);
    assert!(
        play(&p, &paths, 128)
            .iter()
            .all(|sample| *sample == [0.; 2])
    );

    let floor = Param::UtilityGain.spec().min;
    let mut edits = Session::new(p).unwrap();
    edits
        .execute(Command::Compound(vec![
            Command::SetValue(target, floor),
            Command::SetValue(Target::Connection(id, Param::Depth), 0.5),
        ]))
        .unwrap();
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(edits.project(), &paths).unwrap();
    ui.action(Action::Play);
    let mut frame = [[0.; 2]; 1];
    no_heap(|| audio.render(&mut frame));
    assert!(frame[0][0] > 0.);

    edits.execute(Command::SetValue(target, 0.)).unwrap();
    assert_ne!(ui.update(edits.project(), &paths).unwrap(), Edit::Plan);
    no_heap(|| audio.render(&mut frame));
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    let reading = status.modulation[&id];
    assert_eq!(reading.base, floor);
    assert_eq!(
        reading.value,
        Param::UtilityGain.spec().modulated(floor, 0.5)
    );
    assert!(frame[0][0] > 0.);
}
