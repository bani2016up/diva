use diva_domain::{Command::*, *};

fn arrangement() -> (Session, Target) {
    let mut p = Project::new("Break");
    let target = Target::Node(p.master().id, Param::Volume);
    let mut lane = Curve::new(target, 0.);
    lane.points.extend([
        Point::new(Time::bars(2), -12.),
        Point::new(Time::bars(3), -5.),
        Point::new(Time::bars(3), -23.),
        Point::new(Time::bars(6), -10.),
        Point::new(Time::bars(10), -20.),
        Point::new(Time::bars(11), -8.),
        Point::new(Time::bars(11), -14.),
        Point::new(Time::bars(16), -3.),
    ]);
    for (i, bend) in [(0, 1.), (1, -0.75), (3, 0.8), (4, -0.7), (7, 0.9)] {
        lane.points[i].bend = bend;
    }
    p.curves.push(lane);
    (Session::new(p).unwrap(), target)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "{a} versus {b}");
}

#[test]
fn automation_passage_clips_bends_and_replaces_overlapping_jumps_without_changing_the_outside() {
    let (mut s, t) = arrangement();
    let before = s.snapshot();
    let source = &before.curves[0];
    let span = source.copy_passage(Time::ONE, Time::bars(5)).unwrap();
    assert_eq!(span.duration(), Time::bars(4));
    let start = Time::bars(8);
    s.execute(PastePassage(t, start, span)).unwrap();
    let after = s.snapshot();
    let lane = &after.curves[0];
    for i in 0..=17 * 240 {
        let at = Time::new(i, 240);
        let from = if (start..Time::bars(12)).contains(&at) {
            at - Time::bars(7)
        } else {
            at
        };
        close(lane.automated_value(at), source.automated_value(from));
    }
    let drop: Vec<_> = lane
        .points
        .iter()
        .filter(|p| p.time == Time::bars(10))
        .collect();
    assert_eq!(drop.len(), 2);
    assert_eq!((drop[0].value, drop[1].value), (-5., -23.));
    assert_ne!(drop[0].id, source.points[2].id);
    assert_eq!(lane.points[0].id, source.points[0].id);
    assert_eq!(
        lane.points.last().unwrap().id,
        source.points.last().unwrap().id
    );
    assert!(!lane.points.iter().any(|p| p.time == Time::bars(11)));
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    assert!(!s.can_undo());
    assert!(s.redo());
    assert_eq!(s.snapshot(), after);
    let round: Project = serde_json::from_slice(&serde_json::to_vec(s.project()).unwrap()).unwrap();
    round.validate().unwrap();
    assert_eq!(round, *after);
}

#[test]
fn automation_passage_moves_an_overlapping_interval_then_clears_an_interior_without_moving_song_time()
 {
    let (mut s, t) = arrangement();
    let before = s.snapshot();
    let start = Time::ONE;
    let end = Time::bars(5);
    s.execute(MovePassage(t, start, end, Time::bars(2)))
        .unwrap();
    let moved = s.snapshot();
    for i in 0..1000 {
        let at = Time::new(i, 64);
        if (Time::bars(2)..Time::bars(6)).contains(&at) {
            close(
                moved.value(t, at).unwrap(),
                before.value(t, at - Time::ONE).unwrap(),
            );
        } else if !(Time::ONE..Time::bars(6)).contains(&at) {
            close(moved.value(t, at).unwrap(), before.value(t, at).unwrap());
        }
    }
    for p in &before.curves[0].points[1..4] {
        assert!(
            moved.curves[0]
                .points
                .iter()
                .any(|q| q.id == p.id && q.time == p.time + Time::ONE)
        );
    }
    s.execute(ClearPassage(t, Time::bars(2), Time::bars(6)))
        .unwrap();
    let cleared = &s.project().curves[0];
    assert!(
        !cleared
            .points
            .iter()
            .any(|p| p.time > Time::bars(2) && p.time < Time::bars(6))
    );
    close(
        cleared.value(Time::bars(6)),
        before.value(t, Time::bars(6)).unwrap(),
    );
    assert!(s.undo() && s.undo());
    assert_eq!(s.snapshot(), before);
}

#[test]
fn automation_passage_rejects_bad_ranges_cross_target_and_out_of_song_edits_without_history() {
    let (mut s, t) = arrangement();
    let before = s.snapshot();
    let curve = &before.curves[0];
    assert!(curve.copy_passage(Time::ONE, Time::ONE).is_err());
    assert!(curve.copy_passage(Time::ONE, Time::ZERO).is_err());
    let span = curve.copy_passage(Time::ZERO, Time::bars(4)).unwrap();
    let node = Node::new(NodeKind::Instrument, "Other", 0., 0.);
    let other = Target::Node(node.id, Param::Volume);
    for cmd in [
        PastePassage(t, Time::bars(-1), span.clone()),
        PastePassage(t, Time::bars(33), span.clone()),
        MovePassage(t, Time::ZERO, Time::bars(4), Time::bars(33)),
        ClearPassage(t, Time::bars(-1), Time::bars(2)),
        ClearPassage(t, Time::ZERO, Time::bars(40)),
        Compound(vec![
            AddNode(node),
            AddCurve(other),
            PastePassage(other, Time::ZERO, span),
        ]),
    ] {
        assert!(s.execute(cmd).is_err());
        assert_eq!(s.snapshot(), before);
        assert!(!s.can_undo());
    }
}

#[test]
fn automation_passage_steps_hold_until_the_destination_end_and_leave_an_override_in_place() {
    let mut p = Project::new("Steps");
    let n = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let target = Target::Node(n.id, Param::Mute);
    p.nodes.push(n);
    let mut lane = Curve::new(target, 0.);
    lane.points
        .extend([Point::new(Time::ONE, 1.), Point::new(Time::bars(3), 0.)]);
    lane.override_value = Some(0.);
    p.curves.push(lane);
    let mut s = Session::new(p).unwrap();
    let span = s.project().curves[0]
        .copy_passage(Time::ZERO, Time::bars(2))
        .unwrap();
    s.execute(PastePassage(target, Time::bars(2), span))
        .unwrap();
    let curve = &s.project().curves[0];
    assert_eq!(curve.value(Time::bars(3)), 0.);
    assert_eq!(curve.automated_value(Time::bars(3)), 1.);
    assert_eq!(curve.automated_value(Time::bars(4)), 0.);
    assert!(curve.points.windows(2).all(|p| p[0].time < p[1].time));
}

#[test]
fn automation_passage_stepped_paste_before_the_first_point_leaves_the_earlier_hold_untouched() {
    let mut p = Project::new("Late steps");
    let n = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let target = Target::Node(n.id, Param::Mute);
    p.nodes.push(n);
    let mut lane = Curve::new(target, 0.);
    lane.points = vec![Point::new(Time::bars(5), 1.), Point::new(Time::bars(7), 0.)];
    p.curves.push(lane);
    let mut s = Session::new(p).unwrap();
    let span = s.project().curves[0]
        .copy_passage(Time::bars(7), Time::bars(8))
        .unwrap();
    s.execute(PastePassage(target, Time::bars(2), span))
        .unwrap();
    let curve = &s.project().curves[0];
    assert_eq!(curve.value(Time::ONE), 1.);
    assert_eq!(curve.value(Time::bars(2)), 0.);
    assert_eq!(curve.value(Time::bars(3)), 1.);
}

#[test]
fn automation_passage_duplicate_of_the_final_four_bars_extends_the_song_in_one_edit() {
    let (mut s, target) = arrangement();
    let before = s.snapshot();
    let span = before.curves[0]
        .copy_passage(Time::bars(28), Time::bars(32))
        .unwrap();
    s.execute(PastePassage(target, Time::bars(32), span))
        .unwrap();
    assert_eq!(s.project().length, Time::bars(36));
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
}

#[test]
fn automation_passage_clear_of_empty_music_preserves_the_base_point_and_redo() {
    let mut p = Project::new("Silent");
    let target = Target::Node(p.master().id, Param::Volume);
    p.curves.push(Curve::new(target, 0.));
    let before = p.clone();
    let mut s = Session::new(p).unwrap();
    s.execute(SetPoint(target, Time::ONE, -6.)).unwrap();
    assert!(s.undo());
    for (a, b) in [(0, 32), (2, 3)] {
        assert!(
            !s.execute(ClearPassage(target, Time::bars(a), Time::bars(b)))
                .unwrap()
        );
        assert_eq!(s.project(), &before);
        assert!(s.can_redo() && !s.can_undo());
    }
}

#[test]
fn automation_passage_move_preserves_the_first_real_point_id_on_both_lane_types() {
    for control in [Param::Mute, Param::Volume] {
        let mut p = Project::new("Moving");
        let n = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
        let target = Target::Node(
            if control == Param::Mute {
                n.id
            } else {
                p.master().id
            },
            control,
        );
        p.nodes.push(n);
        let mut lane = Curve::new(target, p.base(target).unwrap());
        let first = Point::new(Time::ONE, 1.);
        let id = first.id;
        lane.points.extend([first, Point::new(Time::bars(2), 0.)]);
        p.curves.push(lane);
        let mut s = Session::new(p).unwrap();
        s.execute(MovePassage(target, Time::ONE, Time::bars(2), Time::bars(4)))
            .unwrap();
        let pos = s
            .project()
            .curve(target)
            .unwrap()
            .points
            .iter()
            .find(|pt| pt.id == id)
            .map(|p| p.time);
        assert_eq!(pos, Some(Time::bars(4)), "{control:?}");
        s.execute(DeletePoint(target, id)).unwrap();
        assert!(s.undo());
    }
}

#[test]
fn automation_passage_validates_original_anchors_and_discards_only_edited_segments() {
    let (mut s, target) = arrangement();
    let clip = s.project().curves[0]
        .copy_passage(Time::ONE, Time::bars(5))
        .unwrap();
    s.execute(PastePassage(target, Time::bars(8), clip))
        .unwrap();
    let saved = s.snapshot();
    let retained = |p: &Project| {
        p.curves[0]
            .points
            .iter()
            .filter(|p| p.source.is_some())
            .count()
    };
    assert_eq!(retained(&saved), 2);
    let at = saved.curves[0]
        .points
        .iter()
        .position(|p| p.source.is_some())
        .unwrap();
    let id = saved.curves[0].points[at].id;
    let mut broken = (*saved).clone();
    broken.curves[0].points[at].source.as_mut().unwrap().end = Time::ONE;
    assert!(broken.validate().is_err());
    let mut broken = (*saved).clone();
    broken.curves[0].points[at].source.as_mut().unwrap().from += 0.1;
    assert!(broken.validate().is_err());
    for edit in [
        SetPoint(target, Time::bars(6), -11.),
        InsertPoint(target, Time::bars(7), -6.),
        MovePoint(target, id, Time::bars(5), -4.),
        BendSegment(target, id, 0.3),
        DeletePoint(target, id),
    ] {
        s.execute(edit).unwrap();
        assert_eq!(retained(s.project()), 1);
        assert!(s.undo());
        assert_eq!(s.snapshot(), saved);
    }
    let cut = s.project().curves[0]
        .copy_passage(Time::ZERO, Time::new(1, 2))
        .unwrap();
    s.execute(PastePassage(target, Time::bars(7), cut)).unwrap();
    assert_eq!(retained(s.project()), 3);
    let time = Time::new(31, 4);
    close(
        s.project().value(target, time).unwrap(),
        saved.value(target, time).unwrap(),
    );
}
