use diva_domain::{
    Command, Division, Effect, Node, NodeKind, Param, Project, Session, Target, Time,
};

fn param(prefix: &str, role: &str) -> Param {
    serde_json::from_value(format!("{prefix}{role}").into()).unwrap()
}

#[test]
fn flanger_variants_keep_separate_keys_and_musical_timing() {
    let split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let id = split.id;
    let mut session = Session::new(Project::new("Flanger automation")).unwrap();
    session.execute(Command::AddNode(split)).unwrap();
    let mut positions = Vec::new();
    for (offset, (identity, prefix)) in [
        ("flanger", "flanger"),
        ("through-zero-flanger", "throughZeroFlanger"),
    ]
    .into_iter()
    .enumerate()
    {
        let fx: Effect = serde_json::from_value(identity.into()).unwrap();
        assert_eq!(fx.selector(), Some(18 + offset));
        assert_eq!(Effect::from_selector(18 + offset), Some(fx));
        let base = param(prefix, "BaseDelay");
        let depth = param(prefix, "Depth");
        let rate = param(prefix, "Rate");
        let position = param(prefix, "Position");
        let expected = [
            base,
            depth,
            rate,
            param(prefix, "StereoPhase"),
            param(prefix, "Feedback"),
            param(prefix, "Mix"),
            param(prefix, "SweepMode"),
            position,
        ];
        assert_eq!(fx.params(), &expected);
        let node = Node::new(NodeKind::Effect(fx), fx.info().name, 0., 0.);
        for key in [base, rate] {
            assert_eq!(node.sync[&key], key.timing().unwrap().default);
            let default = node.sync[&key].fraction();
            let slow = key.physical(default, true, 80.).unwrap();
            let fast = key.physical(default, true, 160.).unwrap();
            assert!(key.spec().accepts(slow) && key.spec().accepts(fast));
            assert_eq!(
                if key == base {
                    slow / fast
                } else {
                    fast / slow
                },
                2.
            );
        }
        for bpm in [40., 240.] {
            for division in base.sync_divisions() {
                let ms = base.physical(division.fraction(), true, bpm).unwrap();
                assert!(base.spec().accepts(ms));
            }
        }
        let target = Target::Node(id, base);
        let too_long = Division::try_from([1, 4]).unwrap();
        assert!(
            session
                .execute(Command::SetDivision(target, too_long))
                .is_err()
        );
        assert_eq!(
            session.project().base_division(target),
            Some(node.sync[&base])
        );
        let target = Target::Node(id, position);
        assert!(fx.owns(target));
        assert!(!position.stepped());
        session.execute(Command::AddCurve(target)).unwrap();
        session
            .execute(Command::SetPoint(
                target,
                Time::ONE,
                90. - 30. * offset as f64,
            ))
            .unwrap();
        positions.push(target);
    }
    let [classic, through_zero] = positions.try_into().unwrap();
    assert_eq!(session.project().value(classic, Time::ONE), Some(90.));
    assert_eq!(session.project().value(through_zero, Time::ONE), Some(60.));
    assert!(session.undo());
    assert_eq!(session.project().value(through_zero, Time::ONE), Some(0.));
    assert!(session.redo());

    let encoded = serde_json::to_vec(session.project()).unwrap();
    let decoded: Project = serde_json::from_slice(&encoded).unwrap();
    decoded.validate().unwrap();
    assert_eq!(&decoded, session.project());
}

#[test]
fn old_splitters_keep_their_saved_choice_and_gain_synced_flanger_defaults() {
    let mut encoded = serde_json::to_value(Node::new(NodeKind::Splitter, "Pair", 0., 0.)).unwrap();
    encoded["controls"]["effect"] = 17.into();
    for field in ["controls", "sync"] {
        encoded[field]
            .as_object_mut()
            .unwrap()
            .retain(|key, _| !key.starts_with("flanger") && !key.starts_with("throughZeroFlanger"));
    }
    let split: Node = serde_json::from_value(encoded).unwrap();
    assert_eq!(
        Effect::from_value(split.controls[&Param::Effect]),
        Some(Effect::MultibandDynamics)
    );
    let id = split.id;
    let base = param("throughZeroFlanger", "BaseDelay");
    let target = Target::Node(id, base);
    let default = split.sync[&base];
    let mut project = Project::new("Existing Splitter");
    project.nodes.push(split);
    let mut session = Session::new(project).unwrap();
    assert_eq!(session.project().base_division(target), Some(default));
    session.execute(Command::SetValue(target, 6.)).unwrap();
    assert!(session.project().base_division(target).is_none());
    assert!(session.undo());
    assert_eq!(session.project().base_division(target), Some(default));
    session
        .execute(Command::SetDivision(
            target,
            Division::try_from([1, 128]).unwrap(),
        ))
        .unwrap();
    let encoded = serde_json::to_vec(session.project()).unwrap();
    let reopened: Project = serde_json::from_slice(&encoded).unwrap();
    reopened.validate().unwrap();
    assert_eq!(&reopened, session.project());
}
