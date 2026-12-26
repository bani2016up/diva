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
