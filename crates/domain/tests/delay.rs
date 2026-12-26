use diva_domain::{Division, Effect, Node, NodeKind, Param, Project, Session};

#[test]
fn old_delay_and_splitter_get_wet_only_jump_defaults() {
    for kind in [NodeKind::Effect(Effect::Delay), NodeKind::Splitter] {
        let node = Node::new(kind, "Old delay", 0., 0.);
        let mut prior = serde_json::to_value(node).unwrap();
        let controls = prior["controls"].as_object_mut().unwrap();
        controls.retain(|key, _| !key.contains("elay"));
        controls.insert("time".into(), 231.375.into());
        controls.insert("feedback".into(), 37.5.into());
        if kind == NodeKind::Splitter {
            controls.insert("effect".into(), 2.into());
        }
        prior.as_object_mut().unwrap().remove("sync");
        let node: Node = serde_json::from_value(prior).unwrap();
        let saved = serde_json::to_value(&node).unwrap();
        assert_eq!(saved["controls"]["delayMix"], 100.);
        assert_eq!(saved["controls"]["delayTransition"], 0.);
        assert_eq!(node.controls[&Param::Time], 231.375);
        assert_eq!(node.controls[&Param::Feedback], 37.5);
        assert!(node.sync.is_empty());
        let mut project = Project::new("Legacy delay");
        project.nodes.push(node);
        Session::new(project).unwrap();
    }
}

#[test]
fn new_delay_algorithms_have_distinct_saved_choices_and_sync_by_default() {
    let ids = [
        "delay",
        "tape-delay",
        "diffuse-delay",
        "rhythm-delay",
        "lofi-delay",
    ];
    for name in ids {
        let kind: Effect = serde_json::from_value(name.into()).unwrap();
        let index = kind.selector().unwrap();
        assert_eq!(Effect::from_selector(index), Some(kind));
        assert_eq!(serde_json::to_value(kind).unwrap(), name);
        let node = Node::new(NodeKind::Effect(kind), name, 0., 0.);
        assert_eq!(node.sync.len(), 3);
        for (&key, &division) in &node.sync {
            let timing = key.timing().unwrap();
            assert_eq!(timing.default, division);
            for &division in Division::ALL {
                for bpm in [40., 240.] {
                    let free = timing.unit.resolve(Some(division), 0., bpm);
                    assert!(
                        key.spec().accepts(free),
                        "{key:?} {division:?} {bpm} → {free}"
                    );
                }
            }
        }
        let mut project = Project::new(name);
        project.nodes.push(node);
        Session::new(project).unwrap();
    }
}
