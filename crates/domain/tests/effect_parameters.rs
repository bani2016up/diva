use diva_domain::*;

#[test]
fn fixed_and_repeated_effect_parameters_share_the_registry() {
    let params = Effect::Eq.params();
    assert!(
        params.len() >= 3,
        "EQ must expose the existing shelf frequency"
    );
    let shelf = params[2].spec();
    assert_eq!(
        (shelf.name, shelf.units, shelf.default),
        ("Shelf freq", "Hz", 5000.)
    );
    assert!(!params[2].stepped());
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let node = Node::new(kind, "Filter", 0., 0.);
        for key in params {
            assert!(node.controls.contains_key(key));
        }
    }
}

#[test]
fn an_unknown_band_owner_or_reused_identity_must_not_silently_drop_controls() {
    let mut p = Project::new("Validation");
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    p.nodes.push(eq);
    let mut data = serde_json::to_value(&p).unwrap();
    let band = serde_json::json!({"id": p.id, "controls": {"frequency": 500., "gain": 4.}});
    data["nodes"][1]["bands"] = serde_json::json!([band]);
    let invalid: Project = serde_json::from_value(data.clone()).unwrap();
    assert_eq!(invalid.validate(), Err(Error::Duplicate(p.id)));
    data["nodes"][1]["bands"] = serde_json::json!([]);
    data["nodes"][0]["bands"] =
        serde_json::json!([{"id": Id::new(), "controls": {"frequency": 500., "gain": 4.}}]);
    let master: Project = serde_json::from_value(data).unwrap();
    assert!(master.validate().is_err());
}

#[test]
fn band_targets_survive_reordering_overrides_switches_deletion_and_history() {
    use Command::*;
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let mut s = Session::new(Project::new("Independent bands")).unwrap();
        let eq = Node::new(kind, "EQ", 0., 0.);
        let id = eq.id;
        let (a, b) = (EqBand::default(), EqBand::default());
        let target = Target::Band(id, a.id, Param::Gain);
        let other = Target::Band(id, b.id, Param::Gain);
        s.execute(Compound(vec![
            AddNode(eq),
            AddBand(id, a.clone()),
            AddBand(id, b.clone()),
            SetValue(other, -4.5),
            AddCurve(target),
            SetPoint(target, Time::bars(2), 8.),
        ]))
        .unwrap();
        let spec = target.param().spec();
        assert_eq!(
            (
                spec.name,
                spec.units,
                spec.min,
                spec.max,
                spec.default,
                spec.precision
            ),
            ("Gain", "dB", -9., 9., 0., 1)
        );
        assert!(!target.param().stepped());
        let curve = s.project().curve(target).unwrap().clone();
        s.execute(MoveBand(id, a.id, 1)).unwrap();
        assert_eq!(s.project().node(id).unwrap().bands[0].id, b.id);
        assert_eq!(s.project().value(target, Time::ONE), Some(4.));
        assert_eq!(s.project().value(other, Time::ONE), Some(-4.5));
        assert_eq!(s.project().curve(target), Some(&curve));
        s.execute(SetValue(target, -2.)).unwrap();
        if kind == NodeKind::Splitter {
            let selector = Target::Node(id, Param::Effect);
            s.execute(SetValue(selector, 2.)).unwrap();
            assert_eq!(s.project().value(target, Time::ONE), Some(-2.));
            s.execute(SetValue(selector, 0.)).unwrap();
        }
        let bytes = serde_json::to_vec(s.project()).unwrap();
        let restored: Project = serde_json::from_slice(&bytes).unwrap();
        restored.validate().unwrap();
        assert_eq!(&restored, s.project());
        s.execute(ResumeAutomation(Some(target))).unwrap();
        assert_eq!(s.project().curve(target), Some(&curve));
        let before = s.snapshot();
        s.execute(DeleteBand(id, a.id)).unwrap();
        assert!(s.project().curve(target).is_none());
        assert_eq!(s.project().base(target), None);
        assert_eq!(s.project().base(other), Some(-4.5));
        assert!(s.execute(AddBand(id, a.clone())).is_err());
        assert!(s.execute(AddCurve(target)).is_err());
        assert!(s.undo());
        assert_eq!(s.snapshot(), before);
        assert!(s.redo());
        assert_eq!(s.project().value(target, Time::ONE), None);
        assert!(s.undo());
        s.execute(DeleteNode(id)).unwrap();
        assert!(s.project().curves.is_empty());
        assert!(s.undo());
        assert_eq!(s.snapshot(), before);
    }
}

#[test]
fn reject_invalid_band_edits_without_losing_history() {
    use Command::*;
    let mut s = Session::new(Project::new("Validation")).unwrap();
    let eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    let id = eq.id;
    let band = EqBand::default();
    s.execute(Compound(vec![AddNode(eq), AddBand(id, band.clone())]))
        .unwrap();
    let before = s.snapshot();
    let mut invalid = EqBand::default();
    invalid.controls.remove(&Param::Frequency);
    for command in [
        AddBand(before.master().id, EqBand::default()),
        AddBand(id, invalid),
        AddBand(id, band.clone()),
        MoveBand(id, band.id, 1),
        DeleteBand(id, Id::new()),
        AddCurve(Target::Band(id, band.id, Param::HighShelf)),
        SetValue(Target::Band(id, band.id, Param::Gain), 9.1),
        SetValue(Target::Band(id, band.id, Param::Frequency), f64::NAN),
        Compound(vec![DeleteBand(id, band.id), AddBand(id, band.clone())]),
    ] {
        assert!(s.execute(command).is_err());
        assert_eq!(s.snapshot(), before);
    }
    assert!(s.undo());
    assert!(s.project().node(id).is_none());
}

#[test]
fn discovery_lists_only_real_targets_and_distinguishes_the_active_effect() {
    let mut splitter = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    splitter
        .bands
        .extend([EqBand::default(), EqBand::default()]);
    let targets: Vec<_> = splitter.targets().collect();
    assert_eq!(
        targets.len(),
        splitter.controls.len() + 2 * EqBand::PARAMS.len()
    );
    for band in &splitter.bands {
        for &key in EqBand::PARAMS.iter() {
            let target = Target::Band(splitter.id, band.id, key);
            assert!(targets.contains(&target));
            assert!(Effect::Eq.owns(target));
            assert!(!Effect::Delay.owns(target));
        }
    }
    let reverb = Node::new(NodeKind::Effect(Effect::Reverb), "Room", 0., 0.);
    assert!(
        reverb
            .targets()
            .all(|target| target.param() == Param::Bypass || Effect::Reverb.owns(target))
    );
    assert!(!Effect::Eq.owns(Target::Node(reverb.id, Param::Gain)));
}
