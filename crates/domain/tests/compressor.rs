use diva_domain::*;

fn key(name: &str) -> Param {
    serde_json::from_value(serde_json::json!(name)).expect("registered Compressor control")
}

#[test]
fn new_and_legacy_compressor_and_splitter_timings_are_distinct() {
    for kind in [NodeKind::Effect(Effect::Compressor), NodeKind::Splitter] {
        let mut original = Project::new("Dynamics");
        let mut compressor = Node::new(kind, "Compressor", 0., 0.);
        compressor.controls.insert(Param::Threshold, -21.);
        if kind == NodeKind::Splitter {
            compressor.controls.insert(Param::Effect, 3.);
        }
        let id = compressor.id;
        original.nodes.push(compressor);
        let mut data = serde_json::to_value(&original).unwrap();
        for (name, value) in [
            ("compressorAttack", 2.),
            ("compressorRelease", 80.),
            ("compressorKnee", 0.),
            ("compressorResponse", 0.),
            ("compressorMakeup", 0.),
            ("compressorMix", 100.),
            ("sidechainHighPass", 0.),
            ("compressorLookahead", 0.),
        ] {
            assert_eq!(data["nodes"][1]["controls"][name], value, "{name}");
            data["nodes"][1]["controls"]
                .as_object_mut()
                .unwrap()
                .remove(name);
            if let Some(sync) = data["nodes"][1]["sync"].as_object_mut() {
                sync.remove(name);
            }
        }
        let legacy: Project = serde_json::from_value(data.clone()).unwrap();
        legacy.validate().unwrap();
        for (name, fraction, ms) in [
            ("compressorAttack", 1. / 128., 2.),
            ("compressorRelease", 1. / 24., 80.),
        ] {
            let target = Target::Node(id, key(name));
            assert!(original.synced(target));
            assert_eq!(
                original.base_division(target).map(Division::fraction),
                Some(fraction)
            );
            assert_eq!(
                original.value(target, Time::ZERO),
                target.param().physical(fraction, true, original.bpm)
            );
            assert!(!legacy.synced(target));
            assert_eq!(legacy.value(target, Time::ZERO), Some(ms));
        }
        assert_eq!(
            legacy.value(Target::Node(id, Param::Threshold), Time::ZERO),
            Some(-21.)
        );
        data["nodes"][1]["controls"]
            .as_object_mut()
            .unwrap()
            .remove("ratio");
        assert!(
            serde_json::from_value::<Project>(data)
                .unwrap()
                .validate()
                .is_err()
        );
    }
}

#[test]
fn sidechain_edges_validate_round_trip_and_keep_independent_send_gain() {
    for kind in [NodeKind::Effect(Effect::Compressor), NodeKind::Splitter] {
        let mut project = Project::new("Ducking");
        let source = Node::new(NodeKind::AudioPlayer, "Bass", 0., 0.);
        let key = Node::new(NodeKind::AudioPlayer, "Kick", 0., 0.);
        let compressor = Node::new(kind, "Compressor", 0., 0.);
        let audio = Connection::new(&source, Port::Out, &compressor, 0);
        let sidechain = Connection::new(&key, Port::Out, &compressor, 1);
        let target = Target::Connection(sidechain.id, Param::Send);
        project.nodes.extend([source, key, compressor]);
        let mut session = Session::new(project).unwrap();
        session.execute(Command::Connect(audio)).unwrap();
        session
            .execute(Command::Connect(sidechain.clone()))
            .unwrap();
        session.execute(Command::SetValue(target, -8.)).unwrap();
        let after = session.snapshot();
        assert!(session.undo());
        assert_eq!(session.project().value(target, Time::ZERO), Some(0.));
        assert!(session.redo());
        assert_eq!(session.snapshot(), after);
        let restored: Project =
            serde_json::from_slice(&serde_json::to_vec(after.as_ref()).unwrap()).unwrap();
        assert_eq!(restored, *after);
        restored.validate().unwrap();
        let mut invalid = restored.clone();
        invalid.connections.last_mut().unwrap().input = 2;
        assert!(invalid.validate().is_err());
        let mut invalid = restored;
        invalid.connections.last_mut().unwrap().to = invalid.master().id;
        assert!(invalid.validate().is_err());
    }
}

#[test]
fn continuous_compressor_controls_are_visible_to_modulation_in_both_editors() {
    for kind in [NodeKind::Effect(Effect::Compressor), NodeKind::Splitter] {
        let mut project = Project::new("Modulated dynamics");
        let node = Node::new(kind, "Compressor", 0., 0.);
        let id = node.id;
        project.nodes.push(node);
        let targets: Vec<_> = project.modulation_targets(id).collect();
        for param in [
            Param::Threshold,
            Param::Ratio,
            Param::CompressorAttack,
            Param::CompressorRelease,
            Param::CompressorKnee,
            Param::CompressorMakeup,
            Param::CompressorMix,
            Param::SidechainHighPass,
        ] {
            assert!(
                targets.contains(&Target::Node(id, param)),
                "{kind:?} {param:?}"
            );
        }
        for param in [
            Param::Bypass,
            Param::CompressorResponse,
            Param::CompressorLookahead,
        ] {
            assert!(
                !targets.contains(&Target::Node(id, param)),
                "{kind:?} {param:?}"
            );
        }
    }
}
