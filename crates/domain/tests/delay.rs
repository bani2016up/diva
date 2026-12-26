use diva_domain::{Division, Effect, Node, NodeKind, Param, Project, Session};
use serde_json::{Value, json};

fn read_legacy_delay(kind: NodeKind, controls: Value) -> Node {
    let mut prior = serde_json::to_value(Node::new(kind, "Old delay", 0., 0.)).unwrap();
    prior["controls"] = controls;
    prior.as_object_mut().unwrap().remove("sync");
    serde_json::from_value(prior).unwrap()
}

fn assert_legacy_delay_recall(node: Node) {
    let saved = serde_json::to_value(&node).unwrap();
    assert_eq!(saved["controls"]["delayMix"], 100.);
    assert_eq!(saved["controls"]["delayTransition"], 0.);
    assert_eq!(node.controls[&Param::Time], 231.375);
    assert_eq!(node.controls[&Param::Feedback], 37.5);
    for key in [Param::Time, Param::DelayRightTime, Param::DelayModRate] {
        assert!(!node.sync.contains_key(&key), "{key:?} should remain Free");
    }
    let mut project = Project::new("Legacy delay");
    project.nodes.push(node);
    Session::new(project).unwrap();
}

#[test]
fn old_delay_recalls_free_time_and_gets_wet_only_jump_defaults() {
    let node = read_legacy_delay(
        NodeKind::Effect(Effect::Delay),
        json!({
            "bypass": 0,
            "time": 231.375,
            "feedback": 37.5,
        }),
    );
    assert_legacy_delay_recall(node);
}

#[test]
fn old_splitter_keeps_delay_and_stored_flanger_free() {
    let node = read_legacy_delay(
        NodeKind::Splitter,
        json!({
            "effect": 2,
            "bypass": 0,
            "lowCut": 90,
            "highShelf": 0,
            "decay": 2.4,
            "reverbMix": 38,
            "time": 231.375,
            "feedback": 37.5,
            "threshold": -18,
            "ratio": 3,
            "drive": 6,
            "saturatorMix": 67,
            "flangerBaseDelay": 12.5,
        }),
    );
    assert_eq!(
        Effect::from_value(node.controls[&Param::Effect]),
        Some(Effect::Delay)
    );
    assert_eq!(node.controls[&Param::FlangerBaseDelay], 12.5);
    assert!(!node.sync.contains_key(&Param::FlangerBaseDelay));
    assert_eq!(
        node.sync[&Param::ThroughZeroFlangerBaseDelay].parts(),
        (1, 128)
    );
    assert_legacy_delay_recall(node);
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
