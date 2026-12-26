use diva_domain::*;

#[test]
fn envelope_follower_tap_and_parameter_targets_are_saved_and_undoable() {
    let mut p = Project::new("Parallel");
    let kick = Node::new(NodeKind::AudioPlayer, "Kick", 0., 0.);
    let filter = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 300., 200.);
    let follower = Node::new(NodeKind::EnvelopeFollower, "Envelope Follower", 300., 0.);
    let original = Connection::new(&kick, Port::Out, p.master(), 0);
    let tap = Connection::new(&kick, Port::Out, &follower, 0);
    let cutoff = Target::Node(filter.id, Param::LowCut);
    let shelf = Target::Node(filter.id, Param::HighShelf);
    let route_a = Connection::modulation(&follower, &filter, cutoff, -0.5);
    let route_b = Connection::modulation(&follower, &filter, shelf, 0.25);
    let depth = Target::Connection(route_a.id, Param::Depth);
    let attack = Target::Node(follower.id, Param::FollowerAttack);
    assert_eq!(follower.kind.input(), Some(Signal::Audio));
    assert_eq!(follower.output(Port::Out), Some(Signal::Modulation));
    let feedback = Connection::new(&filter, Port::Out, &follower, 0);
    p.nodes.extend([kick, filter, follower.clone()]);
    p.connections.push(original.clone());
    let mut session = Session::new(p.clone()).unwrap();
    let dotted = Division::try_from([3, 64]).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::Connect(tap),
            Command::Connect(route_a.clone()),
            Command::Connect(route_b.clone()),
            Command::SetDivision(attack, dotted),
            Command::SetValue(Target::Node(follower.id, Param::FollowerPolarity), 1.),
        ]))
        .unwrap();
    let saved = session.snapshot();
    assert!(
        session
            .execute(Command::Connect(feedback))
            .unwrap_err()
            .to_string()
            .contains("cycle")
    );
    assert_eq!(session.project(), saved.as_ref());
    assert_eq!(saved.connection(original.id), Some(&original));
    assert_eq!(saved.connection(route_a.id).unwrap().target, Some(cutoff));
    assert_eq!(saved.connection(route_b.id).unwrap().target, Some(shelf));
    assert_eq!(saved.value(depth, Time::ZERO), Some(-0.5));
    assert_eq!(saved.division(attack, Time::ZERO), Some(dotted));
    assert_eq!(
        saved.node(follower.id).unwrap().modulation_range(),
        Some(ModulationRange::Bipolar)
    );
    let loaded: Project =
        serde_json::from_slice(&serde_json::to_vec(saved.as_ref()).unwrap()).unwrap();
    loaded.validate().unwrap();
    assert_eq!(&loaded, saved.as_ref());
    assert!(session.undo());
    assert_eq!(session.project(), &p);
    assert!(session.redo());
    session.execute(Command::DeleteNode(follower.id)).unwrap();
    assert_eq!(session.project().connections, [original]);
    assert!(session.undo());
    assert_eq!(session.project(), saved.as_ref());
}
