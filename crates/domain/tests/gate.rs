use diva_domain::*;

fn effect(id: &str) -> Effect {
    serde_json::from_value(serde_json::json!(id)).expect("registered Gate identity")
}

fn key(name: &str) -> Param {
    serde_json::from_value(serde_json::json!(name)).expect("registered Gate control")
}

#[test]
fn gate_variants_own_independent_controls_and_synced_durations() {
    let mut project = Project::new("Gate timing");
    project.bpm = 120.;
    let splitter = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let split = splitter.id;
    project.nodes.push(splitter);
    for (name, prefix, slot) in [("gate", "gate", 24), ("drum-gate", "drumGate", 25)] {
        let fx = effect(name);
        assert!(fx.uses_sidechain());
        assert_eq!(fx.selector(), Some(slot));
        assert_eq!(Effect::from_selector(slot), Some(fx));
        let node = Node::new(NodeKind::Effect(fx), fx.info().name, 0., 0.);
        for (suffix, division, milliseconds) in [
            ("Attack", [1, 128], 15.625),
            ("Hold", [1, 64], 31.25),
            ("Release", [1, 24], 2000. / 24.),
        ] {
            let param = key(&format!("{prefix}{suffix}"));
            assert!(fx.owns(Target::Node(node.id, param)));
            assert_eq!(node.sync[&param], Division::try_from(division).unwrap());
            let target = Target::Node(split, param);
            assert!(project.synced(target));
            assert!((project.value(target, Time::ZERO).unwrap() - milliseconds).abs() < 1e-10);
        }
        project.nodes.push(node);
    }
    let attack = Target::Node(split, key("gateAttack"));
    let drum_attack = Target::Node(split, key("drumGateAttack"));
    let threshold = Target::Node(split, key("gateThreshold"));
    let mut session = Session::new(project).unwrap();
    let snapshot = session.snapshot();
    session.execute(Command::SetValue(attack, 3.25)).unwrap();
    assert!(!session.project().synced(attack));
    assert!(session.project().synced(drum_attack));
    assert!(session.undo());
    assert_eq!(session.snapshot(), snapshot);
    session.execute(Command::SetTempo(60.)).unwrap();
    assert_eq!(session.project().value(attack, Time::ZERO), Some(31.25));
    session.execute(Command::AddCurve(threshold)).unwrap();
    session
        .execute(Command::SetPoint(threshold, Time::ONE, -20.))
        .unwrap();
    let curve = session.project().curve(threshold).unwrap();
    assert!(!curve.stepped());
    let saved: Project =
        serde_json::from_slice(&serde_json::to_vec(session.project()).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(&saved, session.project());
}

#[test]
fn gate_program_and_sidechain_keep_independent_routes_through_undo_and_reopen() {
    for name in ["gate", "drum-gate"] {
        let mut project = Project::new("Isolation");
        let program = Node::new(NodeKind::AudioPlayer, "Program", 0., 0.);
        let key = Node::new(NodeKind::AudioPlayer, "Kick", 0., 0.);
        let gate = Node::new(NodeKind::Effect(effect(name)), "Gate", 0., 0.);
        let routes = [
            Connection::new(&program, Port::Out, &gate, AudioInput::Program.index()),
            Connection::new(&key, Port::Out, &gate, AudioInput::Sidechain.index()),
        ];
        let gate_id = gate.id;
        project.nodes.extend([program, key, gate]);
        let mut session = Session::new(project).unwrap();
        for route in &routes {
            session.execute(Command::Connect(route.clone())).unwrap();
        }
        let send = Target::Connection(routes[1].id, Param::Send);
        session.execute(Command::SetValue(send, -9.)).unwrap();
        assert!(session.undo());
        assert_eq!(session.project().value(send, Time::ZERO), Some(0.));
        assert!(session.redo());
        let saved: Project =
            serde_json::from_slice(&serde_json::to_vec(session.project()).unwrap()).unwrap();
        saved.validate().unwrap();
        assert_eq!(&saved, session.project());
        let gate = saved.node(gate_id).unwrap();
        assert_eq!(gate.audio_input(0), Some(AudioInput::Program));
        assert_eq!(gate.audio_input(1), Some(AudioInput::Sidechain));
        assert_eq!(gate.audio_input(2), None);
    }
}

#[test]
fn gate_registration_preserves_existing_splitter_selections_and_stored_times() {
    let mut node = Node::new(NodeKind::Splitter, "Previously saved Splitter", 0., 0.);
    let id = node.id;
    let selector = Effect::Compressor.selector().unwrap() as f64;
    node.controls.insert(Param::Effect, selector);
    node.controls.insert(Param::CompressorAttack, 2.75);
    node.sync.remove(&Param::CompressorAttack);
    let mut old = serde_json::to_value(node).unwrap();
    for effect in [effect("gate"), effect("drum-gate")] {
        for param in effect.params() {
            let key = serde_json::to_value(param).unwrap();
            let key = key.as_str().unwrap();
            old["controls"].as_object_mut().unwrap().remove(key);
            old["sync"].as_object_mut().unwrap().remove(key);
        }
    }
    let mut project = Project::new("Older Splitter");
    project.nodes.push(serde_json::from_value(old).unwrap());
    project.validate().unwrap();
    assert_eq!(
        project.value(Target::Node(id, Param::Effect), Time::ZERO),
        Some(selector)
    );
    assert_eq!(
        project.value(Target::Node(id, Param::CompressorAttack), Time::ZERO),
        Some(2.75)
    );
}
