use diva_domain::{Curve, LoopRange, Param, Point, Project, Session, Target, Time};
use diva_engine::{AutomationTake, CaptureStamp};

fn at(frame: u64) -> CaptureStamp {
    CaptureStamp {
        frame,
        elapsed: frame,
        run: 1,
        rate: 48000,
    }
}

fn base() -> (Project, Target) {
    let mut p = Project::new("Touch");
    p.bpm = 120.;
    let t = Target::Node(p.master().id, Param::Volume);
    let mut lane = Curve::new(t, 0.);
    lane.points[0].bend = 0.87;
    lane.points.push(Point::new(Time::ONE, -27.));
    p.curves.push(lane);
    (p, t)
}

#[test]
fn automation_write_records_only_touched_frames_keeps_bends_and_has_one_undo() {
    let (p, t) = base();
    let mut take = AutomationTake::begin(&p, t, at(24000), -6.).unwrap();
    take.push(at(25200), -12.).unwrap();
    take.push(at(26400), -18.).unwrap();
    let mut s = Session::new(p.clone()).unwrap();
    let command = take.finish(at(36000)).unwrap();
    s.execute(command).unwrap();
    let new = s.project().clone();
    let lane = new.curve(t).unwrap();
    assert!(lane.override_value.is_none());
    assert!(
        !lane
            .points
            .iter()
            .any(|pt| pt.time == Time::new(25200, 96000))
    );
    for frame in [0, 1, 13221, 23999, 36000, 36001, 78100, 96000] {
        let tm = Time::new(frame, 96000);
        assert!(
            (new.value(t, tm).unwrap() - p.value(t, tm).unwrap()).abs() < 1e-8,
            "{frame}"
        );
    }
    for (f, v) in [(24000, -6.), (25200, -12.), (26400, -18.), (35999, -18.)] {
        assert!((new.value(t, Time::new(f, 96000)).unwrap() - v).abs() < 1e-8);
    }
    assert!(s.undo() && !s.can_undo());
    assert_eq!(s.project(), &p);
    assert!(s.redo());
    let saved = serde_json::to_string(s.project()).unwrap();
    let reopened: Project = serde_json::from_str(&saved).unwrap();
    reopened.validate().unwrap();
    assert_eq!(reopened, new);
}

#[test]
fn automation_write_holds_during_a_stall_collapses_same_frame_and_last_loop_pass_wins() {
    let (mut p, t) = base();
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ONE,
        end: Time::bars(2),
    };
    let event = |elapsed| CaptureStamp {
        frame: 96000 + elapsed % 96000,
        elapsed,
        ..at(0)
    };
    let mut take = AutomationTake::begin(&p, t, event(90000), -3.).unwrap();
    take.push(event(95000), -6.).unwrap();
    take.push(event(96000 * 6 + 12000), -12.).unwrap();
    take.push(event(96000 * 6 + 12000), -11.).unwrap();
    let mut s = Session::new(p.clone()).unwrap();
    s.execute(take.finish(event(96000 * 6 + 36000)).unwrap())
        .unwrap();
    for (f, v) in [
        (95999, -6.),
        (0, -6.),
        (11999, -6.),
        (12000, -11.),
        (35999, -11.),
        (36000, -6.),
        (90000, -6.),
    ] {
        assert_eq!(
            s.project().value(t, Time::new(96000 + f, 96000)),
            Some(v),
            "at {f}"
        );
    }
    assert_eq!(
        s.project().value(t, Time::bars(2)),
        p.value(t, Time::bars(2))
    );
    assert!(s.project().curve(t).unwrap().points.len() < 16);
    assert!(s.undo());
    assert_eq!(s.project(), &p);
}

#[test]
fn automation_write_creates_a_lane_and_cancels_mismatched_clocks_without_history() {
    let (mut p, t) = base();
    p.curves.clear();
    let mut take = AutomationTake::begin(&p, t, at(24000), -6.).unwrap();
    assert!(
        take.push(
            CaptureStamp {
                run: 2,
                ..at(26000)
            },
            -7.
        )
        .is_err()
    );
    let take = AutomationTake::begin(&p, t, at(24000), -6.).unwrap();
    let mut s = Session::new(p.clone()).unwrap();
    s.execute(take.finish(at(30000)).unwrap()).unwrap();
    assert_eq!(s.project().value(t, Time::new(24000, 96000)), Some(-6.));
    assert_eq!(s.project().value(t, Time::new(30000, 96000)), Some(0.));
    s.undo();
    assert_eq!(s.project(), &p);
}

#[test]
fn automation_write_preserves_held_steps_sync_and_rejects_excessive_gesture_data() {
    use diva_domain::{Division, Effect, Node, NodeKind};
    let (mut p, t) = base();
    let mut full = AutomationTake::begin(&p, t, at(0), 0.).unwrap();
    for frame in 1..4096 {
        full.push(at(frame), if frame % 2 == 0 { -5. } else { -10. })
            .unwrap();
    }
    assert!(full.push(at(4096), -10.).is_err());
    let fx = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    let time = Target::Node(fx.id, Param::Time);
    p.nodes.push(fx);
    let mut take = AutomationTake::begin(&p, time, at(20000), 0.25).unwrap();
    take.push(at(21000), 0.125).unwrap();
    assert!(take.push(at(21500), 0.17).is_err());
    let mut session = Session::new(p.clone()).unwrap();
    session.execute(take.finish(at(23000)).unwrap()).unwrap();
    let result = session.project();
    let lane = result.curve(time).unwrap();
    assert!(lane.synced && lane.stepped());
    for (f, v) in [(20000, 0.25), (20999, 0.25), (21000, 0.125), (22999, 0.125)] {
        assert_eq!(result.control_value(time, Time::new(f, 96000)), Some(v));
    }
    assert_eq!(
        result.value(time, Time::new(23000, 96000)),
        p.value(time, Time::new(23000, 96000))
    );
    assert!(
        lane.points
            .iter()
            .all(|pt| Division::from_fraction(pt.value).is_some())
    );
}

#[test]
fn automation_write_last_complete_loop_does_not_overflow_the_clock() {
    let (mut p, t) = base();
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::ONE,
    };
    let take = AutomationTake::begin(&p, t, at(0), -6.).unwrap();
    let mut s = Session::new(p).unwrap();
    let stamp = CaptureStamp {
        frame: u64::MAX % 96000,
        elapsed: u64::MAX,
        ..at(0)
    };
    s.execute(take.finish(stamp).unwrap()).unwrap();
    for frame in [0, 1, stamp.frame, 95999] {
        assert_eq!(
            s.project().value(t, Time::new(frame as i64, 96000)),
            Some(-6.)
        );
    }
}

#[test]
fn automation_write_replaces_only_the_inside_of_boundary_jumps_and_points_remain_editable() {
    use diva_domain::Command;
    let (mut p, t) = base();
    let (start, end) = (Time::new(1, 4), Time::new(1, 2));
    let lane = &mut p.curves[0];
    lane.points.splice(
        1..1,
        [
            Point::new(start, -10.),
            Point::new(start, -20.),
            Point::new(end, -21.),
            Point::new(end, -8.),
        ],
    );
    lane.points[4].bend = -0.75;
    lane.visible = false;
    lane.override_value = Some(-2.);
    let original = lane.clone();
    let mut take = AutomationTake::begin(&p, t, at(24000), -16.).unwrap();
    take.push(at(25200), -23.).unwrap();
    let mut session = Session::new(p.clone()).unwrap();
    session.execute(take.finish(at(48000)).unwrap()).unwrap();
    let lane = session.project().curve(t).unwrap();
    assert!(lane.visible && lane.override_value.is_none());
    assert_eq!(lane.id, original.id);
    assert_eq!(&lane.points[..2], &original.points[..2]);
    assert_eq!(&lane.points[lane.points.len() - 2..], &original.points[4..]);
    for (time, expected) in [(start, [-10., -16.]), (end, [-23., -8.])] {
        let boundary = lane
            .points
            .iter()
            .filter(|p| p.time == time)
            .map(|p| p.value)
            .collect::<Vec<_>>();
        assert_eq!(boundary, expected);
    }
    let interior = lane
        .points
        .iter()
        .find(|p| start < p.time && p.time < end)
        .unwrap()
        .id;
    let moved = Time::new(3, 8);
    session
        .execute(Command::MovePoint(t, interior, moved, -5.))
        .unwrap();
    assert_eq!(session.project().value(t, moved), Some(-5.));
    let copy = session
        .project()
        .curve(t)
        .unwrap()
        .copy_passage(start, end)
        .unwrap();
    session
        .execute(Command::PastePassage(t, Time::ONE, copy))
        .unwrap();
    assert_eq!(session.project().value(t, Time::new(9, 8)), Some(-5.));
    assert!(session.undo() && session.undo() && session.undo() && !session.can_undo());
    assert_eq!(session.project(), &p);
}

#[test]
fn automation_write_one_block_touch_changes_only_the_selected_eq_band_for_one_frame() {
    use diva_domain::{Effect, EqBand, Node, NodeKind};
    let (mut p, master) = base();
    p.curves[0].override_value = Some(-3.);
    let mut eq = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    eq.bands.extend([EqBand::default(), EqBand::default()]);
    let [a, b] = [0, 1].map(|i| Target::Band(eq.id, eq.bands[i].id, Param::Frequency));
    p.nodes.push(eq);
    let mut take = AutomationTake::begin(&p, b, at(24000), 400.).unwrap();
    take.push(at(24000), 3200.).unwrap();
    let mut session = Session::new(p.clone()).unwrap();
    session.execute(take.finish(at(24000)).unwrap()).unwrap();
    let result = session.project();
    assert_eq!(result.curve(master), p.curve(master));
    assert_eq!(result.curve(a), None);
    for (frame, value) in [(23999, 1000.), (24000, 3200.), (24001, 1000.)] {
        assert_eq!(
            diva_engine::control_value_at(result, b, Time::new(frame, 96000), Some(48000)),
            Some(value)
        );
    }
}

#[test]
fn automation_write_preserves_exact_frame_fractions_when_a_block_ends_on_a_jump() {
    // At 120 bpm, these are frames 128 and 384. The first is a repeating
    // decimal in bars. Keep the existing exterior handle on that exact beat.
    let (mut p, t) = base();
    let start = Time::new(1, 750);
    let incoming = Point::new(start, -2.);
    p.curves[0]
        .points
        .splice(1..1, [incoming.clone(), Point::new(start, -6.)]);
    let mut take = AutomationTake::begin(&p, t, at(128), -4.).unwrap();
    take.push(at(256), -8.).unwrap();
    take.push(at(384), -12.).unwrap();
    let mut session = Session::new(p).unwrap();
    session.execute(take.finish(at(512)).unwrap()).unwrap();
    let lane = session.project().curve(t).unwrap();
    assert_eq!(lane.points[1], incoming);
    assert_eq!(lane.value(start), -4.);
    assert_eq!(lane.value(Time::new(1, 375)), -8.);
    assert!(
        !lane
            .points
            .iter()
            .any(|pt| start < pt.time && pt.time < Time::new(1, 250))
    );
}

#[test]
fn automation_write_simplifies_in_render_frames_at_a_fractional_tempo() {
    let (mut p, t) = base();
    p.bpm = 123.456;
    let mut take = AutomationTake::begin(&p, t, at(128), -4.).unwrap();
    take.push(at(256), -8.).unwrap();
    take.push(at(384), -12.).unwrap();
    let mut session = Session::new(p).unwrap();
    session.execute(take.finish(at(512)).unwrap()).unwrap();
    let lane = session.project().curve(t).unwrap();
    assert!(
        !lane.points.iter().any(|pt| pt.value == -8.),
        "discard the interior of a linear sweep before converting time"
    );
    assert!(lane.points.iter().any(|pt| pt.value == -12.));
}
