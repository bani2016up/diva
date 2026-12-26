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
