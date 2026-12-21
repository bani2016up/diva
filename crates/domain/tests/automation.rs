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

#[test]
fn bend_segment_anchors_both_slopes_and_the_correct_side_of_a_jump() {
    let mut s = Session::new(Project::new("Bend")).unwrap();
    let t = Target::Node(s.project().master().id, Param::Volume);
    s.execute(Compound(vec![
        AddCurve(t),
        SetPoint(t, Time::ONE, -10.),
        SetPoint(t, Time::bars(2), 0.),
    ]))
    .unwrap();
    let before = s.snapshot();
    let a = before.curves[0].points[0].id;
    let b = before.curves[0].points[1].id;
    let mid = Time::new(1, 2);
    assert_eq!(before.value(t, mid), Some(-5.));
    let legacy = serde_json::to_string(&*before).unwrap();
    assert!(!legacy.contains("\"bend\""));
    s.execute(BendSegment(t, a, -0.5)).unwrap();
    assert_eq!(s.project().value(t, Time::ZERO), Some(0.));
    assert_eq!(s.project().value(t, Time::ONE), Some(-10.));
    assert!((s.project().value(t, mid).unwrap() + 3.).abs() < 1e-12);
    s.execute(BendSegment(t, b, 0.5)).unwrap();
    s.execute(InsertPoint(t, Time::ONE, -30.)).unwrap();
    let lane = &s.project().curves[0];
    assert_eq!(lane.points[1].bend, 0.);
    assert_eq!(lane.points[2].bend, 0.5);
    let next = lane.points[2].id;
    assert!((lane.value(Time::new(999, 1000)) + 10.).abs() < 0.03);
    assert_eq!(lane.value(Time::ONE), -30.);
    assert!((lane.value(Time::new(3, 2)) + 9.).abs() < 1e-12);
    assert_eq!(lane.value(Time::bars(2)), 0.);
    let saved = s.snapshot();
    let roundtrip: Project =
        serde_json::from_slice(&serde_json::to_vec(s.project()).unwrap()).unwrap();
    roundtrip.validate().unwrap();
    assert_eq!(roundtrip, *saved);
    s.execute(SetValue(t, -4.)).unwrap();
    assert_eq!(s.project().value(t, mid), Some(-4.));
    s.execute(ResumeAutomation(None)).unwrap();
    assert_eq!(s.snapshot(), saved);
    s.execute(DeletePoint(t, next)).unwrap();
    assert_eq!(s.project().curves[0].points[1].bend, 0.5);
    s.execute(BendSegment(t, b, 0.)).unwrap();
    s.execute(BendSegment(t, a, 0.)).unwrap();
    assert_eq!(s.snapshot(), before);
    assert!(s.undo());
    assert_eq!(s.project().curves[0].points[0].bend, -0.5);
    assert!(s.redo());
    assert_eq!(s.snapshot(), before);
}

#[test]
fn bend_segment_rejects_malformed_shapes_steps_and_empty_spans_atomically() {
    let mut s = Session::new(Project::new("Discrete")).unwrap();
    let master = s.project().master().id;
    let t = Target::Node(master, Param::Volume);
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let mute = Target::Node(osc.id, Param::Mute);
    s.execute(Compound(vec![
        AddNode(osc),
        AddCurve(t),
        InsertPoint(t, Time::ZERO, -6.),
        SetPoint(t, Time::ONE, -12.),
        AddCurve(mute),
        SetPoint(mute, Time::ONE, 1.),
    ]))
    .unwrap();
    let before = s.snapshot();
    let points = &before.curves[0].points;
    for command in [
        BendSegment(t, points[0].id, 0.5),
        BendSegment(t, points[2].id, 0.5),
        BendSegment(t, points[1].id, f64::NAN),
        BendSegment(t, points[1].id, -1.01),
        BendSegment(t, points[1].id, 1.01),
        BendSegment(mute, before.curves[1].points[0].id, -0.5),
    ] {
        assert!(s.execute(command).is_err());
        assert_eq!(s.snapshot(), before);
    }
    for (curve, index, bend) in [(0, 0, 0.25), (0, 1, 1.1), (0, 2, 0.1), (1, 0, 0.2)] {
        let mut malformed = (*before).clone();
        malformed.curves[curve].points[index].bend = bend;
        assert!(malformed.validate().is_err());
    }
}

#[test]
fn bend_segment_point_edits_keep_only_valid_outgoing_shapes() {
    let mut s = Session::new(Project::new("Ownership")).unwrap();
    let t = Target::Node(s.project().master().id, Param::Volume);
    s.execute(Compound(vec![
        AddCurve(t),
        SetPoint(t, Time::ONE, -6.),
        SetPoint(t, Time::bars(2), -12.),
    ]))
    .unwrap();
    let [a, b, c] = std::array::from_fn(|i| s.project().curves[0].points[i].id);
    s.execute(Compound(vec![
        BendSegment(t, a, -1.),
        BendSegment(t, b, 1.),
    ]))
    .unwrap();
    for moving in [a, b] {
        let at = if moving == a { Time::ONE } else { Time::ZERO };
        s.execute(MovePoint(t, moving, at, -4.)).unwrap();
        let p = &s.project().curves[0].points;
        assert_eq!((p[0].bend, p[1].bend, p[2].bend), (0., 1., 0.));
        assert!(s.undo());
    }
    s.execute(MovePoint(t, c, Time::new(1, 2), -8.)).unwrap();
    let points = &s.project().curves[0].points;
    assert_eq!((points[0].id, points[1].id, points[2].id), (a, c, b));
    assert_eq!(
        (points[0].bend, points[1].bend, points[2].bend),
        (-1., 0., 0.)
    );
    assert!(s.undo());
    s.execute(DeletePoint(t, c)).unwrap();
    assert_eq!(s.project().curves[0].points[1].bend, 0.);
    s.execute(MovePoint(t, a, Time::bars(3), -3.)).unwrap();
    assert!(s.project().curves[0].points.iter().all(|p| p.bend == 0.));
}
