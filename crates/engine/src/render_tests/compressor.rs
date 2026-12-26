use super::*;

fn fixture(kind: NodeKind) -> (Project, Id, Id, Id) {
    let (mut project, oscillator, bass) = reference();
    let kick = Node::new(NodeKind::Instrument, "Kick", 0., 0.);
    let mut fx = Node::new(kind, "Compressor", 0., 0.);
    if kind == NodeKind::Splitter {
        fx.controls.insert(Param::Effect, 3.);
    }
    let mut program = Connection::new(project.node(bass).unwrap(), Port::Out, &fx, 0);
    program.controls.insert(Param::Send, -12.);
    let sidechain = Connection::new(&kick, Port::Out, &fx, 1);
    let port = if kind == NodeKind::Splitter {
        Port::A
    } else {
        Port::Out
    };
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(oscillator).unwrap(), Port::Out, &kick, 0),
        program,
        Connection::new(&fx, port, project.master(), 0),
        sidechain.clone(),
    ]);
    let ids = (fx.id, kick.id, sidechain.id);
    project.nodes.extend([fx, kick]);
    (project, ids.0, ids.1, ids.2)
}

fn render(project: &Project, size: usize) -> Vec<[f32; 2]> {
    let mut engine = plan(project);
    let mut frames = vec![[0.; 2]; 12_000];
    for (block, chunk) in frames.chunks_mut(size).enumerate() {
        engine
            .process(Window::running((block * size) as u64, 0), chunk, &mut ())
            .unwrap();
    }
    frames
}

#[test]
fn keyed_compressor_keeps_the_trigger_inaudible_and_distinguishes_silence_from_unplugging() {
    for kind in [NodeKind::Effect(Effect::Compressor), NodeKind::Splitter] {
        let (mut project, fx, kick, cable) = fixture(kind);
        let expected = [amplitude(-12.), -0.5 * amplitude(-12.)];
        let ducked = render(&project, 128);
        assert_eq!(ducked, render(&project, 31));
        assert!(ducked[11_999][0] < expected[0] * 0.4);
        assert_eq!(ducked[11_999][1], -0.5 * ducked[11_999][0]);
        node_mut(&mut project, kick)
            .controls
            .insert(Param::Mute, 1.);
        assert_eq!(render(&project, 128)[11_999], expected);
        project.connections.retain(|route| route.id != cable);
        let internal = render(&project, 128);
        assert!(internal[11_999][0] < expected[0]);
        assert!(internal[11_999][0] > ducked[11_999][0]);
        node_mut(&mut project, fx)
            .controls
            .insert(Param::Bypass, 1.);
        assert_eq!(render(&project, 128)[11_999], expected);
    }
}

#[test]
fn lookahead_aligns_the_parallel_branch_and_splitter_reconstructs_program() {
    let (mut project, fx, _, _) = fixture(NodeKind::Splitter);
    let lookahead: Param = serde_json::from_str("\"compressorLookahead\"").unwrap();
    node_mut(&mut project, fx).controls.insert(lookahead, 3.);
    let output_b = Connection::new(project.node(fx).unwrap(), Port::B, project.master(), 0);
    project.connections.push(output_b);
    let output = render(&project, 47);
    let expected = [amplitude(-12.), -0.5 * amplitude(-12.)];
    let latency = 480;
    assert!(output[..latency].iter().all(|&frame| frame == [0.; 2]));
    for frame in &output[latency..] {
        for (i, sample) in frame.iter().enumerate() {
            assert!((*sample - expected[i]).abs() < 1e-7);
        }
    }
    let input = project
        .connections
        .iter()
        .find(|c| c.to == fx && c.input == 0)
        .unwrap();
    let mut dry = Connection::new(
        project.node(input.from).unwrap(),
        Port::Out,
        project.master(),
        0,
    );
    dry.controls.clone_from(&input.controls);
    project.connections.push(dry);
    for (sum, wet) in render(&project, 53).iter().zip(output) {
        for (s, w) in sum.iter().zip(wet) {
            assert!((*s - 2. * w).abs() < 1e-7);
        }
    }
}

#[test]
fn stopped_audition_keeps_a_sidechain_only_instrument_silent_at_the_master() {
    use crate::render::Player;
    let (mut project, fx, _, _) = fixture(NodeKind::Effect(Effect::Compressor));
    let program = project
        .connections
        .iter()
        .find(|c| c.to == fx && c.input == 0)
        .unwrap()
        .id;
    project.connections.retain(|c| c.id != program);
    node_mut(&mut project, fx)
        .controls
        .insert(Param::CompressorLookahead, 3.);
    let source = project
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Oscillator)
        .unwrap()
        .id;
    let mut player = Player::new(plan(&project));
    player.audition(source, 60, 127);
    let mut audio = [[f32::NAN; 2]; 2048];
    let mut probe = Probe::default();
    player.render(&mut audio, &mut probe).unwrap();
    assert!(probe.voices.values().any(|count| *count > 0));
    assert!(audio.iter().all(|&sample| sample == [0.; 2]));
}

#[test]
fn live_status_reports_compression_before_makeup_and_clears_on_bypass() {
    use crate::{
        AudioStatus,
        live::{Action, Controller},
        live_tests::no_heap,
    };
    let (mut project, _, instrument) = reference();
    let dir = tempfile::tempdir().unwrap();
    let paths = PatchPaths::from([(instrument, collected(&mut project, instrument, dir.path()))]);
    let mut fx = Node::new(NodeKind::Effect(Effect::Compressor), "Compressor", 0., 0.);
    fx.controls.extend([
        (Param::CompressorMakeup, 12.),
        (Param::CompressorMix, 0.),
        (Param::Threshold, -36.),
    ]);
    let id = fx.id;
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(fx);
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    control.update(&project, &paths).unwrap();
    control.action(Action::Play);
    let mut out = [[0.; 2]; 4096];
    no_heap(|| callback.render(&mut out));
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    let reduction = status.compressor_reduction[&id];
    assert!(reduction > 4., "measured reduction {reduction} dB");
    node_mut(&mut project, id)
        .controls
        .insert(Param::Bypass, 1.);
    control.update(&project, &paths).unwrap();
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(!status.compressor_reduction.contains_key(&id));
}

#[test]
fn live_keyed_compressor_matches_the_wav_renderer_after_alignment() {
    use crate::{audio_player_tests::song, render::Player};
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    project.loop_range.enabled = false;
    let program = project
        .nodes
        .iter()
        .find(|node| node.kind == NodeKind::AudioPlayer)
        .unwrap();
    let mut trigger = Node::new(NodeKind::AudioPlayer, "Key", 0., 0.);
    let recording = program.recordings[1];
    trigger.recordings.push(recording);
    let mut fx = Node::new(NodeKind::Effect(Effect::Compressor), "Compressor", 0., 0.);
    fx.controls.insert(Param::Threshold, -24.);
    fx.controls.insert(Param::CompressorLookahead, 3.);
    project.connections.pop();
    project.connections.extend([
        Connection::new(program, Port::Out, &fx, 0),
        Connection::new(&trigger, Port::Out, &fx, 1),
        Connection::new(&fx, Port::Out, project.master(), 0),
    ]);
    project.audio_placements.push(AudioPlacement::new(
        trigger.id,
        recording,
        Time::new(1, 16),
        Time::new(1, 8),
    ));
    project.nodes.extend([fx, trigger]);
    let mut offline =
        Offline::new(&project, &paths, 48_000, Time::ZERO, Time::new(1, 2), 0.).unwrap();
    let mut wave = vec![[0.; 2]; offline.frames() as usize];
    for block in wave.chunks_mut(511) {
        assert_eq!(offline.read(block).unwrap(), block.len());
    }
    let latency = 480;
    for size in [31, 128, 509] {
        let mut player = Player::new(Plan::new(&project, &paths, 48_000, None).unwrap());
        player.play();
        let mut actual = vec![[f32::NAN; 2]; latency + wave.len()];
        for block in actual.chunks_mut(size) {
            player.render(block, &mut ()).unwrap();
        }
        assert!(actual[..latency].iter().all(|&frame| frame == [0.; 2]));
        for (frame, (live, offline)) in actual[latency..].iter().zip(&wave).enumerate() {
            assert_eq!(live, offline, "block size {size}, frame {frame}");
        }
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn modulation_and_audio_sidechain_use_independent_aligned_inputs() {
    let (mut project, fx, _, key_cable) = fixture(NodeKind::Effect(Effect::Compressor));
    let target = Target::Node(fx, Param::CompressorMix);
    let send_target = Target::Connection(key_cable, Param::Send);
    let delay = Node::new(
        NodeKind::Effect(Effect::Hollow),
        "Eleven-frame path",
        0.,
        0.,
    );
    let program = project
        .connections
        .iter()
        .position(|c| c.to == fx && c.input == 0)
        .unwrap();
    let original = &project.connections[program];
    let into_delay = Connection::new(
        project.node(original.from).unwrap(),
        original.port,
        &delay,
        0,
    );
    let mut aligned = Connection::new(&delay, Port::Out, project.node(fx).unwrap(), 0);
    aligned
        .controls
        .insert(Param::Send, original.controls[&Param::Send]);
    project.connections[program] = aligned;
    project.connections.push(into_delay);
    project.nodes.push(delay);
    node_mut(&mut project, fx)
        .controls
        .insert(Param::CompressorMix, 0.);
    let dry = render(&project, 128);
    let mut control = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: false,
        },
        "Control",
        0.,
        0.,
    );
    control.controls.insert(Param::FixtureLevel, 1.);
    let destination = project.node(fx).unwrap();
    let routes = [
        Connection::modulation(&control, destination, target, 0.5),
        Connection::modulation(&control, destination, send_target, -0.125),
    ];
    let mut modulated = project.clone();
    modulated.connections.extend(routes);
    modulated.nodes.push(control);
    let mut state = Session::new(project).unwrap();
    state
        .execute(Command::Compound(vec![
            Command::SetValue(target, 50.),
            Command::SetValue(send_target, -7.5),
        ]))
        .unwrap();
    let expected = render(state.project(), 128);
    assert_ne!(expected[11_999], dry[11_999]);
    for (frame, (actual, expected)) in render(&modulated, 37).iter().zip(&expected).enumerate() {
        assert_eq!(actual, expected, "frame {frame}");
    }
}
