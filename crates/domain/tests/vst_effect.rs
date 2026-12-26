use diva_domain::{
    Command, Connection, Node, NodeKind, Param, Port, Project, Requirement, Session, VstEffect,
    VstEffectBus,
};

fn layout() -> VstEffect {
    VstEffect {
        input: VstEffectBus {
            index: 0,
            name: "Main input".into(),
            channels: 2,
            arrangement: 3,
        },
        output: VstEffectBus {
            index: 0,
            name: "Main output".into(),
            channels: 2,
            arrangement: 3,
        },
    }
}

#[test]
fn effect_keeps_its_routes_bypass_and_requirement_when_disabled() {
    let source = Node::new(NodeKind::AudioPlayer, "Player", 0., 0.);
    let fx = Node::new(NodeKind::VstEffect, "Insert", 200., 0.);
    let id = fx.id;
    let project = Project::new("Insert routing");
    let cable_in = Connection::new(&source, Port::Out, &fx, 0);
    let cable_out = Connection::new(&fx, Port::Out, project.master(), 0);
    let requirement = Requirement {
        kind: "VST3".into(),
        product_id: "44495641565354335445535400000003".into(),
        name: "Echo".into(),
        vendor: "Diva Tests".into(),
        version: "0.1.0".into(),
        nodes: vec![id],
        state: Some("effect state".into()),
    };
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::AddNode(source),
            Command::AddNode(fx),
            Command::BindVstEffect(id, layout(), Box::new(requirement.clone())),
            Command::Connect(cable_in.clone()),
            Command::Connect(cable_out.clone()),
        ]))
        .unwrap();
    session.execute(Command::SetDisabled(id, true)).unwrap();
    let disabled = session.project();
    let node = disabled.node(id).unwrap();
    assert!(node.disabled);
    assert_eq!(node.controls[&Param::Bypass], 0.);
    assert_eq!(node.vst_effect.as_deref(), Some(&layout()));
    assert_eq!(disabled.vst_node(&requirement), Some(node));
    assert_eq!(disabled.vst_requirement(id), Some(&requirement));
    assert_eq!(disabled.connections, [cable_in, cable_out]);
    let json = serde_json::to_string(disabled).unwrap();
    let reopened: Project = serde_json::from_str(&json).unwrap();
    reopened.validate().unwrap();
    assert_eq!(&reopened, disabled);
    let mut wrong_role = reopened.clone();
    wrong_role
        .nodes
        .iter_mut()
        .find(|node| node.id == id)
        .unwrap()
        .kind = NodeKind::Instrument;
    assert!(wrong_role.validate().is_err());
    let mut bad_layout = reopened;
    bad_layout
        .nodes
        .iter_mut()
        .find(|node| node.id == id)
        .unwrap()
        .vst_effect
        .as_mut()
        .unwrap()
        .input
        .channels = 6;
    assert!(bad_layout.validate().is_err());
}
