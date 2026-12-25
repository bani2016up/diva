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
