use diva_domain::*;

// The spelling and numeric choices in saved automation outlive display ordering.
fn key(name: &str) -> Param {
    serde_json::from_value(serde_json::json!(name)).unwrap()
}

#[test]
fn old_eq_bands_open_as_static_high_shelves_on_both_hosts() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let mut project = Project::new("Older shelves");
        let node = Node::new(kind, "EQ", 0., 0.);
        let eq = node.id;
        let band = Id::new();
        project.nodes.push(node);
        let mut data = serde_json::to_value(project).unwrap();
        let controls = data["nodes"][1]["controls"].as_object_mut().unwrap();
        for field in ["shelfFrequency", "eqCutBypass", "eqShelfBypass"] {
            controls.remove(field);
        }
        data["nodes"][1]["bands"] = serde_json::json!([
            {"id": band, "controls": {"frequency": 329., "gain": -4.25}}
        ]);
        let project: Project = serde_json::from_value(data).unwrap();
        project.validate().unwrap();
        for (field, expected) in [
            ("shelfFrequency", 5000.),
            ("eqCutBypass", 0.),
            ("eqShelfBypass", 0.),
        ] {
            assert_eq!(project.base(Target::Node(eq, key(field))), Some(expected));
        }
        for (field, expected) in [
            ("frequency", 329.),
            ("gain", -4.25),
            ("eqShape", 0.),
            ("eqQ", std::f64::consts::FRAC_1_SQRT_2),
            ("eqRange", 0.),
            ("bypass", 0.),
        ] {
            assert_eq!(
                project.base(Target::Band(eq, band, key(field))),
                Some(expected)
            );
        }
        assert_eq!(key("eqShape").spec().choices[0], "High shelf");
    }
}

#[test]
fn crossing_bands_keep_their_own_dynamics_shape_and_automation() {
    use Command::*;
    let mut session = Session::new(Project::new("Crossing bands")).unwrap();
    let node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let id = node.id;
    let a = EqBand::default();
    let b = EqBand::default();
    let target = |band, name| Target::Band(id, band, key(name));
    let a_hz = target(a.id, "frequency");
    let b_hz = target(b.id, "frequency");
    let dynamic = target(a.id, "eqRange");
    let slope = target(b.id, "eqSlope");
    let cutoff = target(b.id, "eqShape");
    session
        .execute(Compound(vec![
            AddNode(node),
            AddBand(id, a.clone()),
            AddBand(id, b.clone()),
            SetValue(target(a.id, "eqShape"), 1.),
            SetValue(target(a.id, "eqQ"), 12.5),
            SetValue(cutoff, 4.),
            SetValue(target(a.id, "eqThreshold"), -32.1),
            SetValue(a_hz, 200.),
            SetValue(b_hz, 18000.),
            AddCurve(a_hz),
            SetPoint(a_hz, Time::ONE, 18000.),
            AddCurve(b_hz),
            SetPoint(b_hz, Time::ONE, 200.),
            AddCurve(dynamic),
            SetPoint(dynamic, Time::ONE, -12.),
            AddCurve(slope),
            SetPoint(slope, Time::ONE, 3.),
        ]))
        .unwrap();
    for &param in EqBand::PARAMS {
        let target = Target::Band(id, a.id, param);
        assert!(
            session
                .project()
                .node(id)
                .unwrap()
                .targets()
                .any(|t| t == target)
        );
        assert!(Effect::Eq.owns(target));
        assert!(!Effect::Delay.owns(target));
    }
    let half = Time::new(1, 2);
    assert_eq!(
        session.project().value(a_hz, half),
        session.project().value(b_hz, half)
    );
    assert_eq!(session.project().value(dynamic, half), Some(-6.));
    assert_eq!(session.project().value(slope, half), Some(0.));
    assert_eq!(session.project().value(slope, Time::ONE), Some(3.));
    assert_eq!(key("eqShape").spec().choices[4], "High cut");
    session.execute(MoveBand(id, a.id, 1)).unwrap();
    session.execute(SetValue(dynamic, 8.)).unwrap();
    let bytes = serde_json::to_vec(session.project()).unwrap();
    let reopened: Project = serde_json::from_slice(&bytes).unwrap();
    reopened.validate().unwrap();
    assert_eq!(&reopened, session.project());
    assert_eq!(reopened.value(dynamic, half), Some(8.));
    assert_eq!(reopened.value(a_hz, Time::ONE), Some(18000.));
    assert_eq!(reopened.value(b_hz, Time::ONE), Some(200.));
    session.execute(ResumeAutomation(Some(dynamic))).unwrap();
    let before = session.snapshot();
    session.execute(DeleteBand(id, a.id)).unwrap();
    assert!(session.project().curve(dynamic).is_none());
    assert!(session.project().curve(b_hz).is_some());
    assert!(session.undo());
    assert_eq!(session.snapshot(), before);
    for (param, invalid) in [
        ("eqQ", 0.),
        ("eqShape", 1.5),
        ("eqSlope", 4.),
        ("eqRange", 25.),
        ("eqThreshold", 1.),
    ] {
        assert!(
            session
                .execute(SetValue(target(a.id, param), invalid))
                .is_err()
        );
    }
}

#[test]
fn a_partially_missing_new_band_must_fail_validation() {
    let mut p = Project::new("Broken");
    let mut eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    eq.bands.push(EqBand::default());
    p.nodes.push(eq);
    let mut data = serde_json::to_value(p).unwrap();
    data["nodes"][1]["bands"][0]["controls"]
        .as_object_mut()
        .unwrap()
        .remove("eqQ");
    let invalid: Project = serde_json::from_value(data).unwrap();
    assert!(invalid.validate().is_err());
}
