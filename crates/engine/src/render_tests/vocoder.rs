use super::*;

struct Voice {
    frame: u32,
    carrier: bool,
    active: bool,
}

impl Instrument for Voice {
    fn layout(&self) -> Layout {
        Layout::Stereo
    }

    fn note_on(&mut self, _: u8, _: u8, _: f32, _: f32) {
        self.active = true;
    }

    fn note_off(&mut self, _: u8) {
        self.active = false;
    }

    fn active_voices(&self) -> u32 {
        u32::from(self.active)
    }

    fn reset(&mut self) {
        self.frame = 0;
        self.active = false;
    }

    fn render(&mut self, output: &mut [[f32; 2]]) {
        for frame in output {
            let phase = self.frame as f32 * std::f32::consts::TAU / 48_000.;
            *frame = if self.active {
                if self.carrier {
                    [0.2 * ((phase * 440.).sin() + (phase * 880.).sin()), 0.]
                } else {
                    [0., 0.5 * (phase * 440.).sin()]
                }
            } else {
                [0.; 2]
            };
            self.frame += 1;
        }
    }
}

#[test]
fn vocoder_keeps_roles_distinct_and_aligns_both_at_the_graph_boundary() {
    let (mut project, oscillator, carrier) = reference();
    let modulator = Node::new(NodeKind::Instrument, "Modulator", 0., 0.);
    let effect = serde_json::from_str("\"vocoder\"").unwrap();
    let vocoder = Node::new(NodeKind::Effect(effect), "Vocoder", 0., 0.);
    let mut lookahead = Node::new(NodeKind::Effect(Effect::Compressor), "Lookahead", 0., 0.);
    lookahead
        .controls
        .extend([(Param::CompressorLookahead, 3.), (Param::Bypass, 1.)]);
    let route = Connection::new(&modulator, Port::Out, &vocoder, 1);
    let carrier_route = Connection::new(project.node(carrier).unwrap(), Port::Out, &vocoder, 0);
    project.connections.pop().unwrap();
    project.connections.extend([
        Connection::new(project.node(oscillator).unwrap(), Port::Out, &modulator, 0),
        carrier_route.clone(),
        route.clone(),
        Connection::new(&vocoder, Port::Out, project.master(), 0),
    ]);
    let render = |project: &Project, size: usize| {
        let mut plan = Plan::with_factory(project, 48_000, None, |node| {
            Ok(Some(Box::new(Voice {
                frame: 0,
                carrier: node.id == carrier,
                active: false,
            })))
        })
        .unwrap();
        let mut frames = vec![[0.; 2]; 12_000];
        for (block, samples) in frames.chunks_mut(size).enumerate() {
            plan.process(Window::running((block * size) as u64, 0), samples, &mut ())
                .unwrap();
        }
        frames
    };
    let id = vocoder.id;
    let modulator_id = modulator.id;
    project.nodes.extend([modulator, vocoder]);
    let wet = render(&project, 83);
    assert_eq!(wet, render(&project, 128));
    assert!(wet.iter().any(|frame| frame[0].abs() > 0.03));
    assert!(wet.iter().all(|frame| frame[1] == 0.));

    let mut swapped = project.clone();
    for cable in swapped.connections.iter_mut().filter(|c| c.to == id) {
        cable.input = 1 - cable.input;
    }
    let swapped = render(&swapped, 61);
    assert!(swapped.iter().any(|frame| frame[1].abs() > 0.03));
    assert!(swapped.iter().all(|frame| frame[0] == 0.));
    for disconnected in [carrier_route.id, route.id] {
        let mut missing = project.clone();
        missing.connections.retain(|cable| cable.id != disconnected);
        assert!(render(&missing, 53).iter().all(|&frame| frame == [0.; 2]));
    }

    let add_latency = |project: &mut Project| {
        let mut delayed = route.clone();
        delayed.from = lookahead.id;
        delayed.controls =
            Connection::new(&lookahead, Port::Out, project.node(id).unwrap(), 1).controls;
        let source = project.node(modulator_id).unwrap();
        let incoming = Connection::new(source, Port::Out, &lookahead, 0);
        project.connections.retain(|cable| cable.id != route.id);
        project.connections.extend([incoming, delayed]);
        project.nodes.push(lookahead.clone());
    };
    let mut delayed = project.clone();
    add_latency(&mut delayed);
    let aligned = render(&delayed, 99);
    let latency = 480;
    assert!(aligned[..latency].iter().all(|&frame| frame == [0.; 2]));
    assert_eq!(&aligned[latency..], &wet[..wet.len() - latency]);

    for p in [&mut project, &mut delayed] {
        node_mut(p, id).controls.insert(Param::Bypass, 1.);
        let dry_parallel = Connection::new(p.node(carrier).unwrap(), Port::Out, p.master(), 0);
        p.connections.push(dry_parallel);
    }
    let undelayed = render(&project, 41);
    let delayed = render(&delayed, 47);
    assert!(delayed[..latency].iter().all(|&frame| frame == [0.; 2]));
    assert_eq!(&delayed[latency..], &undelayed[..undelayed.len() - latency]);
}
