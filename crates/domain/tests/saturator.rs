use diva_domain::*;

#[test]
fn saturator_schema_one_recall_keeps_selector_drive_mix_and_curves() {
    let mut project = Project::new("Previous session");
    for kind in [NodeKind::Effect(Effect::Saturator), NodeKind::Splitter] {
        let mut node = Node::new(kind, "Drive", 0., 0.);
        if kind == NodeKind::Splitter {
            node.controls.insert(Param::Effect, 4.);
            let mut effect = Curve::new(Target::Node(node.id, Param::Effect), 4.);
            effect.points.push(Point::new(Time::ONE, 2.));
            project.curves.push(effect);
        }
        node.controls.insert(Param::Drive, 17.);
        node.controls.insert(Param::SaturatorMix, 26.);
        let mut mix = Curve::new(Target::Node(node.id, Param::SaturatorMix), 26.);
        mix.points.push(Point::new(Time::ONE, 70.));
        project.curves.push(mix);
        project.nodes.push(node);
    }
    let mut old = serde_json::to_value(&project).unwrap();
    for node in &mut old["nodes"].as_array_mut().unwrap()[1..] {
        node["controls"]
            .as_object_mut()
            .unwrap()
            .retain(|k, _| !k.starts_with("saturator") || k == "saturatorMix");
    }
    let loaded: Project = serde_json::from_value(old.clone()).unwrap();
    loaded.validate().unwrap();
    assert_eq!(loaded, project);
    assert_eq!(Effect::from_selector(4), Some(Effect::Saturator));
    for node in &loaded.nodes[1..] {
        let values = serde_json::to_value(&node.controls).unwrap();
        assert_eq!(values["saturatorCurve"], 0.);
        assert_eq!(values["saturatorOutput"], 0.);
        assert_eq!(values["saturatorBand"], 0.);
        assert_eq!(values["saturatorQuality"], 0.);
        assert_eq!(node.controls[&Param::Drive], 17.);
        let target = Target::Node(node.id, Param::SaturatorMix);
        assert_eq!(loaded.value(target, Time::new(1, 2)), Some(48.));
    }
    for key in ["drive", "saturatorMix"] {
        let mut broken = old.clone();
        broken["nodes"][1]["controls"]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
        assert!(
            serde_json::from_value::<Project>(broken)
                .unwrap()
                .validate()
                .is_err()
        );
    }
}
