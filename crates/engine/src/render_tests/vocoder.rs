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

fn assert_frames(actual: &[[f32; 2]], expected: &[[f32; 2]]) {
    assert_eq!(actual.len(), expected.len());
    if let Some((index, (got, want))) = actual
        .iter()
        .zip(expected)
        .enumerate()
        .find(|(_, (a, b))| a != b)
    {
        panic!("frame {index}: {got:?} != {want:?}");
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
    assert_frames(&wet, &render(&project, 128));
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
    assert_frames(&aligned[latency..], &wet[..wet.len() - latency]);

    #[cfg(feature = "registry-fixtures")]
    {
        let mut controlled = delayed.clone();
        let mut source = Node::new(
            NodeKind::ModulationFixture {
                audio: false,
                bipolar: false,
            },
            "Mix control",
            0.,
            0.,
        );
        source.controls.insert(Param::FixtureLevel, 1.);
        let target = Target::Node(id, Param::VocoderMix);
        let destination = controlled.node(id).unwrap();
        assert!(
            controlled
                .modulation_targets(id)
                .any(|param| param == target)
        );
        let route = Connection::modulation(&source, destination, target, -1.);
        controlled.nodes.push(source);
        controlled.connections.push(route);
        controlled.validate().unwrap();
        let modulated = render(&controlled, 109);
        let mut bypassed = delayed.clone();
        node_mut(&mut bypassed, id)
            .controls
            .insert(Param::Bypass, 1.);
        assert_frames(&modulated, &render(&bypassed, 111));
        assert_ne!(modulated[4000], aligned[4000]);
    }

    for p in [&mut project, &mut delayed] {
        node_mut(p, id).controls.insert(Param::Bypass, 1.);
        let dry_parallel = Connection::new(p.node(carrier).unwrap(), Port::Out, p.master(), 0);
        p.connections.push(dry_parallel);
    }
    let undelayed = render(&project, 41);
    let delayed = render(&delayed, 47);
    assert!(delayed[..latency].iter().all(|&frame| frame == [0.; 2]));
    assert_frames(&delayed[latency..], &undelayed[..undelayed.len() - latency]);
}

#[test]
fn vocoder_live_meter_and_dry_monitor_leave_the_recording_path_unchanged() {
    use crate::{
        AudioStatus, EffectListen,
        live::{Action, Controller},
        live_tests::no_heap,
    };

    let (mut project, oscillator, carrier) = reference();
    let source = Node::new(NodeKind::Instrument, "Modulator", 0., 0.);
    let effect = Effect::Vocoder;
    let vocoder = Node::new(NodeKind::Effect(effect), "Vocoder", 0., 0.);
    let (key, id) = (source.id, vocoder.id);
    let dry = project.connections.pop().unwrap();
    let parallel = dry.id;
    project.connections.extend([
        Connection::new(project.node(oscillator).unwrap(), Port::Out, &source, 0),
        Connection::new(project.node(carrier).unwrap(), Port::Out, &vocoder, 0),
        Connection::new(&source, Port::Out, &vocoder, 1),
        Connection::new(&vocoder, Port::Out, project.master(), 0),
        dry,
    ]);
    project.nodes.extend([source, vocoder]);
    let dir = tempfile::tempdir().unwrap();
    let paths = PatchPaths::from([
        (carrier, collected(&mut project, carrier, dir.path())),
        (key, collected(&mut project, key, dir.path())),
    ]);
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    control.update(&project, &paths).unwrap();
    control.action(Action::Play);
    let mut wet = [[0.; 2]; 4096];
    no_heap(|| callback.render(&mut wet));
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    let levels = status.vocoders[&id].bands();
    assert_eq!(levels.len(), 16);
    assert!(levels.iter().any(|&value| value > 0.03));
    assert!(levels[15] < levels.iter().copied().fold(0., f32::max) * 0.12);
    let tap = EffectListen {
        node: id,
        effect,
        band: None,
    };
    let mut dry_monitor = [[0.; 2]; 256];
    control.action(Action::ListenEffect(Some(tap)));
    no_heap(|| callback.render(&mut dry_monitor));
    let mut dry_project = project.clone();
    dry_project.connections.retain(|route| route.from != id);
    let (mut dry_control, mut dry_reference) = Controller::channel(48_000).unwrap();
    dry_control.update(&dry_project, &paths).unwrap();
    dry_control.action(Action::Play);
    dry_reference.render(&mut wet);
    let mut dry = [[0.; 2]; 256];
    dry_reference.render(&mut dry);
    assert!(dry.iter().any(|frame| frame[0].abs() > 0.001));
    assert_frames(&dry_monitor, &dry);
    control.action(Action::ListenEffect(None));
    let mut mixed = [[0.; 2]; 256];
    no_heap(|| callback.render(&mut mixed));
    let (mut reference, mut unmonitored) = Controller::channel(48_000).unwrap();
    reference.update(&project, &paths).unwrap();
    reference.action(Action::Play);
    unmonitored.render(&mut wet);
    let mut baseline = [[0.; 2]; 256];
    unmonitored.render(&mut baseline);
    assert!(
        dry_monitor
            .iter()
            .zip(baseline)
            .any(|(dry, wet)| (dry[0] - wet[0]).abs() > 0.001)
    );
    unmonitored.render(&mut baseline);
    assert_frames(&mixed, &baseline);

    for input in [0, 1] {
        let mut unplugged = project.clone();
        unplugged
            .connections
            .retain(|route| route.id != parallel && (route.to != id || route.input != input));
        control.update(&unplugged, &paths).unwrap();
        // A topology edit pauses the transport. Verify isolation after resuming.
        control.action(Action::Play);
        no_heap(|| callback.render(&mut mixed));
        control.poll(&mut status);
        assert!(status.playing);
        assert!(mixed.iter().all(|&frame| frame == [0.; 2]));
        control.update(&project, &paths).unwrap();
        control.action(Action::Play);
        no_heap(|| callback.render(&mut mixed));
    }
    node_mut(&mut project, id)
        .controls
        .insert(Param::Bypass, 1.);
    control.update(&project, &paths).unwrap();
    no_heap(|| callback.render(&mut mixed));
    control.poll(&mut status);
    assert!(!status.vocoders.contains_key(&id));
}
