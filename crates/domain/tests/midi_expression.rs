use diva_domain::{Command, ExpressionLane, ExpressionPoint, Pattern, Project, Session, Time};

#[test]
fn midi_expression_edits_replace_one_point_and_support_undo_redo() {
    let pattern = Pattern::new("Phrase", Time::ONE);
    let id = pattern.id;
    let mut session = Session::new(Project::new("Expression")).unwrap();
    session.execute(Command::AddPattern(pattern)).unwrap();
    let mut bend = ExpressionPoint {
        lane: ExpressionLane::PitchBend,
        time: Time::new(1, 4),
        value: 8192,
    };
    session
        .execute(Command::SetExpressionPoint(id, bend))
        .unwrap();
    bend.value = 14000;
    session
        .execute(Command::SetExpressionPoint(id, bend))
        .unwrap();
    assert_eq!(session.project().pattern(id).unwrap().expression, [bend]);
    assert!(session.undo());
    assert_eq!(
        session.project().pattern(id).unwrap().expression[0].value,
        8192
    );
    assert!(session.redo());
    assert_eq!(session.project().pattern(id).unwrap().expression, [bend]);

    for invalid in [
        ExpressionPoint {
            value: 16384,
            ..bend
        },
        ExpressionPoint {
            time: Time::ONE,
            ..bend
        },
        ExpressionPoint {
            lane: ExpressionLane::NotePressure(128),
            value: 64,
            ..bend
        },
    ] {
        assert!(
            session
                .execute(Command::SetExpressionPoint(id, invalid))
                .is_err()
        );
    }
    assert_eq!(session.project().pattern(id).unwrap().expression, [bend]);
    session
        .execute(Command::DeleteExpressionPoint(id, bend.lane, bend.time))
        .unwrap();
    assert!(session.project().pattern(id).unwrap().expression.is_empty());
    assert!(session.undo());
    assert_eq!(session.project().pattern(id).unwrap().expression, [bend]);
}

#[test]
fn midi_expression_is_optional_in_old_projects_and_copies_with_an_independent_pattern() {
    use diva_domain::{Node, NodeKind, Placement};
    let mut project = Project::new("Expression");
    let oscillator = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let mut pattern = Pattern::new("Phrase", Time::ONE);
    let id = pattern.id;
    let legacy = serde_json::to_value(&pattern).unwrap();
    assert!(legacy.get("expression").is_none());
    assert_eq!(serde_json::from_value::<Pattern>(legacy).unwrap(), pattern);
    let control = ExpressionPoint {
        lane: ExpressionLane::Modulation,
        time: Time::new(1, 4),
        value: 80,
    };
    pattern.expression.push(control);
    let first = Placement::new(oscillator.id, &pattern, Time::ZERO);
    let second = Placement::new(oscillator.id, &pattern, Time::ONE);
    let second_id = second.id;
    project.placements.extend([first, second]);
    project.patterns.push(pattern);
    project.nodes.push(oscillator);
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::MakeIndependent(second_id))
        .unwrap();
    let independent = session.project().placement(second_id).unwrap().pattern;
    assert_ne!(independent, id);
    assert_eq!(
        session.project().pattern(independent).unwrap().expression,
        [control]
    );
    session
        .execute(Command::DeleteExpressionPoint(
            independent,
            control.lane,
            control.time,
        ))
        .unwrap();
    assert_eq!(session.project().pattern(id).unwrap().expression, [control]);
}
