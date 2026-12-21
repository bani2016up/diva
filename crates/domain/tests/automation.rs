use diva_domain::{Command::*, *};

#[test]
fn linked_manual_edit_preserves_points_and_hidden_overrides_resume_together() {
    let mut s = Session::new(Project::new("Song")).unwrap();
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let cable = Connection::new(&keys, Port::Out, s.project().master(), 0);
    let volume = Target::Node(keys.id, Param::Volume);
    let send = Target::Connection(cable.id, Param::Send);
    s.execute(Compound(vec![
        AddNode(keys),
        Connect(cable),
        SetValue(volume, -3.),
        AddCurve(volume),
        AddCurve(send),
    ]))
    .unwrap();
    assert_eq!(s.project().value(volume, Time::bars(9)), Some(-3.));
    s.execute(Compound(vec![
        SetPoint(volume, Time::bars(8), -16.),
        SetPoint(volume, Time::bars(12), 0.),
    ]))
    .unwrap();
    let points = s.project().curve(volume).unwrap().points.clone();
    assert_eq!(s.project().value(volume, Time::bars(10)), Some(-8.));
    s.execute(Compound(vec![
        SetValue(volume, -2.),
        SetValue(send, -9.),
        SetCurveVisible(send, false),
    ]))
    .unwrap();
    assert_eq!(s.project().value(volume, Time::bars(10)), Some(-2.));
    assert_eq!(s.project().curve(volume).unwrap().points, points);
    assert!(!s.project().curve(send).unwrap().visible);
    s.execute(SetPoint(send, Time::bars(10), 1.)).unwrap();
    assert_eq!(s.project().value(send, Time::bars(10)), Some(-9.));
    s.execute(ResumeAutomation(Some(volume))).unwrap();
    assert_eq!(s.project().value(volume, Time::bars(10)), Some(-8.));
    assert_eq!(s.project().value(send, Time::bars(10)), Some(-9.));
    s.execute(ResumeAutomation(None)).unwrap();
    assert_eq!(s.project().value(send, Time::bars(10)), Some(1.));
    assert!(!s.project().curve(send).unwrap().visible);
    s.execute(AddCurve(send)).unwrap();
    assert!(s.project().curve(send).unwrap().visible);
    let automated = s.snapshot();
    s.execute(RemoveCurve(volume)).unwrap();
    assert_eq!(s.project().value(volume, Time::bars(10)), Some(-3.));
    s.undo();
    assert_eq!(s.snapshot(), automated);
}

#[test]
fn point_replacement_preserves_identity_and_drag_to_existing_time_is_atomic() {
    let mut s = Session::new(Project::new("Song")).unwrap();
    let target = Target::Node(s.project().master().id, Param::Volume);
    s.execute(AddCurve(target)).unwrap();
    let first = s.project().curve(target).unwrap().points[0].id;
    s.execute(SetPoint(target, Time::ZERO, -3.)).unwrap();
    assert_eq!(s.project().curve(target).unwrap().points[0].id, first);
    assert!(s.execute(DeletePoint(target, first)).is_err());
    s.execute(SetPoint(target, Time::bars(2), -8.)).unwrap();
    let second = s.project().curve(target).unwrap().points[1].id;
    let before = s.snapshot();
    s.execute(MovePoint(target, second, Time::ZERO, 3.))
        .unwrap();
    let points = &s.project().curve(target).unwrap().points;
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].id, second);
    assert_eq!(points[0].value, 3.);
    s.undo();
    assert_eq!(s.snapshot(), before);
    s.execute(DeletePoint(target, first)).unwrap();
    assert_eq!(s.project().value(target, Time::ZERO), Some(-8.));
}

#[test]
fn splitters_keep_unused_curves_and_reject_nonintegral_selector_points() {
    let mut s = Session::new(Project::new("Song")).unwrap();
    let split = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    let selection = Target::Node(split.id, Param::Effect);
    let decay = Target::Node(split.id, Param::Decay);
    s.execute(Compound(vec![
        AddNode(split),
        AddCurve(selection),
        SetPoint(selection, Time::ONE, 1.),
        SetValue(decay, 2.4),
        AddCurve(decay),
        SetPoint(decay, Time::ONE, 4.),
    ]))
    .unwrap();
    let before = s.snapshot();
    assert!(s.execute(SetPoint(selection, Time::ZERO, 0.1)).is_err());
    assert_eq!(s.snapshot(), before);
    assert_eq!(before.value(selection, Time::new(1, 2)), Some(0.));
    assert_eq!(before.value(selection, Time::ONE), Some(1.));
    assert_eq!(before.value(decay, Time::new(1, 2)), Some(3.2));
    assert_eq!(
        serde_json::from_slice::<Project>(&serde_json::to_vec(s.project()).unwrap()).unwrap(),
        *before
    );
}
