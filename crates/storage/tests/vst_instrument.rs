use diva_domain::{
    Command, Connection, Id, Node, NodeKind, Port, Project, Requirement, Session, VstBus,
    VstInstrument,
};
use diva_storage::{MANIFEST, ProjectFiles};

fn missing() -> (Project, Id) {
    let node = Node::new(NodeKind::Instrument, "Absent", 12., 120.);
    let id = node.id;
    let layout = VstInstrument {
        outputs: vec![VstBus {
            id: Id::new(),
            index: 0,
            name: "Output".into(),
            channels: 2,
            arrangement: 3,
        }],
    };
    let mut session = Session::new(Project::new("After relocation")).unwrap();
    let cable = Connection::new(
        &node,
        Port::VstBus(layout.outputs[0].id),
        session.project().master(),
        0,
    );
    session
        .execute(Command::Compound(vec![
            Command::AddNode(node),
            Command::BindVstInstrument(
                id,
                layout,
                Box::new(Requirement {
                    kind: "VST3".into(),
                    product_id: "44495641565354335445535400000002".into(),
                    name: "Drums".into(),
                    vendor: "Diva".into(),
                    version: "1".into(),
                    state: Some("unavailable".into()),
                    nodes: vec![id],
                }),
            ),
            Command::Connect(cable),
        ]))
        .unwrap();
    (session.project().clone(), id)
}

#[test]
fn report_unresolved_instrument_without_losing_its_state_or_ports() {
    let (active, id) = missing();
    let files = ProjectFiles::scratch();
    let report = files.check(&active);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].nodes, [id]);
    assert!(
        report.issues[0].reason.contains("not installed"),
        "{:?}",
        report.issues
    );
}

#[test]
fn skip_disabled_instrument_only_and_preserve_everything_across_save_as() {
    let (active, id) = missing();
    let mut files = ProjectFiles::scratch();
    let mut session = Session::new(active.clone()).unwrap();
    session.execute(Command::SetDisabled(id, true)).unwrap();
    let disabled = session.project();
    let report = files.check(disabled);
    assert!(report.is_ready(), "{:?}", report.issues);
    let temp = tempfile::tempdir().unwrap();
    files.save_as(disabled, temp.path(), "Silent").unwrap();
    assert_eq!(std::fs::read_dir(files.root().unwrap()).unwrap().count(), 1);
    let path = files.root().unwrap().join(MANIFEST);
    let (opened, mut restored) = ProjectFiles::open(&path).unwrap();
    assert_eq!(restored, *disabled);
    assert_eq!(restored.requirements, active.requirements);
    assert_eq!(restored.connections, active.connections);
    assert!(opened.check(&restored).is_ready());
    let mut other = restored.requirements[0].clone();
    other.kind = "Other".into();
    restored.requirements.push(other);
    let report = opened.check(&restored);
    assert_eq!(report.issues.len(), 1);
    assert!(report.issues[0].reason.contains("Other"));
}
