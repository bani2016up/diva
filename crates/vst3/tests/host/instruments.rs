use super::{LIVE, Scan};
use diva_domain::{Command, Connection, Id, Node, NodeKind, Port, Project, Session};
use diva_storage::{MANIFEST, ProjectFiles};
use std::sync::Arc;

fn catalog(scan: &Scan) -> Arc<Scan> {
    Arc::new(Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    })
}

fn bound(scan: &Scan, class: usize) -> (Project, Id) {
    let source = &scan.classes[class];
    let node = Node::new(NodeKind::Instrument, &source.class.name, 480., 0.);
    let id = node.id;
    let bind = scan
        .bind_instrument(&source.class.id, id, LIVE.sample_rate, LIVE.max_frames)
        .unwrap();
    let mut session = Session::new(Project::new("Studio")).unwrap();
    session
        .execute(Command::Compound(vec![Command::AddNode(node), bind]))
        .unwrap();
    let mut project = session.project().clone();
    let instrument = project.node(id).unwrap();
    let connections = instrument
        .output_ports()
        .map(|port| Connection::new(instrument, port, project.master(), 0))
        .collect::<Vec<_>>();
    project.connections.extend(connections);
    project.validate().unwrap();
    (project, id)
}

pub(super) fn bindings(scan: &Scan) {
    let (project, id) = bound(scan, 1);
    let layout = project.node(id).unwrap().vst_instrument.as_ref().unwrap();
    assert_eq!(
        layout
            .outputs
            .iter()
            .map(|o| o.name.as_str())
            .collect::<Vec<_>>(),
        ["Kick", "Snare", "Overheads"]
    );
    for (index, bus) in layout.outputs.iter().enumerate() {
        assert_eq!(
            (bus.index, bus.channels, bus.arrangement),
            (index as u32, 2, 3)
        );
        assert_eq!(project.connections[index].port, Port::VstBus(bus.id));
    }
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(scan));
    let report = files.check(&project);
    assert!(report.is_ready(), "{:?}", report.issues);
    assert_eq!(report.instruments[&id], scan.classes[1]);
    let temp = tempfile::tempdir().unwrap();
    files.save_as(&project, temp.path(), "Kit").unwrap();
    assert!(files.check(&project).is_ready());
    let root = files.root().unwrap();
    let text = std::fs::read_to_string(root.join(MANIFEST)).unwrap();
    assert!(!text.contains(scan.classes[1].module.to_str().unwrap()));
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 1);
    let (mut reopened, restored) = ProjectFiles::open(root).unwrap();
    assert_eq!(restored, project);
    assert!(!reopened.check(&restored).is_ready());
    reopened.set_vst_scan(catalog(scan));
    assert!(reopened.check(&restored).is_ready());
    for corrupt in ["indices", "channels", "name", "state"] {
        let mut bad = project.clone();
        let buses = &mut bad.nodes[1].vst_instrument.as_mut().unwrap().outputs;
        match corrupt {
            "indices" => buses.swap(0, 2),
            "channels" => {
                buses[0].channels = 1;
                buses[0].arrangement = 1 << 19;
            }
            "name" => buses[0].name = "Replacement".into(),
            _ => bad.requirements[0].state = Some("corrupt".into()),
        }
        let report = reopened.check(&bad);
        assert!(report.instruments.is_empty());
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].nodes, [id]);
        assert!(
            report.issues[0].reason.contains(if corrupt == "state" {
                "state"
            } else {
                "layout"
            }),
            "{:?}",
            report.issues
        );
    }
    let mut duplicates = Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    };
    duplicates.classes.push(scan.classes[1].clone());
    assert!(
        duplicates
            .bind_instrument(&scan.classes[1].class.id, Id::new(), 48000, 128)
            .is_err()
    );
    reopened.set_vst_scan(Arc::new(duplicates));
    assert!(
        reopened.check(&project).issues[0]
            .reason
            .contains("Multiple")
    );
    assert!(
        scan.bind_instrument(&scan.classes[2].class.id, Id::new(), 48000, 128)
            .is_err()
    );
    eprintln!("Verified VST3 Instrument binding, saved bus identity and incompatible layouts");
}
