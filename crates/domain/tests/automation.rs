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
fn setting_updates_in_place_and_dragging_onto_a_point_preserves_both_ids() {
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
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].id, first);
    assert_eq!(points[0].value, -3.);
    assert_eq!(points[1].id, second);
    assert_eq!(points[1].value, 3.);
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

#[test]
fn vertical_jump_keeps_ids_on_edit_and_never_introduces_a_third_value() {
    let mut s = Session::new(Project::new("Drop")).unwrap();
    let target = Target::Node(s.project().master().id, Param::Volume);
    s.execute(Compound(vec![
        AddCurve(target),
        SetPoint(target, Time::ONE, -6.),
        SetPoint(target, Time::bars(2), -24.),
    ]))
    .unwrap();
    let incoming = s.project().curves[0].points[1].id;
    let outgoing = s.project().curves[0].points[2].id;
    let first = s.project().curves[0].points[0].id;
    s.execute(MovePoint(target, outgoing, Time::ONE, -30.))
        .unwrap();
    let before = s.snapshot();
    assert_eq!(before.value(target, Time::new(1, 2)), Some(-3.));
    assert_eq!(before.value(target, Time::ONE), Some(-30.));
    assert_eq!(before.value(target, Time::bars(4)), Some(-30.));
    assert!(s.execute(MovePoint(target, first, Time::ONE, -4.)).is_err());
    assert_eq!(s.snapshot(), before);
    s.execute(MovePoint(target, incoming, Time::ONE, -10.))
        .unwrap();
    assert_eq!(s.project().value(target, Time::new(1, 2)), Some(-5.));
    assert_eq!(s.project().value(target, Time::ONE), Some(-30.));
    s.execute(SetPoint(target, Time::ONE, -20.)).unwrap();
    assert_eq!(s.project().curves[0].points[2].id, outgoing);
    assert_eq!(s.project().value(target, Time::ONE), Some(-20.));
    s.execute(DeletePoint(target, outgoing)).unwrap();
    assert_eq!(s.project().value(target, Time::ONE), Some(-10.));
    assert!(s.undo() && s.undo() && s.undo());
    assert_eq!(s.snapshot(), before);
    s.execute(DeletePoint(target, incoming)).unwrap();
    assert_eq!(s.project().value(target, Time::new(1, 2)), Some(-15.));
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    assert!(s.redo());
    assert_eq!(s.project().curves[0].points[1].id, outgoing);
    assert_eq!(s.project().value(target, Time::new(1, 2)), Some(-15.));
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    s.execute(SetValue(target, 1.)).unwrap();
    assert_eq!(s.project().value(target, Time::ONE), Some(1.));
    s.execute(ResumeAutomation(None)).unwrap();
    assert_eq!(s.project().value(target, Time::ONE), Some(-30.));
    let decoded: Project =
        serde_json::from_slice(&serde_json::to_vec(s.project()).unwrap()).unwrap();
    decoded.validate().unwrap();
    assert_eq!(decoded, *before);
}

#[test]
fn vertical_jump_orders_an_arrival_from_the_left_and_rejects_invalid_manifests() {
    let mut s = Session::new(Project::new("Drop")).unwrap();
    let target = Target::Node(s.project().master().id, Param::Volume);
    s.execute(Compound(vec![
        AddCurve(target),
        SetPoint(target, Time::ONE, -30.),
    ]))
    .unwrap();
    let first = s.project().curves[0].points[0].id;
    s.execute(MovePoint(target, first, Time::ONE, -6.)).unwrap();
    assert_eq!(s.project().value(target, Time::ZERO), Some(-6.));
    assert_eq!(s.project().value(target, Time::ONE), Some(-30.));
    let mut invalid = s.project().clone();
    invalid.curves[0].points.push(Point::new(Time::ONE, -3.));
    assert!(invalid.validate().is_err());
    invalid.curves[0].points.last_mut().unwrap().time = Time::ZERO;
    assert!(invalid.validate().is_err());

    let switch = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let mute = Target::Node(switch.id, Param::Mute);
    s.execute(Compound(vec![
        AddNode(switch),
        AddCurve(mute),
        SetPoint(mute, Time::ONE, 1.),
    ]))
    .unwrap();
    let second = s.project().curve(mute).unwrap().points[1].id;
    s.execute(MovePoint(mute, second, Time::ZERO, 1.)).unwrap();
    assert_eq!(s.project().curve(mute).unwrap().points.len(), 1);
    let mut invalid = s.project().clone();
    invalid.curves[1].points.push(Point::new(Time::ZERO, 0.));
    assert!(invalid.validate().is_err());
}
