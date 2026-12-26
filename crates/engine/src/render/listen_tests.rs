use super::{EffectListen, Monitor, Parameters, Window};
use crate::{clock::Clock, dsp::EffectValues};
use diva_domain::*;

#[test]
fn effect_listen_resolves_a_stable_band_after_reordering_and_ignores_missing_targets() {
    let p = Project::new("Monitor");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    node.bands.extend([EqBand::default(), EqBand::default()]);
    let band = node.bands[0].id;
    let mut monitor = Monitor::new(0, 0);
    monitor.select(Some(EffectListen {
        node: node.id,
        effect: Effect::Eq,
        band: Some(band),
    }));
    for expected in [Some(0), Some(1), None] {
        let lanes = Parameters::node(&p, &node, Clock::new(&p, 48000).unwrap()).unwrap();
        let tap = monitor.tap(node.id, &lanes, 0);
        let frame = lanes.effect_values(Window::running(0, 0), 0);
        let values = frame.with_monitor(tap, Effect::Eq, 0);
        assert!(!values.listening_to_band(None));
        for index in 0..2 {
            assert_eq!(
                values.listening_to_band(Some(index)),
                expected == Some(index)
            );
            assert!(
                !frame
                    .with_monitor(tap, Effect::Delay, 0)
                    .listening_to_band(Some(index))
            );
        }
        let other = monitor.tap(Id::new(), &lanes, 0);
        assert!(
            !frame
                .with_monitor(other, Effect::Eq, 0)
                .listening_to_band(expected)
        );
        node.bands.reverse();
        if expected == Some(1) {
            node.bands.remove(0);
        }
    }
}

#[cfg(feature = "registry-fixtures")]
mod registry_fixture {
    use super::*;
    use crate::{
        Offline,
        audio_player_tests::song,
        live::{Action, Controller},
        live_tests::no_heap,
        render::{Observer, Player},
        render_tests::plan,
    };
    use tempfile::tempdir;

    // Jet offers its isolated dry input in reversed channel order.
    fn route(p: &mut Project, source: Id, kind: NodeKind) -> EffectListen {
        p.connections.retain(|c| c.from != source);
        let mut node = Node::new(kind, "Jet", 0., 0.);
        if kind == NodeKind::Splitter {
            node.controls
                .insert(Param::Effect, Effect::Jet.selector().unwrap() as f64);
        }
        let mut delay = Node::new(NodeKind::Effect(Effect::Hollow), "Latency", 0., 0.);
        delay.controls.insert(Param::HollowDepth, 0.);
        let master = p.master().id;
        crate::fixtures::node_mut(p, master)
            .controls
            .insert(Param::Volume, -6.);
        p.connections.push(Connection::new(
            p.node(source).unwrap(),
            Port::Out,
            &node,
            0,
        ));
        if kind == NodeKind::Splitter {
            for port in [Port::A, Port::B] {
                p.connections.push(Connection::new(&node, port, &delay, 0));
            }
        } else {
            p.connections
                .push(Connection::new(&node, Port::Out, &delay, 0));
        }
        p.connections
            .push(Connection::new(&delay, Port::Out, p.master(), 0));
        let target = EffectListen {
            node: node.id,
            effect: Effect::Jet,
            band: None,
        };
        p.nodes.extend([node, delay]);
        target
    }

    #[derive(Default)]
    struct Capture {
        master: Vec<[f32; 2]>,
        programme: Vec<[f32; 2]>,
    }
    impl Observer for Capture {
        fn master(&mut self, frames: &[[f32; 2]]) {
            self.master.extend_from_slice(frames);
        }
        fn programme(&mut self, frames: &[[f32; 2]], _: Option<&[f32]>) {
            self.programme.extend_from_slice(frames);
        }
    }

    #[test]
    fn effect_listen_preserves_master_programme_parallel_history_and_latency() {
        for kind in [NodeKind::Effect(Effect::Jet), NodeKind::Splitter] {
            let (mut p, _, instrument) = crate::fixtures::reference();
            let target = route(&mut p, instrument, kind);
            let mut reference = Player::new(plan(&p));
            let mut player = Player::new(plan(&p));
            let mut observer = Capture::default();
            let mut normal = [[0.; 2]; 321];
            let mut heard = normal;
            reference.play();
            player.play();
            player.listen_effect(Some(target));
            reference.render(&mut normal, &mut ()).unwrap();
            player.render(&mut heard, &mut observer).unwrap();
            assert_eq!(observer.master, normal);
            assert_eq!(observer.programme, normal);
            assert_eq!(heard[..11], [[0.; 2]; 11]);
            assert_eq!(
                heard[11..],
                [[-0.5, 1.].map(|v| v * crate::dsp::amplitude(-6.)); 310]
            );
            player.listen_effect(None);
            no_heap(|| player.render(&mut heard, &mut ()).unwrap());
            reference.render(&mut normal, &mut ()).unwrap();
            assert_eq!(heard, normal, "release must recover the uninterrupted mix");
        }
    }

    #[test]
    fn effect_listen_bypasses_limiting_but_keeps_master_volume_aligned() {
        let (mut p, _, instrument) = crate::fixtures::reference();
        let target = route(&mut p, instrument, NodeKind::Splitter);
        let master = p.master().id;
        crate::fixtures::node_mut(&mut p, master).controls.extend([
            (Param::Limiter, 1.),
            (Param::LimiterDrive, 20.),
            (Param::LimiterCeiling, -10.),
        ]);
        let mut modulator = Node::new(
            NodeKind::ModulationFixture {
                audio: false,
                bipolar: false,
            },
            "Control",
            0.,
            0.,
        );
        modulator.controls.insert(Param::FixtureLevel, 0.5);
        let master_node = p.master();
        let routes = [Param::Volume, Param::LimiterCeiling].map(|key| {
            Connection::modulation(
                &modulator,
                master_node,
                Target::Node(master, key),
                if key == Param::Volume { 0.25 } else { -0.25 },
            )
        });
        p.connections.extend(routes);
        p.nodes.push(modulator);
        let jump = Time::new(1, 320);
        crate::fixtures::automation(
            &mut p,
            Target::Node(master, Param::Volume),
            &[(Time::ZERO, -6.), (jump, -6.), (jump, -12.)],
        );
        let latency = 11 + 240;
        let mut reference = Player::new(plan(&p));
        let mut player = Player::new(plan(&p));
        let mut observer = Capture::default();
        let mut normal = [[0.; 2]; 640];
        let mut heard = normal;
        reference.play();
        player.play();
        player.listen_effect(Some(target));
        reference.render(&mut normal, &mut ()).unwrap();
        player.render(&mut heard, &mut observer).unwrap();
        assert_eq!(observer.master, normal);
        assert_eq!(observer.programme, normal[latency..]);
        let ceiling = crate::dsp::amplitude(Param::LimiterCeiling.spec().modulated(-10., -0.125));
        assert!(normal.iter().flatten().all(|v| v.abs() <= ceiling));
        assert_eq!(heard[..latency], [[0.; 2]; 251]);
        for (i, &frame) in heard[latency..].iter().enumerate() {
            let base = if i < 300 { -6. } else { -12. };
            let gain = crate::dsp::amplitude(Param::Volume.spec().modulated(base, 0.125));
            assert_eq!(frame, [-0.5 * gain, gain], "tap frame {i}");
        }
        player.listen_effect(None);
        no_heap(|| player.render(&mut heard, &mut ()).unwrap());
        reference.render(&mut normal, &mut ()).unwrap();
        assert_eq!(heard, normal);
    }

    #[test]
    fn effect_listen_never_enters_offline_audio_and_clears_on_stop() {
        let dir = tempdir().unwrap();
        let (mut p, paths) = song(dir.path());
        let source = p.connections[0].from;
        let target = route(&mut p, source, NodeKind::Splitter);
        let (mut ui, mut callback) = Controller::channel(48000).unwrap();
        ui.update(&p, &paths).unwrap();
        ui.action(Action::Play);
        ui.action(Action::ListenEffect(Some(target)));
        let mut heard = [[0.; 2]; 268];
        no_heap(|| callback.render(&mut heard));
        let mut offline = Offline::new(&p, &paths, 48000, Time::ZERO, Time::ONE, 0.).unwrap();
        let mut original = [[0.; 2]; 257];
        assert_eq!(offline.read(&mut original).unwrap(), 257);
        assert!(original[0][0] > 0.);
        for (frame, dry) in heard[11..].iter().zip(original) {
            assert_eq!(*frame, [dry[1], dry[0]]);
        }
        ui.action(Action::Stop);
        ui.action(Action::Play);
        no_heap(|| callback.render(&mut heard));
        assert_eq!(heard[11..], original);
    }
}

#[test]
fn monitor_storage_follows_reachable_live_processors() {
    use super::{PatchPaths, Plan, Player};

    let mut project = Project::new("Monitor reachability");
    let utility = Node::new(NodeKind::Effect(Effect::Utility), "Utility", 0., 0.);
    project.nodes.push(utility.clone());
    let paths = PatchPaths::new();
    let live_without_target = Plan::new(&project, &paths, 48_000, None).unwrap();
    assert!(live_without_target.monitor.is_none());
    Player::new(live_without_target).stop();

    project
        .connections
        .push(Connection::new(&utility, Port::Out, project.master(), 0));
    let live = Plan::new(&project, &paths, 48_000, None).unwrap();
    assert!(live.monitor.is_some());
    let offline = Plan::new(&project, &paths, 48_000, Some((Time::ZERO, Time::ONE))).unwrap();
    assert!(offline.monitor.is_none());
}
