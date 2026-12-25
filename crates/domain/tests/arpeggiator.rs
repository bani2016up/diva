use diva_domain::*;

#[test]
fn arpeggiator_controls_are_registered_automatable_and_recalled() {
    use Param::{ArpRate, ArpStyle};
    let mut p = Project::new("Clocked");
    let arp = Node::new(NodeKind::Arpeggiator, "Pattern", 0., 0.);
    let id = arp.id;
    p.nodes.push(arp);
    let mut session = Session::new(p.clone()).unwrap();
    let rate = Target::Node(id, ArpRate);
    assert_eq!(p.base_division(rate).unwrap().parts(), (1, 8));
    assert_eq!(ArpStyle.spec().choices.len(), 18);
    assert_eq!(p.node(id).unwrap().targets().count(), 21);
    for target in p.node(id).unwrap().targets() {
        session.execute(Command::AddCurve(target)).unwrap();
        let value = if target == rate {
            1. / 12.
        } else {
            target.param().spec().max
        };
        session
            .execute(Command::SetPoint(target, Time::ONE, value))
            .unwrap();
        assert_eq!(
            session.project().control_value(target, Time::ONE),
            Some(value)
        );
    }
    assert!(session.project().curve(rate).unwrap().stepped());
    session.execute(Command::SetValue(rate, 180.)).unwrap();
    assert!(!session.project().synced(rate));
    assert!(session.undo());
    assert!(session.project().synced(rate));
    assert!(session.redo());
    let saved = serde_json::to_string(session.project()).unwrap();
    let reopened: Project = serde_json::from_str(&saved).unwrap();
    reopened.validate().unwrap();
    assert_eq!(&reopened, session.project());
}

#[test]
fn upgrading_a_saved_direction_lane_is_explicit_atomic_and_reversible() {
    use Param::{ArpRate, ArpStyle, Bypass, Direction};
    let mut p = Project::new("Old");
    let mut arp = Node::new(NodeKind::Arpeggiator, "Sequence", 100., 12.);
    let id = arp.id;
    arp.controls = [(Direction, 1.), (Bypass, 1.)].into();
    arp.sync.clear();
    let mut lane = Curve::new(Target::Node(id, Direction), 1.);
    lane.points.push(Point::new(Time::ONE, 0.));
    lane.override_value = Some(0.);
    p.curves.push(lane.clone());
    p.nodes.push(arp);
    let mut session = Session::new(p.clone()).unwrap();
    assert!(session.project().node(id).unwrap().legacy_arpeggiator());
    assert!(session.execute(Command::UpgradeArpeggiator(id)).unwrap());
    lane.target = Target::Node(id, ArpStyle);
    assert_eq!(session.project().curves, [lane]);
    let node = session.project().node(id).unwrap();
    assert_eq!(node.controls[&Bypass], 1.);
    assert_eq!(node.controls[&ArpStyle], 1.);
    assert_eq!(node.sync[&ArpRate].parts(), (1, 8));
    assert!(session.execute(Command::UpgradeArpeggiator(id)).is_err());
    assert!(session.undo());
    assert_eq!(session.project(), &p);
    assert!(session.redo());
    assert!(!session.project().node(id).unwrap().legacy_arpeggiator());
}
