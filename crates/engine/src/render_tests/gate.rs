use super::*;
use crate::{EffectListen, GateState, live_tests::no_heap, render::Player};

fn fixture(effect: Effect, split: bool) -> (Project, Id, Id, Id) {
    let (mut project, _, program) = reference();
    let mut gate = Node::new(
        if split {
            NodeKind::Splitter
        } else {
            NodeKind::Effect(effect)
        },
        effect.info().name,
        0.,
        0.,
    );
    let [threshold, _, range, attack, hold, release, ..] = effect.params() else {
        unreachable!("gate test settings");
    };
    gate.controls
        .extend([(*threshold, -20.), (*range, -30.), (*attack, 0.)]);
    for param in [attack, hold, release] {
        gate.sync.remove(param);
    }
    if split {
        gate.controls
            .insert(Param::Effect, effect.selector().unwrap() as f64);
    }
    let kick_osc = Node::new(NodeKind::Oscillator, "Kick pattern", 0., 0.);
    let kick = Node::new(NodeKind::Instrument, "Kick", 0., 0.);
    let mut hit = Pattern::new("One hit", Time::ONE);
    // 100 ms into the song, followed by a 10 ms note at 120 BPM.
    hit.notes
        .push(Note::new(60, Time::new(1, 20), Time::new(1, 200), 100));
    project
        .placements
        .push(Placement::new(kick_osc.id, &hit, Time::ZERO));
    project.patterns.push(hit);
    let mut upstream = Node::new(NodeKind::Effect(Effect::Compressor), "Delayed key", 0., 0.);
    upstream
        .controls
        .extend([(Param::Ratio, 1.), (Param::CompressorLookahead, 3.)]);
    let mut program_route = Connection::new(
        project.node(program).unwrap(),
        Port::Out,
        &gate,
        AudioInput::Program.index(),
    );
    program_route.controls.insert(Param::Send, -12.);
    let sidechain = Connection::new(&upstream, Port::Out, &gate, AudioInput::Sidechain.index());
    let output = if split { Port::A } else { Port::Out };
    project.connections.pop();
    project.connections.extend([
        Connection::new(&kick_osc, Port::Out, &kick, 0),
        Connection::new(&kick, Port::Out, &upstream, 0),
        Connection::new(&gate, output, project.master(), 0),
        program_route,
        sidechain.clone(),
    ]);
    let ids = (gate.id, sidechain.id, kick.id);
    project.nodes.extend([kick_osc, kick, upstream, gate]);
    (project, ids.0, ids.1, ids.2)
}

fn render(project: &Project, size: usize) -> Vec<[f32; 2]> {
    let mut player = Player::new(plan(project));
    player.play();
    let mut frames = vec![[0.; 2]; 16_000];
    for chunk in frames.chunks_mut(size) {
        no_heap(|| player.render(chunk, &mut ()).unwrap());
    }
    frames
}

#[test]
fn gate_aligns_external_detection_program_and_parallel_dry_without_key_leakage() {
    for effect in [Effect::Gate, Effect::DrumGate] {
        for split in [false, true] {
            let (mut project, id, key, kick) = fixture(effect, split);
            let dry = [amplitude(-12.), -0.5 * amplitude(-12.)];
            let closed = dry.map(|v| v * amplitude(-30.));
            let out = render(&project, 47);
            assert_eq!(out, render(&project, 512));
            assert_eq!(out[479], [0.; 2]);
            assert_eq!(out[480], closed);
            assert_eq!(out[5279], closed);
            assert_eq!(out[5280], dry);
            assert_eq!(out[15_999], closed);
            assert!(out.iter().all(|f| f[1] == -0.5 * f[0] && f[0] <= dry[0]));
            node_mut(&mut project, kick)
                .controls
                .insert(Param::Mute, 1.);
            assert_eq!(render(&project, 91)[5280], closed);
            node_mut(&mut project, kick)
                .controls
                .insert(Param::Mute, 0.);

            if split {
                let remainder =
                    Connection::new(project.node(id).unwrap(), Port::B, project.master(), 0);
                project.connections.push(remainder);
                let mut parallel = project
                    .connections
                    .iter()
                    .find(|c| c.to == id && c.input == AudioInput::Program.index())
                    .unwrap()
                    .clone();
                parallel.id = Id::new();
                parallel.to = project.master().id;
                project.connections.push(parallel);
                for (i, frame) in render(&project, 59).into_iter().enumerate() {
                    let expected = if i < 480 {
                        [0.; 2]
                    } else {
                        dry.map(|v| 2. * v)
                    };
                    assert!((frame[0] - expected[0]).abs() < 1e-7, "{i}");
                    assert!((frame[1] - expected[1]).abs() < 1e-7, "{i}");
                }
            }

            project.connections.retain(|route| route.id != key);
            let internal = render(&project, 128);
            let expected = dry.map(|v| if split { 2. * v } else { v });
            assert_eq!(
                internal[0], expected,
                "unplugging returns to the undelayed internal key"
            );
        }
    }
}

#[test]
fn gate_audition_offers_only_filtered_key_while_preserving_the_original_graph() {
    #[derive(Default)]
    struct Capture(Vec<[f32; 2]>);
    impl Observer for Capture {
        fn programme(&mut self, frames: &[[f32; 2]], _reduction: Option<&[f32]>) {
            self.0.extend_from_slice(frames);
        }
    }

    for split in [false, true] {
        let (mut project, id, _, _) = fixture(Effect::Gate, split);
        node_mut(&mut project, id)
            .controls
            .insert(Param::GateLowPass, 200.);
        let mut player = Player::new(plan(&project));
        player.play();
        player.listen_effect(Some(EffectListen {
            node: id,
            effect: Effect::Gate,
            band: None,
        }));
        let normal = render(&project, 128);
        let mut heard = [[0.; 2]; 6500];
        let mut actual = Capture::default();
        player.render(&mut heard, &mut actual).unwrap();
        assert_eq!(actual.0, normal[..heard.len()]);
        assert!(heard[..5280].iter().all(|frame| *frame == [0.; 2]));
        assert!(
            heard[5280][0] > 0. && heard[5280][0] < 0.05,
            "low-pass is audible"
        );
        assert!(heard[5600][0] > 0.99);
        assert!(heard[6200][0] < 0.01);
        player.listen_effect(None);
        let mut resumed = [[0.; 2]; 512];
        no_heap(|| player.render(&mut resumed, &mut ()).unwrap());
        assert_eq!(resumed, normal[heard.len()..][..resumed.len()]);
    }
}

#[test]
fn gate_live_meter_reports_state_and_clears_after_bypass_and_stop() {
    use crate::{
        AudioStatus,
        live::{Action, Controller},
    };
    let dir = tempfile::tempdir().unwrap();
    let (mut project, _, instrument) = reference();
    let paths = PatchPaths::from([(instrument, collected(&mut project, instrument, dir.path()))]);
    let mut gate = Node::new(NodeKind::Effect(Effect::Gate), "Gate", 0., 0.);
    gate.controls.insert(Param::GateThreshold, -30.);
    let id = gate.id;
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &gate, 0),
        Connection::new(&gate, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(gate);
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    control.update(&project, &paths).unwrap();
    control.action(Action::Play);
    let mut out = [[0.; 2]; 4096];
    no_heap(|| callback.render(&mut out));
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    assert_eq!(status.gates[&id].state, GateState::Open);
    assert_eq!(status.gates[&id].attenuation_db(), 0.);
    node_mut(&mut project, id)
        .controls
        .insert(Param::Bypass, 1.);
    control.update(&project, &paths).unwrap();
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(!status.gates.contains_key(&id));
    node_mut(&mut project, id)
        .controls
        .insert(Param::Bypass, 0.);
    control.update(&project, &paths).unwrap();
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert_eq!(status.gates[&id].state, GateState::Open);
    control.action(Action::Stop);
    callback.render(&mut out);
    control.poll(&mut status);
    assert!(!status.gates.contains_key(&id));
}

#[test]
fn gate_sync_hold_tempo_is_resolved_in_sample_frames_for_both_variants() {
    for rate in [44_100, 48_000] {
        for (tempo, expected_ms) in [(60., 62.5), (120., 31.25), (240., 15.625)] {
            for effect in [Effect::Gate, Effect::DrumGate] {
                let mut project = Project::new("Tempo gate");
                project.bpm = tempo;
                let [.., attack, _, _, _, _] = effect.params() else {
                    unreachable!("gate settings")
                };
                let mut node = Node::new(NodeKind::Effect(effect), "", 0., 0.);
                node.sync.remove(attack);
                node.controls.insert(*attack, 0.);
                project.nodes.push(node.clone());
                let lanes =
                    Parameters::node(&project, &node, Clock::new(&project, rate).unwrap()).unwrap();
                let mut processor = crate::dsp::EffectUnit::new(effect, rate, 0);
                let mut hold = 0;
                for i in 0..(rate as usize / 5) {
                    let key = if i < 16 { [0.2; 2] } else { [0.; 2] };
                    processor.process_keyed(
                        [0.3; 2],
                        Some(key),
                        lanes.effect_values(Window::running(i as u64, 0), 0),
                        false,
                    );
                    hold += usize::from(processor.gate().unwrap().state == GateState::Holding);
                }
                let expected_frames = (expected_ms * f64::from(rate) / 1000.).round() as usize;
                assert_eq!(hold, expected_frames, "{effect:?}, {tempo} BPM, {rate} Hz");
            }
        }
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn gate_modulation_affects_threshold_and_range_without_entering_the_audio_sum() {
    for effect in [Effect::Gate, Effect::DrumGate] {
        let (mut project, id, key, _) = fixture(effect, false);
        let [threshold, _, range, ..] = effect.params() else {
            unreachable!("gate test settings");
        };
        node_mut(&mut project, id).controls.insert(*threshold, -6.);
        project
            .connections
            .iter_mut()
            .find(|c| c.id == key)
            .unwrap()
            .controls
            .insert(Param::Send, -12.);
        let dry = [amplitude(-12.), -0.5 * amplitude(-12.)];
        assert_eq!(
            render(&project, 128)[5280],
            dry.map(|v| v * amplitude(-30.))
        );
        let mut source = Node::new(
            NodeKind::ModulationFixture {
                audio: false,
                bipolar: false,
            },
            "Control",
            0.,
            0.,
        );
        source.controls.insert(Param::FixtureLevel, 1.);
        let gate = project.node(id).unwrap();
        let routes = [
            Connection::modulation(&source, gate, Target::Node(id, *threshold), -0.5),
            Connection::modulation(&source, gate, Target::Node(id, *range), -0.2),
        ];
        project.connections.extend(routes);
        project.nodes.push(source);
        let modulated = render(&project, 128);
        assert_eq!(modulated, render(&project, 31));
        assert_eq!(modulated[5279], dry.map(|v| v * amplitude(-48.)));
        assert_eq!(modulated[5280], dry);
    }
}
