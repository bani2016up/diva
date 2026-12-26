use diva_domain::{
    Command, Division, Effect, Node, NodeKind, Param, Project, Session, Target, Time,
};

fn parameter(key: &str) -> Param {
    serde_json::from_value(key.into()).unwrap()
}

#[test]
fn multiband_has_stable_band_targets_and_tempo_defaults() {
    let effect: Effect = serde_json::from_value("multiband-dynamics".into()).unwrap();
    let node = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.);
    let id = node.id;
    assert_eq!(effect.info().name, "Multiband Dynamics");
    assert_eq!(effect.selector(), Some(17));
    assert_eq!(
        Effect::from_selector(effect.selector().unwrap()),
        Some(effect)
    );

    for band in ["Low", "Mid", "High"] {
        for role in ["Attack", "Release"] {
            let key = parameter(&format!("multiband{band}{role}"));
            assert_eq!(node.sync[&key], key.timing().unwrap().default);
            for &division in Division::ALL {
                for bpm in [40., 240.] {
                    let free = key.physical(division.fraction(), true, bpm).unwrap();
                    assert!(key.spec().accepts(free));
                }
            }
        }
        let bypass = parameter(&format!("multiband{band}Bypass"));
        assert!(bypass.stepped());
        assert_eq!(node.controls[&bypass], 0.);
        for direction in ["Up", "Down"] {
            let ratio = parameter(&format!("multiband{band}{direction}Ratio"));
            assert!(!ratio.stepped());
            assert_eq!(node.controls[&ratio], 1.);
        }
    }

    let low = Target::Node(id, parameter("multibandLowDownRatio"));
    let mid = Target::Node(id, parameter("multibandMidDownRatio"));
    let crossover = Target::Node(id, parameter("multibandLowerCrossover"));
    let mut session = Session::new(Project::new("Multiband automation")).unwrap();
    session.execute(Command::AddNode(node)).unwrap();
    session.execute(Command::AddCurve(low)).unwrap();
    session
        .execute(Command::SetPoint(low, Time::ONE, 4.))
        .unwrap();
    session.execute(Command::SetValue(crossover, 460.)).unwrap();

    assert_eq!(session.project().value(low, Time::ONE), Some(4.));
    assert_eq!(session.project().value(mid, Time::ONE), Some(1.));
    assert!(session.undo());
    assert_eq!(session.project().value(crossover, Time::ONE), Some(180.));
    assert!(session.redo());

    let modulate: Vec<_> = session.project().modulation_targets(id).collect();
    for target in [
        low,
        mid,
        crossover,
        Target::Node(id, parameter("multibandHighAttack")),
    ] {
        assert!(modulate.contains(&target));
    }
    assert!(!modulate.contains(&Target::Node(id, parameter("multibandHighBypass"))));

    let encoded = serde_json::to_vec(session.project()).unwrap();
    let decoded: Project = serde_json::from_slice(&encoded).unwrap();
    decoded.validate().unwrap();
    assert_eq!(&decoded, session.project());
}

#[test]
fn multiband_registration_preserves_existing_splitter_selections() {
    let node = Node::new(NodeKind::Splitter, "Existing Splitter", 0., 0.);
    let mut encoded = serde_json::to_value(node).unwrap();
    encoded["controls"]["effect"] = 4.into();
    encoded["controls"]
        .as_object_mut()
        .unwrap()
        .retain(|key, _| !key.starts_with("multiband"));
    encoded["sync"]
        .as_object_mut()
        .unwrap()
        .retain(|key, _| !key.starts_with("multiband"));
    let node: Node = serde_json::from_value(encoded).unwrap();
    assert_eq!(
        Effect::from_value(node.controls[&Param::Effect]),
        Some(Effect::Saturator)
    );
    let attack = parameter("multibandLowAttack");
    assert!(node.controls.contains_key(&attack));
    assert_eq!(node.sync[&attack], attack.timing().unwrap().default);
    let mut project = Project::new("Migrated Splitter");
    let target = Target::Node(node.id, attack);
    project.nodes.push(node);
    let mut session = Session::new(project).unwrap();
    session.execute(Command::SetValue(target, 6.)).unwrap();
    let bytes = serde_json::to_vec(session.project()).unwrap();
    let reopened: Project = serde_json::from_slice(&bytes).unwrap();
    assert!(!reopened.synced(target));
    assert_eq!(reopened.value(target, Time::ZERO), Some(6.));
    reopened.validate().unwrap();
}
