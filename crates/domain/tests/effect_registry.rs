use diva_domain::*;

#[test]
fn effect_registry_selectors_and_project_ids_outlive_catalog_order() {
    let ids = [
        (Effect::Eq, "eq"),
        (Effect::Reverb, "reverb"),
        (Effect::Delay, "delay"),
        (Effect::Compressor, "compressor"),
        (Effect::Saturator, "saturator"),
    ];
    let mut reversed = Effect::ALL;
    reversed.reverse();
    let mut keys = std::collections::HashSet::new();
    let mut controls = std::collections::HashSet::new();
    for fx in reversed {
        assert!(keys.insert(fx.info().id));
        assert_eq!(serde_json::to_value(fx).unwrap(), fx.info().id);
        if let Some(slot) = fx.selector() {
            assert_eq!(Effect::from_selector(slot), Some(fx));
            assert_eq!(Param::Effect.spec().choices[slot], fx.info().name);
            for key in fx.params() {
                assert!(
                    controls.insert(*key),
                    "Splitter settings must be independent: {key:?}"
                );
            }
        }
    }
    assert_eq!(Effect::from_selector(usize::MAX), None);
    for (slot, (fx, name)) in ids.into_iter().enumerate() {
        assert_eq!(fx.selector(), Some(slot));
        assert_eq!(fx.info().id, name);
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_undo_and_automation_recall_use_stable_effect_identities() {
    let mut session = Session::new(Project::new("Flangers")).unwrap();
    let a = Node::new(NodeKind::Effect(Effect::Jet), "Lead", 0., 0.);
    let b = Node::new(NodeKind::Effect(Effect::Hollow), "Lead", 0., 0.);
    let c = Node::new(a.kind, "Lead", 0., 0.);
    let split = Node::new(NodeKind::Splitter, "Parallel", 0., 0.);
    let first = Target::Node(a.id, Param::JetDepth);
    let second = Target::Node(b.id, Param::HollowDepth);
    let other = Target::Node(c.id, Param::JetDepth);
    let choice = Target::Node(split.id, Param::Effect);
    for node in [a, b, c, split] {
        session.execute(Command::AddNode(node)).unwrap();
    }
    session.execute(Command::SetValue(first, 28.)).unwrap();
    session.execute(Command::SetValue(second, 79.)).unwrap();
    assert!(session.undo());
    assert_eq!(session.project().value(second, Time::ZERO), Some(50.));
    assert!(session.redo());
    for (target, x, y) in [
        (first, 28., 61.),
        (
            choice,
            Effect::Jet.selector().unwrap() as f64,
            Effect::Hollow.selector().unwrap() as f64,
        ),
    ] {
        session.execute(Command::AddCurve(target)).unwrap();
        session
            .execute(Command::SetPoint(target, Time::ZERO, x))
            .unwrap();
        session
            .execute(Command::SetPoint(target, Time::ONE, y))
            .unwrap();
    }
    let bytes = serde_json::to_vec(session.project()).unwrap();
    let saved: Project = serde_json::from_slice(&bytes).unwrap();
    saved.validate().unwrap();
    assert_eq!(session.project(), &saved);
    assert_eq!(saved.value(other, Time::ONE), Some(50.));
    assert_eq!(saved.value(first, Time::ONE), Some(61.));
    assert_eq!(saved.value(second, Time::ONE), Some(79.));
    for (time, kind) in [(Time::new(1, 2), Effect::Jet), (Time::ONE, Effect::Hollow)] {
        let slot = saved.value(choice, time).unwrap() as usize;
        assert_eq!(Effect::from_selector(slot), Some(kind));
    }
}

#[test]
fn legacy_splitter_recovers_bitcrusher_controls_without_changing_its_selection() {
    let node = Node::new(NodeKind::Splitter, "Existing Splitter", 0., 0.);
    let id = node.id;
    let mut previous = serde_json::to_value(node).unwrap();
    for &key in Effect::Bitcrusher.params() {
        let name = serde_json::to_value(key).unwrap();
        previous["controls"]
            .as_object_mut()
            .unwrap()
            .remove(name.as_str().unwrap());
    }
    previous["sync"]
        .as_object_mut()
        .unwrap()
        .remove("crusherRate");
    let reopened: Node = serde_json::from_value(previous).unwrap();
    let mut session = Session::new(Project::new("Legacy Splitter")).unwrap();
    session.execute(Command::AddNode(reopened)).unwrap();
    let selection = Target::Node(id, Param::Effect);
    assert_eq!(session.project().value(selection, Time::ZERO), Some(0.));
    assert_eq!(
        serde_json::to_value(Effect::Bitcrusher).unwrap(),
        "bitcrusher"
    );
    let selector = Effect::Bitcrusher.selector().unwrap() as f64;
    session
        .execute(Command::SetValue(selection, selector))
        .unwrap();
    assert_eq!(
        session.project().value(selection, Time::ZERO),
        Some(selector)
    );
}

#[test]
fn reverb_spaces_keep_independent_parameters_and_timing_in_old_splitters() {
    let spaces: Vec<_> = Effect::ALL
        .into_iter()
        .filter(|fx| fx.info().id.starts_with("reverb-"))
        .collect();
    assert_eq!(
        spaces.iter().map(|fx| fx.info().id).collect::<Vec<_>>(),
        [
            "reverb-room",
            "reverb-hall",
            "reverb-plate",
            "reverb-modulated"
        ]
    );
    assert_eq!(
        spaces
            .iter()
            .map(|fx| fx.selector().unwrap())
            .collect::<Vec<_>>(),
        [11, 12, 13, 14]
    );
    let split = Node::new(NodeKind::Splitter, "Existing Splitter", 0., 0.);
    let id = split.id;
    let mut old = serde_json::to_value(split).unwrap();
    let selected = Target::Node(id, Param::Effect);
    old["controls"]["effect"] = 1.into();
    for &space in &spaces {
        assert_eq!(space.params().len(), 11);
        for &param in space.params() {
            let name = serde_json::to_value(param).unwrap();
            let name = name.as_str().unwrap();
            old["controls"].as_object_mut().unwrap().remove(name);
            if let Some(sync) = old["sync"].as_object_mut() {
                sync.remove(name);
            }
        }
    }
    let mut session = Session::new(Project::new("Legacy Splitter")).unwrap();
    session
        .execute(Command::AddNode(serde_json::from_value(old).unwrap()))
        .unwrap();
    assert_eq!(session.project().value(selected, Time::ZERO), Some(1.));
    assert_eq!(
        session
            .project()
            .value(Target::Node(id, Param::ReverbMix), Time::ZERO),
        Some(38.)
    );
    assert_eq!(Effect::from_selector(1), Some(Effect::Reverb));
    for space in spaces {
        for &param in space.params() {
            let target = Target::Node(id, param);
            assert_eq!(session.project().base(target), Some(param.spec().default));
            if ["Pre-delay", "Decay", "Mod rate"].contains(&param.spec().name) {
                let timing = param.timing().expect("time and rate support Sync");
                for bpm in [40., 240.] {
                    for &division in Division::ALL {
                        let time = timing.unit.resolve(Some(division), 0., bpm);
                        assert!(
                            param.spec().accepts(time),
                            "{param:?} {division:?} {bpm} BPM"
                        );
                    }
                }
                let fresh = Node::new(NodeKind::Effect(space), "Space", 0., 0.);
                assert_eq!(fresh.sync.get(&param), Some(&timing.default));
                assert_eq!(session.project().division(target, Time::ZERO), None);
                session
                    .execute(Command::SetDivision(target, timing.default))
                    .unwrap();
                assert_eq!(
                    session.project().division(target, Time::ZERO),
                    Some(timing.default)
                );
                assert!(session.undo());
                assert_eq!(session.project().division(target, Time::ZERO), None);
            } else {
                assert!(param.timing().is_none());
            }
        }
    }
}
