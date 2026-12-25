use diva_domain::*;
use serde_json::{Value, json};

fn saved() -> Value {
    let mut project = Project::new("Separate returns");
    let mut drums = Node::new(NodeKind::Instrument, "Drums", 10., 20.);
    drums.sync.clear();
    project.requirements.push(Requirement {
        kind: "VST3".into(),
        name: "Drums".into(),
        vendor: "Diva".into(),
        version: "1".into(),
        product_id: "11223344556677889900112233445566".into(),
        state: Some("opaque".into()),
        nodes: vec![drums.id],
    });
    let master = project.master();
    let cables =
        ["Kick", "Snare", "Overheads"].map(|_| Connection::new(&drums, Port::Out, master, 0));
    project.connections.extend(cables);
    project.nodes.push(drums);
    let mut value = serde_json::to_value(project).unwrap();
    let node = &mut value["nodes"][1];
    let outputs = ["Kick", "Snare", "Overheads"].into_iter().enumerate()
        .map(|(index,name)| json!({"id":Id::new(), "index":index, "name":name, "channels":2, "arrangement":3}))
        .collect::<Vec<_>>();
    node["vstInstrument"] = json!({"outputs":outputs});
    node["disabled"] = json!(true);
    node["controls"].as_object_mut().unwrap().remove("attack");
    node["controls"].as_object_mut().unwrap().remove("release");
    for (index, cable) in value["connections"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        cable["port"] = json!({"VstBus":outputs[index]["id"]});
    }
    value
}

#[test]
fn three_sends_to_the_same_mix_keep_bus_ids_layout_controls_and_state() {
    let raw = saved();
    let project: Project = serde_json::from_value(raw.clone()).unwrap();
    project.validate().unwrap();
    let mut session = Session::new(project.clone()).unwrap();
    for cable in &project.connections {
        assert_eq!(project.connection_color(cable.id), Some(0));
        assert!(cable.controls.contains_key(&Param::Tap));
        assert!(cable.controls.contains_key(&Param::Send));
    }
    session
        .execute(Command::DeleteNode(project.nodes[1].id))
        .unwrap();
    assert!(session.project().requirements.is_empty());
    assert!(session.project().connections.is_empty());
    assert!(session.undo());
    assert_eq!(serde_json::to_value(session.project()).unwrap(), raw);
}

#[test]
fn broken_bus_references_and_rebound_identities_cannot_change_a_valid_mix() {
    let raw = saved();
    let project: Project = serde_json::from_value(raw.clone()).unwrap();
    project.validate().unwrap();
    for (pointer, replacement) in [
        (
            "/nodes/1/vstInstrument/outputs/1/id",
            raw["nodes"][1]["vstInstrument"]["outputs"][0]["id"].clone(),
        ),
        (
            "/nodes/1/vstInstrument/outputs/1/id",
            raw["nodes"][0]["id"].clone(),
        ),
        ("/nodes/1/vstInstrument/outputs/1/index", json!(0)),
        ("/nodes/1/vstInstrument/outputs/1/arrangement", json!(1)),
        ("/connections/1/port", json!({"VstBus":Id::new()})),
        ("/connections/0/port", json!("Out")),
        ("/requirements", json!([])),
        ("/requirements/0/nodes", json!([project.master().id])),
        (
            "/requirements",
            json!([&project.requirements[0], &project.requirements[0]]),
        ),
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(pointer).unwrap() = replacement;
        assert!(
            serde_json::from_value::<Project>(bad)
                .unwrap()
                .validate()
                .is_err(),
            "{pointer}"
        );
    }
}

#[test]
fn disabled_is_reserved_for_hosted_nodes() {
    let mut raw = serde_json::to_value(Project::new("Unchanged")).unwrap();
    assert!(raw["nodes"][0].get("disabled").is_none());
    assert!(raw["nodes"][0].get("vstInstrument").is_none());
    raw["nodes"][0]["disabled"] = json!(true);
    assert!(
        serde_json::from_value::<Project>(raw)
            .unwrap()
            .validate()
            .is_err()
    );
}

#[test]
fn binding_and_disabling_are_single_reversible_edits() {
    let source: Project = serde_json::from_value(saved()).unwrap();
    let mut project = Project::new("Revision");
    let mut empty = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    empty.id = source.nodes[1].id;
    let id = empty.id;
    assert!(empty.sync.contains_key(&Param::Attack));
    assert!(empty.sync.contains_key(&Param::Release));
    project.nodes.push(empty);
    let mut session = Session::new(project.clone()).unwrap();
    let command = Command::BindVstInstrument(
        id,
        source.nodes[1].vst_instrument.clone().unwrap(),
        Box::new(source.requirements[0].clone()),
    );
    session.execute(command.clone()).unwrap();
    let enabled = session.snapshot();
    assert!(!enabled.node(id).unwrap().disabled);
    assert!(enabled.node(id).unwrap().sync.is_empty());
    for key in [Param::Attack, Param::Release] {
        assert_eq!(enabled.base(Target::Node(id, key)), None);
    }
    assert!(
        !enabled
            .node(id)
            .unwrap()
            .controls
            .contains_key(&Param::Attack)
    );
    assert!(session.execute(command).is_err());
    session.execute(Command::SetDisabled(id, true)).unwrap();
    let disabled = session.snapshot();
    assert!(disabled.node(id).unwrap().disabled);
    assert_eq!(disabled.requirements, enabled.requirements);
    assert!(session.undo());
    assert_eq!(session.snapshot(), enabled);
    assert!(session.undo());
    assert_eq!(session.project(), &project);
    assert!(session.redo());
    assert!(session.redo());
    assert_eq!(session.snapshot(), disabled);
}

#[test]
fn binding_existing_midi_keeps_a_unique_route_and_rejects_ambiguous_audio_or_envelope_automation() {
    let source: Project = serde_json::from_value(saved()).unwrap();
    let mut project = Project::new("Reuse pattern");
    let mut keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    keys.id = source.nodes[1].id;
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let id = keys.id;
    let midi = Connection::new(&osc, Port::Out, &keys, 0);
    let audio = Connection::new(&keys, Port::Out, project.master(), 0);
    project.connections.extend([midi.clone(), audio.clone()]);
    project.nodes.extend([osc, keys]);
    let mut session = Session::new(project.clone()).unwrap();
    let mut layout = source.nodes[1].vst_instrument.clone().unwrap();
    let bind =
        |layout| Command::BindVstInstrument(id, layout, Box::new(source.requirements[0].clone()));
    assert!(
        session
            .execute(bind(layout.clone()))
            .unwrap_err()
            .to_string()
            .contains("output")
    );
    assert_eq!(session.project(), &project);
    layout.outputs.truncate(1);
    let port = Port::VstBus(layout.outputs[0].id);
    session
        .execute(Command::AddCurve(Target::Node(id, Param::Attack)))
        .unwrap();
    assert!(
        session
            .execute(bind(layout.clone()))
            .unwrap_err()
            .to_string()
            .contains("Attack")
    );
    session.undo();
    session.execute(bind(layout)).unwrap();
    assert_eq!(session.project().connections[0], midi);
    assert_eq!(session.project().connections[1].id, audio.id);
    assert_eq!(session.project().connections[1].port, port);
    assert!(session.undo());
    assert_eq!(session.project(), &project);
}

#[test]
fn disabling_a_soloed_hosted_instrument_does_not_silence_a_healthy_peer() {
    let mut project: Project = serde_json::from_value(saved()).unwrap();
    let peer = Node::new(NodeKind::Instrument, "Bass", 0., 0.);
    project.nodes.push(peer.clone());
    project.nodes[1].controls.insert(Param::Solo, 1.);
    assert!(project.audible(peer.id, Time::ZERO));
    assert!(!project.audible(project.nodes[1].id, Time::ZERO));
    project.nodes[1].disabled = false;
    assert!(!project.audible(peer.id, Time::ZERO));
}

fn rejected_route(project: &Project, from: &Node, port: Port, to: &Node) -> String {
    let mut session = Session::new(project.clone()).unwrap();
    let route = Connection::new(from, port, to, 0);
    let error = session.execute(Command::Connect(route)).unwrap_err();
    assert_eq!(session.project(), project);
    error.to_string()
}

#[test]
fn a_duplicate_route_names_the_numbered_vst_output() {
    let project: Project = serde_json::from_value(saved()).unwrap();
    let error = rejected_route(
        &project,
        &project.nodes[1],
        project.connections[1].port,
        project.master(),
    );
    assert!(
        error.contains("2 · Snare → Master input 1. This route already exists."),
        "{error}"
    );
    assert!(!error.contains("VstBus"));
}

#[test]
fn a_self_link_names_the_numbered_vst_output() {
    let project: Project = serde_json::from_value(saved()).unwrap();
    let drums = &project.nodes[1];
    let error = rejected_route(&project, drums, project.connections[1].port, drums);
    assert!(
        error.contains("2 · Snare → Drums input 1.") && error.contains("self-link"),
        "{error}"
    );
    assert!(!error.contains("VstBus"));
}

#[test]
fn an_unknown_vst_output_and_a_standard_port_have_readable_errors() {
    let project: Project = serde_json::from_value(saved()).unwrap();
    let drums = &project.nodes[1];
    let unknown = rejected_route(&project, drums, Port::VstBus(Id::new()), project.master());
    assert!(
        unknown.contains("Missing output → Master input 1."),
        "{unknown}"
    );
    let standard = rejected_route(&project, drums, Port::Out, project.master());
    assert!(
        standard.contains("Drums Out → Master input 1."),
        "{standard}"
    );
}

#[test]
fn an_unnamed_output_keeps_its_number_in_routing_errors() {
    let mut project: Project = serde_json::from_value(saved()).unwrap();
    project.nodes[1].vst_instrument.as_mut().unwrap().outputs[1]
        .name
        .clear();
    let error = rejected_route(
        &project,
        &project.nodes[1],
        project.connections[1].port,
        project.master(),
    );
    assert!(error.contains("Output 2 → Master input 1."), "{error}");
}
