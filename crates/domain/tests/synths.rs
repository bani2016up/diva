use diva_domain::*;

#[test]
fn factory_synth_ids_and_controls_are_stable_across_save_and_switch() {
    let mut project = Project::new("Synths");
    project.bpm = 120.;
    let node = Node::new(NodeKind::Instrument, "Instrument", 0., 0.);
    let id = node.id;
    project
        .connections
        .push(Connection::new(&node, Port::Out, project.master(), 0));
    project.nodes.push(node);
    let mut session = Session::new(project).unwrap();
    let attack = Target::Node(id, Param::Attack);
    let cutoff = Target::Node(id, Param::SynthCutoff);
    session
        .execute(Command::SetSynth(id, SynthPreset::CircuitBass))
        .unwrap();
    assert_eq!(
        session.project().base_division(attack).unwrap().parts(),
        (1, 128)
    );
    assert_eq!(session.project().value(attack, Time::ZERO), Some(15.625));
    session.execute(Command::SetTempo(60.)).unwrap();
    assert_eq!(session.project().value(attack, Time::ZERO), Some(31.25));
    session.execute(Command::SetValue(attack, 11.)).unwrap();
    assert_eq!(session.project().value(attack, Time::ZERO), Some(11.));
    session.execute(Command::SetTempo(90.)).unwrap();
    assert_eq!(session.project().value(attack, Time::ZERO), Some(11.));
    session
        .execute(Command::Compound(vec![
            Command::AddCurve(cutoff),
            Command::SetPoint(cutoff, Time::new(1, 2), 80.),
            Command::SetSynth(id, SynthPreset::DriftPad),
        ]))
        .unwrap();
    let p = session.project();
    assert_eq!(p.value(cutoff, Time::new(1, 2)), Some(80.));
    assert_eq!(p.connections.len(), 1);
    assert_eq!(p.connections[0].from, id);
    assert!(p.assets.is_empty() && p.requirements.is_empty());
    let json = serde_json::to_value(p).unwrap();
    assert_eq!(json["nodes"][1]["synth"], "drift-pad");
    let restored: Project = serde_json::from_value(json).unwrap();
    assert_eq!(&restored, p);
}

#[test]
fn a_factory_synth_only_binds_to_a_local_instrument() {
    let p = Project::new("Routing");
    let master = p.master().id;
    let mut session = Session::new(p).unwrap();
    assert!(
        session
            .execute(Command::SetSynth(master, SynthPreset::PulseLead))
            .is_err()
    );

    let sampler = Node::sampler("Samples", 0., 0.);
    let id = sampler.id;
    session.execute(Command::AddNode(sampler)).unwrap();
    assert!(
        session
            .execute(Command::SetSynth(id, SynthPreset::PulseLead))
            .is_err()
    );
    assert!(session.project().node(id).unwrap().sampler.is_some());
}
