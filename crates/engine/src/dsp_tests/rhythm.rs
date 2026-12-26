use super::*;
use crate::{
    Offline, audio_player_tests,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
};

const MODES: [Effect; 2] = [Effect::Tremolo, Effect::AutoPan];

fn sine(kind: Effect) -> Controls {
    let keys = kind.rhythm_parameters().unwrap();
    Controls::from([
        (keys.depth, 100.),
        (keys.rate, 2.),
        (keys.phase, 0.),
        (keys.waveform, 0.),
    ])
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-6, "{a} ≠ {b}");
}

#[test]
fn shared_clock_produces_simultaneous_troughs_and_alternating_peaks() {
    let tremolo_params = sine(Effect::Tremolo);
    let pan_params = sine(Effect::AutoPan);
    let mut tremolo = EffectUnit::new(Effect::Tremolo, RATE, 0);
    let mut pan = EffectUnit::new(Effect::AutoPan, RATE, 0);
    for i in 0..24_000 {
        let phase = std::f64::consts::TAU * i as f64 / 24_000.;
        let sample = 0.6 * (phase * 212.).cos() as f32;
        let mono = [sample; 2];
        let stereo = [sample, -sample * 0.4];
        let [tl, tr] = tremolo.process(stereo, &tremolo_params, false);
        let [pl, pr] = pan.process(mono, &pan_params, false);

        near(tr, -0.4 * tl);
        near(pl * pl + pr * pr, 2. * sample * sample);
        assert!(tl.abs() <= sample.abs());
        assert!(((pl + pr) / 2.).abs() <= sample.abs() + 1e-6);

        if i == 6_000 {
            near(tl, sample);
            near(pl, 0.);
            near(pr, sample * 2f32.sqrt());
        } else if i == 18_000 {
            near(tl, 0.);
            near(tr, 0.);
            near(pl, sample * 2f32.sqrt());
            near(pr, 0.);
        }
    }
}

#[test]
fn hard_pan_isolates_channels_and_bypass_keeps_latency_at_zero() {
    for kind in MODES {
        let keys = kind.rhythm_parameters().unwrap();
        let mut params = sine(kind);
        params.insert(keys.phase, 90.);
        let frame = [0.75, -0.3];
        let mut unit = EffectUnit::new(kind, RATE, 0);
        let mut zero = params.clone();
        zero.insert(keys.depth, 0.);
        assert_eq!(unit.latency(), 0);
        assert_eq!(unit.process(frame, &zero, false), frame);
        assert_eq!(unit.process(frame, &params, true), frame);

        unit.reset();
        let weighted = unit.process(frame, &params, false);
        unit.reset();
        assert_eq!(
            unit.process([frame[0], 0.], &params, false),
            [weighted[0], 0.]
        );
        unit.reset();
        assert_eq!(
            unit.process([0., frame[1]], &params, false),
            [0., weighted[1]]
        );
    }
}

#[test]
fn splitter_switch_keeps_the_rhythm_and_reconstructs_both_channel_inputs() {
    let mut project = Project::new("Rhythm switch");
    let mut node = Node::new(NodeKind::Splitter, "Parallel", 0., 0.);
    let selector = Target::Node(node.id, Param::Effect);
    node.controls
        .insert(Param::Effect, MODES[0].selector().unwrap() as f64);
    project.nodes.push(node.clone());
    let mut session = Session::new(project).unwrap();
    session.execute(Command::AddCurve(selector)).unwrap();
    session
        .execute(Command::SetPoint(
            selector,
            Time::new(1, 4),
            MODES[1].selector().unwrap() as f64,
        ))
        .unwrap();
    let mut split = Splitter::for_node(session.project(), &node, RATE);
    let mut pan = EffectUnit::new(Effect::AutoPan, RATE, 0);
    let mut params = sine(MODES[0]);
    params.extend(sine(MODES[1]));
    assert_eq!(split.latency(), 0);

    no_heap(|| {
        for i in 0..32_000 {
            let time = i as f32 / RATE as f32;
            let burst = if i % 3000 < 370 { 0.8 } else { 0. };
            let input = [burst * (time * 2345.).cos(), burst * (time * 3187.).sin()];
            let selected = if i < 6101 { MODES[0] } else { MODES[1] };
            let bypass = (7000..7100).contains(&i);
            let expected = pan.process(input, &params, bypass);
            let (a, b) = split.process(input, selected, &params, bypass);
            if i >= 6101 {
                assert_eq!(a, expected);
            }
            if bypass {
                assert_eq!((a, b), (input, [0.; 2]));
            }
            for channel in 0..2 {
                near(a[channel] + b[channel], input[channel]);
            }
        }
    });
}

#[test]
fn synced_divisions_follow_tempo_and_free_rate_matches_live_and_offline() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = audio_player_tests::song(dir.path());
    let mut fx = Node::new(NodeKind::Effect(Effect::Tremolo), "Tremolo", 0., 0.);
    let keys = Effect::Tremolo.rhythm_parameters().unwrap();
    fx.controls.insert(keys.depth, 100.);
    let rate = Target::Node(fx.id, keys.rate);
    assert_eq!(fx.sync[&keys.rate].parts(), (1, 4));
    project.connections[0].to = fx.id;
    project
        .connections
        .push(Connection::new(&fx, Port::Out, project.master(), 0));
    project.nodes.push(fx);
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::SetDivision(
            rate,
            Division::try_from([1, 8]).unwrap(),
        ))
        .unwrap();
    for (bpm, free, period) in [
        (120., false, 12_000),
        (240., false, 6_000),
        (120., true, 6_000),
        (240., true, 6_000),
    ] {
        session.execute(Command::SetTempo(bpm)).unwrap();
        if free {
            session.execute(Command::SetValue(rate, 8.)).unwrap();
        }
        let p = session.project();
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        assert_eq!(ui.update(p, &paths).unwrap(), Edit::Plan);
        ui.action(Action::Play);
        let trough = period * 3 / 4;
        let mut live = vec![[0.; 2]; trough + 67];
        for chunk in live.chunks_mut(71) {
            no_heap(|| audio.render(chunk));
        }
        assert!(live[trough - 55][0].abs() > 5e-7);
        near(live[trough][0], 0.);
        assert!(live[trough + 55][0].abs() > 5e-7);
        let mut offline = Offline::new(p, &paths, RATE, Time::ZERO, Time::ONE, 0.).unwrap();
        let mut output = vec![[0.; 2]; live.len()];
        for chunk in output.chunks_mut(193) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(live, output);
    }
}

#[test]
fn transport_restart_follows_the_loop_but_continuous_mode_spans_it() {
    use crate::render::{Plan, Player};

    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = audio_player_tests::song(dir.path());
    let keys = Effect::AutoPan.rhythm_parameters().unwrap();
    let mut fx = Node::new(NodeKind::Effect(Effect::AutoPan), "Auto Pan", 0., 0.);
    fx.controls.insert(keys.depth, 100.);
    fx.controls.insert(keys.phase, 25.);
    let fx_id = fx.id;
    project.connections[0].to = fx_id;
    project
        .connections
        .push(Connection::new(&fx, Port::Out, project.master(), 0));
    project.nodes.push(fx);
    let loop_end = 12_000;
    project.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 8),
    };

    let render_loop = |p: &Project, size: usize, latency: usize| {
        let mut player = Player::new(Plan::new(p, &paths, RATE, None).unwrap());
        player.play();
        let mut output = vec![[0.; 2]; loop_end * 2 + latency];
        for chunk in output.chunks_mut(size) {
            no_heap(|| player.render(chunk, &mut ()).unwrap());
        }
        let mut first = [[0.; 2]; 60];
        player.stop();
        player.play();
        player.render(&mut first, &mut ()).unwrap();
        assert_eq!(first, output[..60]);
        output
    };
    let restarted = render_loop(&project, 97, 0);
    assert_eq!(restarted[..loop_end], restarted[loop_end..]);
    let fx = project
        .nodes
        .iter_mut()
        .find(|node| node.id == fx_id)
        .unwrap();
    fx.controls.insert(keys.restart, 1.);
    let continuous = render_loop(&project, 431, 0);
    assert_eq!(continuous, render_loop(&project, 37, 0));
    assert_ne!(continuous[..loop_end], continuous[loop_end..]);
    assert_eq!(continuous[..loop_end], restarted[..loop_end]);

    // Feed the effect with the same signal down two parallel paths. One uses
    // Multiband Dynamics bypass to retain its actual technical latency.
    let mut delayed = Node::new(
        NodeKind::Effect(Effect::MultibandDynamics),
        "Delayed path",
        0.,
        0.,
    );
    delayed.controls.insert(Param::Bypass, 1.);
    let latency = EffectUnit::new(Effect::MultibandDynamics, RATE, 0).latency();
    let dry = project.connections[0].from;
    let direct = &mut project.connections[0];
    let half = 20. * 0.5_f64.log10();
    direct.controls.insert(Param::Send, half);
    let source = project.node(dry).unwrap();
    let fx = project.node(fx_id).unwrap();
    let into_delay = Connection::new(source, Port::Out, &delayed, 0);
    let mut delayed_to_fx = Connection::new(&delayed, Port::Out, fx, 0);
    delayed_to_fx.controls.insert(Param::Send, half);
    project.connections.extend([into_delay, delayed_to_fx]);
    project.nodes.push(delayed);
    let aligned_continuous = render_loop(&project, 59, latency);
    assert!(
        aligned_continuous[..latency]
            .iter()
            .all(|sample| *sample == [0.; 2])
    );
    assert_eq!(aligned_continuous[latency..], continuous);
    let fx = project
        .nodes
        .iter_mut()
        .find(|node| node.id == fx_id)
        .unwrap();
    fx.controls.insert(keys.restart, 0.);
    assert_eq!(render_loop(&project, 173, latency)[latency..], restarted);
}

#[test]
fn smoothing_removes_square_wave_edges_without_moving_peaks() {
    let keys = Effect::Tremolo.rhythm_parameters().unwrap();
    let mut hard = sine(Effect::Tremolo);
    hard.insert(keys.waveform, 2.);
    hard.insert(keys.smoothness, 0.);
    let mut smooth = hard.clone();
    smooth.insert(keys.smoothness, 50.);

    let render = |params: &Controls| {
        let mut unit = EffectUnit::new(Effect::Tremolo, RATE, 0);
        (0..24_000)
            .map(|_| unit.process([1.; 2], params, false)[0])
            .collect::<Vec<_>>()
    };
    let stepped = render(&hard);
    let rounded = render(&smooth);
    assert_eq!(stepped[6000], rounded[6000]);
    assert_eq!(stepped[18000], rounded[18000]);
    let max_jump = |values: &[f32]| {
        values
            .windows(2)
            .map(|v| (v[1] - v[0]).abs())
            .fold(0., f32::max)
    };
    assert_eq!(max_jump(&stepped), 1.);
    assert!(max_jump(&rounded) < 0.01);

    let mut saw = smooth;
    saw.insert(keys.waveform, 3.);
    saw.insert(keys.smoothness, 100.);
    let saw = render(&saw);
    near(saw[9_000], 1.);
    near(saw[15_000], 0.);
    assert!(max_jump(&saw) < 0.01);
}

#[test]
fn rate_automation_keeps_the_current_phase_and_changes_the_next_step() {
    let kind = Effect::Tremolo;
    let keys = kind.rhythm_parameters().unwrap();
    let mut params = sine(kind);
    let mut unit = EffectUnit::new(kind, RATE, 0);
    for _ in 0..3_000 {
        unit.process([1.; 2], &params, false);
    }
    params.insert(keys.rate, 4.);
    near(
        unit.process([1.; 2], &params, false)[0],
        0.5 + 0.5 * 0.5_f32.sqrt(),
    );
    for _ in 1..1_500 {
        unit.process([1.; 2], &params, false);
    }
    near(unit.process([1.; 2], &params, false)[0], 1.);
}

#[test]
fn live_tempo_edit_changes_synced_rate_at_the_current_phase() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = audio_player_tests::song(dir.path());
    let keys = Effect::Tremolo.rhythm_parameters().unwrap();
    let mut fx = Node::new(NodeKind::Effect(Effect::Tremolo), "Tempo edit", 0., 0.);
    fx.controls.insert(keys.depth, 100.);
    fx.sync
        .insert(keys.rate, Division::try_from([1, 8]).unwrap());
    project.connections[0].to = fx.id;
    project
        .connections
        .push(Connection::new(&fx, Port::Out, project.master(), 0));
    project.nodes.push(fx.clone());
    let copy_dry = |project: &Project| {
        let mut dry = project.clone();
        let bypass = dry.nodes.iter_mut().find(|node| node.id == fx.id).unwrap();
        bypass.controls.insert(Param::Bypass, 1.);
        dry
    };
    let (mut wet_ui, mut wet) = Controller::channel(RATE).unwrap();
    let (mut dry_ui, mut dry) = Controller::channel(RATE).unwrap();
    wet_ui.update(&project, &paths).unwrap();
    dry_ui.update(&copy_dry(&project), &paths).unwrap();
    wet_ui.action(Action::Play);
    dry_ui.action(Action::Play);
    let mut prefix = [[0.; 2]; 3000];
    wet.render(&mut prefix);
    dry.render(&mut prefix);

    let mut session = Session::new(project).unwrap();
    session.execute(Command::SetTempo(240.)).unwrap();
    let edited = session.project();
    assert_eq!(wet_ui.update(edited, &paths).unwrap(), Edit::Score);
    assert_eq!(
        dry_ui.update(&copy_dry(edited), &paths).unwrap(),
        Edit::Score
    );

    let mut wet_frames = [[0.; 2]; 3001];
    let mut dry_frames = [[0.; 2]; 3001];
    no_heap(|| {
        for chunk in wet_frames.chunks_mut(91) {
            wet.render(chunk);
        }
        for chunk in dry_frames.chunks_mut(317) {
            dry.render(chunk);
        }
    });
    for (i, factor) in [(0, 1.), (1500, 0.5), (3000, 0.)] {
        assert!(dry_frames[i][0].abs() > 0.001);
        for channel in 0..2 {
            near(wet_frames[i][channel], dry_frames[i][channel] * factor);
        }
    }
}
