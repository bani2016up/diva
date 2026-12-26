use diva_domain::{
    Command, Division, Effect, Node, NodeKind, Param, Project, Session, Target, Time,
};

fn param(key: &str) -> Param {
    serde_json::from_value(format!("phaser{key}").into()).unwrap()
}

#[test]
fn phaser_has_one_library_identity_and_legacy_splitter_defaults() {
    let effect: Effect = serde_json::from_value("phaser".into()).unwrap();
    assert_eq!(effect.info().name, "Phaser");
    assert_eq!(effect.selector(), Some(18));
    assert_eq!(Effect::from_selector(18), Some(effect));
    assert_eq!(Effect::from_selector(17), Some(Effect::MultibandDynamics));

    let rate = param("Rate");
    let node = Node::new(NodeKind::Effect(effect), "Phaser", 0., 0.);
    assert_eq!(node.sync[&rate].parts(), (1, 1));
    for tempo in [40., 240.] {
        for &division in Division::ALL {
            let hz = rate.physical(division.fraction(), true, tempo).unwrap();
            assert!(rate.spec().accepts(hz));
        }
    }

    let mut old = Node::new(NodeKind::Splitter, "Existing Splitter", 0., 0.);
    old.controls.insert(Param::Effect, 4.);
    old.controls.retain(|key, _| !effect.params().contains(key));
    old.sync.retain(|key, _| !effect.params().contains(key));
    let migrated: Node = serde_json::from_value(serde_json::to_value(old).unwrap()).unwrap();
    assert_eq!(migrated.controls[&Param::Effect], 4.);
    assert_eq!(migrated.sync[&rate].parts(), (1, 1));
}

#[test]
fn phaser_position_is_modulatable_and_persists_automation_with_free_rate() {
    let effect: Effect = serde_json::from_value("phaser".into()).unwrap();
    let node = Node::new(NodeKind::Effect(effect), "Phaser", 0., 0.);
    let target = |key| Target::Node(node.id, key);
    let sweep = target(param("Sweep"));
    let stages = target(param("Stages"));
    let position = target(param("Position"));
    let rate = target(param("Rate"));
    let mut session = Session::new(Project::new("Manual sweep")).unwrap();
    session.execute(Command::AddNode(node)).unwrap();
    assert!(
        session
            .project()
            .modulation_targets(position.owner())
            .any(|t| t == position)
    );
    assert!(
        !session
            .project()
            .modulation_targets(position.owner())
            .any(|t| t == sweep || t == stages)
    );

    session.execute(Command::SetValue(sweep, 1.)).unwrap();
    session.execute(Command::SetValue(stages, 2.)).unwrap();
    session.execute(Command::SetValue(rate, 0.72)).unwrap();
    assert!(!session.project().synced(rate));
    assert!(session.undo());
    assert!(session.project().synced(rate));
    assert!(session.redo());

    session.execute(Command::AddCurve(position)).unwrap();
    session
        .execute(Command::SetPoint(position, Time::ONE, 90.))
        .unwrap();
    let reopened: Project =
        serde_json::from_value(serde_json::to_value(session.project()).unwrap()).unwrap();
    reopened.validate().unwrap();
    assert_eq!(&reopened, session.project());
    assert_eq!(reopened.value(position, Time::ONE), Some(90.));
    assert_eq!(reopened.value(rate, Time::ZERO), Some(0.72));
}
