use diva_domain::{Command::*, *};

#[test]
fn new_musical_controls_follow_tempo_independently_of_meter_and_eq_does_not() {
    let mut p = Project::new("Time");
    p.bpm = 128.;
    for kind in [
        NodeKind::Instrument,
        NodeKind::Effect(Effect::Delay),
        NodeKind::Effect(Effect::Reverb),
        NodeKind::Splitter,
    ] {
        p.nodes.push(Node::new(kind, "Voice", 0., 0.));
    }
    let mut session = Session::new(p.clone()).unwrap();
    session
        .execute(SetMeter(Meter {
            beats: 7,
            denominator: 8,
        }))
        .unwrap();
    for target in p.nodes.iter().flat_map(Node::targets) {
        assert_eq!(
            session.project().value(target, Time::ZERO),
            p.value(target, Time::ZERO)
        );
    }
    session.execute(SetTempo(64.)).unwrap();
    for target in p.nodes.iter().flat_map(Node::targets) {
        let factor = match target.param().timing().map(|timing| timing.unit) {
            Some(TimingUnit::Hertz) => 0.5,
            Some(TimingUnit::Seconds | TimingUnit::Milliseconds) => 2.,
            None => 1.,
        };
        let before = p.value(target, Time::ZERO).unwrap();
        assert_eq!(
            session.project().value(target, Time::ZERO),
            Some(before * factor),
            "{target:?}"
        );
    }
}

#[test]
fn free_range_can_hold_every_sync_choice_at_the_slowest_and_fastest_tempos() {
    for key in [
        Param::Time,
        Param::Attack,
        Param::Release,
        Param::Decay,
        Param::LimiterRelease,
        Param::AmpDecay,
    ] {
        let scale = if key == Param::Decay { 1. } else { 1000. };
        assert!(
            key.spec().accepts(scale * 6.),
            "{key:?} loses a whole note at 40 BPM"
        );
        assert!(
            key.spec().accepts(scale / 128.),
            "{key:?} loses 1/128 at 240 BPM"
        );
    }
}

#[test]
fn sync_fractions_cover_the_full_transport_range_and_one_lfo_cycle_per_period() {
    use TimingUnit::*;
    assert!(
        Division::ALL
            .windows(2)
            .all(|pair| pair[0].fraction() < pair[1].fraction())
    );
    for &d in Division::ALL {
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Division>(&json).unwrap(), d);
        assert_eq!(Division::from_fraction(d.fraction()), Some(d));
        for bpm in [40., 73.37, 128., 240.] {
            for key in [
                Param::Time,
                Param::Attack,
                Param::Release,
                Param::Decay,
                Param::LimiterRelease,
                Param::AmpDecay,
                Param::CrusherRate,
            ] {
                let physical = key.physical(d.fraction(), true, bpm).unwrap();
                assert!(key.spec().accepts(physical), "{key:?} {d:?} at {bpm} BPM");
            }
            let hz = Hertz.resolve(Some(d), 2., bpm);
            assert!((hz * d.seconds(bpm) - 1.).abs() < 1e-12);
            assert_eq!(Hertz.resolve(None, 2., bpm), 2.);
        }
    }
    for (parts, ms) in [
        ([1, 2], 937.5),
        ([1, 4], 468.75),
        ([1, 6], 312.5),
        ([1, 8], 234.375),
        ([1, 12], 156.25),
        ([1, 16], 117.1875),
        ([3, 16], 351.5625),
    ] {
        let division = Division::try_from(parts).unwrap();
        assert_eq!(Milliseconds.resolve(Some(division), 0., 128.), ms);
        assert_eq!(Seconds.resolve(Some(division), 0., 128.), ms / 1000.);
        assert_eq!(Hertz.resolve(Some(division), 0., 128.), 1000. / ms);
    }
    let quarter = Division::try_from([1, 4]).unwrap();
    for (bpm, cycle_frames) in [(128., 22_500.), (64., 45_000.)] {
        assert_eq!(
            48_000. / Hertz.resolve(Some(quarter), 2., bpm),
            cycle_frames
        );
        assert_eq!(48_000. / Hertz.resolve(None, 2., bpm), 24_000.);
    }
    for key in [
        Param::Frequency,
        Param::ShelfFrequency,
        Param::LowCut,
        Param::Gain,
    ] {
        assert!(key.timing().is_none());
    }
}

fn delay() -> (Session, Target) {
    let mut p = Project::new("Time");
    p.bpm = 128.;
    let delay = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 0., 0.);
    let target = Target::Node(delay.id, Param::Time);
    p.nodes.push(delay);
    (Session::new(p).unwrap(), target)
}

#[test]
fn switching_manual_modes_never_rewrites_the_linked_curve_or_its_base() {
    let (mut s, target) = delay();
    let half = Division::try_from([1, 2]).unwrap();
    let triplet = Division::try_from([1, 12]).unwrap();
    s.execute(Compound(vec![
        SetDivision(target, half),
        AddCurve(target),
        SetPoint(target, Time::ONE, triplet.fraction()),
    ]))
    .unwrap();
    let original = s.snapshot();
    let linked = original.curve(target).unwrap();
    assert!(linked.stepped());
    assert_eq!(original.value(target, Time::new(999, 1000)), Some(937.5));
    assert_eq!(original.value(target, Time::ONE), Some(156.25));
    assert!(s.execute(SetPoint(target, Time::ONE, 0.123)).is_err());
    s.execute(SetValue(target, 156.25)).unwrap();
    s.execute(SetTempo(64.)).unwrap();
    assert_eq!(s.project().division(target, Time::ONE), None);
    assert_eq!(s.project().value(target, Time::ZERO), Some(156.25));
    assert_eq!(s.project().curve(target).unwrap().points, linked.points);
    s.execute(ResumeAutomation(Some(target))).unwrap();
    assert_eq!(s.project().value(target, Time::ONE), Some(312.5));
    assert_eq!(s.project().curve(target).unwrap(), linked);
    s.execute(RemoveCurve(target)).unwrap();
    assert_eq!(s.project().value(target, Time::ONE), Some(1875.));
    for _ in 0..4 {
        s.undo();
    }
    assert_eq!(s.snapshot(), original);
    s.redo();
    assert_eq!(s.project().value(target, Time::ZERO), Some(156.25));
}

#[test]
fn legacy_physical_automation_stays_linear_under_a_synced_override_and_after_reopen() {
    let (s, target) = delay();
    let mut data = serde_json::to_value(s.project()).unwrap();
    assert_eq!(data["nodes"][1]["sync"]["time"], serde_json::json!([1, 6]));
    data["nodes"][1].as_object_mut().unwrap().remove("sync");
    let mut legacy = Session::new(serde_json::from_value(data).unwrap()).unwrap();
    legacy
        .execute(Compound(vec![
            AddCurve(target),
            SetPoint(target, Time::ONE, 500.25),
            SetTempo(60.),
        ]))
        .unwrap();
    let middle = Time::new(1, 2);
    assert_eq!(legacy.project().value(target, middle), Some(412.125));
    let before = legacy.project().curve(target).unwrap().clone();
    assert!(!before.stepped());
    let half = Division::try_from([1, 2]).unwrap();
    legacy.execute(SetDivision(target, half)).unwrap();
    let json = serde_json::to_string(legacy.project()).unwrap();
    let mut session = Session::new(serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(session.project().value(target, middle), Some(2000.));
    session.execute(SetTempo(120.)).unwrap();
    assert_eq!(session.project().value(target, middle), Some(1000.));
    session.execute(ResumeAutomation(None)).unwrap();
    assert_eq!(session.project().curve(target), Some(&before));
    assert_eq!(session.project().value(target, middle), Some(412.125));
}

#[test]
fn invalid_divisions_modes_and_ineligible_controls_are_rejected_atomically() {
    let (mut s, target) = delay();
    let half = Division::try_from([1, 2]).unwrap();
    let original = s.snapshot();
    for key in [Param::Feedback, Param::Decay, Param::Frequency] {
        assert!(
            s.execute(SetDivision(Target::Node(target.owner(), key), half))
                .is_err()
        );
    }
    assert_eq!(s.snapshot(), original);
    for value in ["[1,0]", "[2,4]", "[5,7]", "[1,2,3]"] {
        assert!(serde_json::from_str::<Division>(value).is_err());
    }
    s.execute(AddCurve(target)).unwrap();
    let mut invalid = s.project().clone();
    invalid.curves[0].synced = false;
    assert!(invalid.validate().is_err());
    let mut invalid = s.project().clone();
    invalid.curves[0].override_synced = true;
    assert!(invalid.validate().is_err());
}

#[test]
fn tempo_sync_override_keeps_both_sides_of_a_free_jump_through_undo_and_reopen() {
    let (mut s, target) = delay();
    s.execute(Compound(vec![
        SetValue(target, 750.125),
        AddCurve(target),
        SetPoint(target, Time::ONE, 375.625),
        SetPoint(target, Time::bars(2), 125.25),
        SetDivision(target, Division::try_from([1, 4]).unwrap()),
        SetTempo(64.),
    ]))
    .unwrap();
    let before = s.snapshot();
    let outgoing = before.curve(target).unwrap().points[2].id;
    s.execute(MovePoint(target, outgoing, Time::ONE, 125.25))
        .unwrap();
    let jumped = s.snapshot();
    assert_eq!(jumped.value(target, Time::ONE), Some(937.5));
    let points = &jumped.curve(target).unwrap().points;
    assert_eq!(points.len(), 3);
    assert_eq!(points[1], before.curve(target).unwrap().points[1]);
    assert_eq!(points[2].id, outgoing);
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    assert!(s.redo());
    assert_eq!(s.snapshot(), jumped);
    let json = serde_json::to_string(s.project()).unwrap();
    let mut reopened = Session::new(serde_json::from_str(&json).unwrap()).unwrap();
    reopened.execute(ResumeAutomation(None)).unwrap();
    let p = reopened.project();
    assert_eq!(p.value(target, Time::new(1, 2)), Some(562.875));
    assert_eq!(p.value(target, Time::ONE), Some(125.25));
    assert_eq!(p.value(target, Time::bars(2)), Some(125.25));
}

#[test]
fn tempo_sync_points_stay_stepped_during_a_free_override() {
    let (mut s, target) = delay();
    s.execute(Compound(vec![
        AddCurve(target),
        SetPoint(target, Time::ONE, 0.125),
        SetValue(target, 731.125),
    ]))
    .unwrap();
    let first = s.project().curves[0].points[0].id;
    let second = s.project().curves[0].points[1].id;
    s.execute(InsertPoint(target, Time::ONE, 0.5)).unwrap();
    let points = &s.project().curves[0].points;
    assert_eq!(points.len(), 2);
    assert_eq!((points[1].id, points[1].value), (second, 0.5));
    s.execute(MovePoint(target, first, Time::ONE, 0.25))
        .unwrap();
    let points = &s.project().curves[0].points;
    assert_eq!(points.len(), 1);
    assert_eq!((points[0].id, points[0].value), (first, 0.25));
    assert_eq!(s.project().value(target, Time::ONE), Some(731.125));
    s.execute(ResumeAutomation(None)).unwrap();
    assert_eq!(s.project().value(target, Time::ONE), Some(468.75));
}

#[test]
fn tempo_sync_refuses_coincident_points_in_a_saved_synced_curve() {
    let (mut s, target) = delay();
    s.execute(AddCurve(target)).unwrap();
    let mut invalid = s.project().clone();
    invalid.curves[0].points.push(Point::new(Time::ZERO, 0.5));
    assert!(invalid.validate().is_err());
}
