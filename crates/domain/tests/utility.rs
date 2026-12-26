use diva_domain::*;

#[test]
fn utility_owns_stable_controls_in_standalone_and_legacy_splitter_projects() {
    use Param::*;
    assert_eq!(diva_domain::Effect::Utility.info().id, "utility");
    assert_eq!(
        diva_domain::Effect::from_selector(5),
        Some(diva_domain::Effect::Bitcrusher)
    );
    assert_eq!(diva_domain::Effect::Utility.selector(), Some(6));
    assert_eq!(
        diva_domain::Effect::from_selector(6),
        Some(diva_domain::Effect::Utility)
    );
    assert_eq!(
        UtilityChannel.spec().choices,
        ["Stereo", "Left", "Right", "Swap"]
    );
    assert_eq!(UtilityMode.spec().choices, ["Width", "Mid/Side"]);
    let mut p = Project::new("Previous version");
    let split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let id = split.id;
    p.nodes.push(split);
    let mut old = serde_json::to_value(&p).unwrap();
    let controls = old["nodes"][1]["controls"].as_object_mut().unwrap();
    controls.retain(|name, _| !name.starts_with("utility"));
    let p: Project = serde_json::from_value(old).unwrap();
    p.validate().unwrap();
    for &key in diva_domain::Effect::Utility.params() {
        assert_eq!(p.base(Target::Node(id, key)), Some(key.spec().default));
        assert_eq!(key.timing(), None);
        assert_eq!(
            !key.stepped(),
            matches!(
                key,
                UtilityWidth | UtilityMidSide | UtilityCrossover | UtilityGain | UtilityBalance
            )
        );
    }
    for (key, min, default, max) in [
        (UtilityGain, -100., 0., 35.),
        (UtilityBalance, -100., 0., 100.),
        (UtilityWidth, 0., 100., 400.),
        (UtilityMidSide, -100., 0., 100.),
        (UtilityCrossover, 50., 120., 500.),
    ] {
        let s = key.spec();
        assert_eq!((s.min, s.default, s.max), (min, default, max));
    }
}

#[test]
fn utility_automation_undo_and_reopen_keep_inactive_and_independent_targets() {
    let mut s = Session::new(Project::new("Stereo")).unwrap();
    for kind in [NodeKind::Effect(Effect::Utility), NodeKind::Splitter] {
        let node = Node::new(kind, "Trim", 0., 0.);
        let id = node.id;
        s.execute(Command::AddNode(node)).unwrap();
        let target = |key| Target::Node(id, key);
        for &key in Effect::Utility.params() {
            let t = target(key);
            s.execute(Command::AddCurve(t)).unwrap();
            s.execute(Command::SetPoint(t, Time::ONE, key.spec().max))
                .unwrap();
            s.execute(Command::SetValue(t, key.spec().min)).unwrap();
            assert_eq!(s.project().value(t, Time::ONE), Some(key.spec().min));
            assert!(s.undo());
            assert_eq!(s.project().value(t, Time::ONE), Some(key.spec().max));
        }
        let half = Time::new(1, 2);
        assert_eq!(
            s.project().value(target(Param::UtilityGain), half),
            Some(17.5)
        );
        assert_eq!(
            s.project().value(target(Param::UtilityChannel), half),
            Some(0.)
        );
    }
    let project = s.project();
    let saved: Project = serde_json::from_slice(&serde_json::to_vec(project).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved, *project);
}
