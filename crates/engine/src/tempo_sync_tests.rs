use crate::{
    clock::Clock,
    fixtures::reference,
    live_tests::no_heap,
    render::{Parameters, Player, Score},
    render_tests::{plan, plan_at_rate},
    same_schedule, splitter_preview,
};
use diva_domain::{Command::*, *};

fn echo(split: bool) -> (Session, Target) {
    let (mut p, _, instrument) = reference();
    p.bpm = 128.;
    p.meter = Meter {
        beats: 7,
        denominator: 8,
    };
    // A sub-frame gate becomes exactly one rendered sample.
    p.patterns[0].notes.truncate(1);
    p.patterns[0].notes[0].duration = Time::new(1, 1_000_000);
    p.placements.truncate(1);
    let kind = if split {
        NodeKind::Splitter
    } else {
        NodeKind::Effect(Effect::Delay)
    };
    let mut fx = Node::new(kind, "Echo", 0., 0.);
    if split {
        fx.controls.insert(Param::Effect, 2.);
    }
    fx.controls.insert(Param::Feedback, 0.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, if split { Port::A } else { Port::Out }, p.master(), 0),
    ]);
    let target = Target::Node(fx.id, Param::Time);
    p.nodes.push(fx);
    (Session::new(p).unwrap(), target)
}

fn check_impulse(player: &mut Player, offset: usize, block: usize) {
    let mut out = vec![[0.; 2]; offset + 13];
    no_heap(|| {
        for chunk in out.chunks_mut(block) {
            player.render(chunk, &mut ()).unwrap();
        }
    });
    assert_eq!(out.iter().position(|f| f[0] != 0.), Some(offset));
    assert_eq!(out[offset], [1., -0.5]);
    assert!(out[offset + 1..].iter().all(|&f| f == [0.; 2]));
}

#[test]
fn tempo_sync_plays_exact_echoes_in_seven_eight_at_multiple_block_sizes() {
    for split in [false, true] {
        let (mut s, target) = echo(split);
        for (den, offset) in [
            (2, 45_000),
            (4, 22_500),
            (8, 11_250),
            (12, 7_500),
            (16, 5_625),
        ] {
            let division = Division::try_from([1, den]).unwrap();
            s.execute(SetDivision(target, division)).unwrap();
            let mut player = Player::new(plan(s.project()));
            for block in [31, 511] {
                player.play();
                check_impulse(&mut player, offset, block);
                player.stop();
            }
        }
        s.execute(Compound(vec![
            SetTempo(40.),
            SetDivision(target, Division::try_from([1, 1]).unwrap()),
        ]))
        .unwrap();
        let mut player = Player::new(plan(s.project()));
        player.play();
        check_impulse(&mut player, 288_000, 127);
    }
}

#[test]
fn tempo_sync_delay_rounds_half_frames_like_the_transport_at_44100_hz() {
    // At 112 BPM an eighth lasts exactly 11,812.5 frames. A conversion
    // through milliseconds can land just below the half-frame boundary.
    let (mut s, target) = echo(false);
    s.execute(Compound(vec![
        SetTempo(112.),
        SetDivision(target, Division::try_from([1, 8]).unwrap()),
    ]))
    .unwrap();
    for edit in [
        None,
        Some(AddCurve(target)),
        Some(SetDivision(target, Division::try_from([1, 8]).unwrap())),
    ] {
        if let Some(command) = edit {
            s.execute(command).unwrap();
        }
        let mut player = Player::new(plan_at_rate(s.project(), 44_100));
        player.play();
        check_impulse(&mut player, 11_813, 127);
    }
}

#[test]
fn tempo_sync_live_edit_retaps_stored_audio_while_free_holds_time() {
    for free in [false, true] {
        let (mut s, target) = echo(false);
        if free {
            s.execute(SetValue(target, 468.75)).unwrap();
        }
        let mut player = Player::new(plan(s.project()));
        player.play();
        player.render(&mut [[0.; 2]; 1000], &mut ()).unwrap();
        s.execute(SetTempo(64.)).unwrap();
        let mut score = Score::new(s.project(), 48_000, None).unwrap();
        no_heap(|| player.refresh(&mut score).unwrap());
        check_impulse(&mut player, if free { 21_500 } else { 44_000 }, 63);
    }
}

#[test]
fn tempo_sync_prepares_all_timed_lanes_with_exact_step_boundaries_and_override_modes() {
    let (mut p, _, instrument) = reference();
    p.bpm = 128.;
    let split = Node::new(NodeKind::Splitter, "Both effects", 0., 0.);
    let split_id = split.id;
    p.nodes.push(split);
    for (id, key) in [
        (instrument, Param::Attack),
        (instrument, Param::Release),
        (split_id, Param::Decay),
        (split_id, Param::Time),
    ] {
        let mut s = Session::new(p.clone()).unwrap();
        let target = Target::Node(id, key);
        let half = Division::try_from([1, 2]).unwrap();
        let before = s.snapshot();
        s.execute(SetDivision(target, half)).unwrap();
        assert!(!same_schedule(&before, s.project()));
        s.execute(Compound(vec![
            AddCurve(target),
            SetPoint(target, Time::new(1, 4), 1. / 12.),
        ]))
        .unwrap();
        let read = |p: &Project, frame| {
            let clock = Clock::new(p, 48_000).unwrap();
            Parameters::node(p, p.node(id).unwrap(), clock)
                .unwrap()
                .at(key, frame)
        };
        let factor = if key == Param::Decay { 1. } else { 1000. };
        assert_eq!(read(s.project(), 22_499), 0.9375 * factor);
        assert_eq!(read(s.project(), 22_500), 0.15625 * factor);
        s.execute(SetDivision(target, half)).unwrap();
        assert_eq!(read(s.project(), 22_500), 0.9375 * factor);
        let previous = s.snapshot();
        s.execute(SetValue(target, if key == Param::Time { 1. } else { 0.5 }))
            .unwrap();
        assert!(!same_schedule(&previous, s.project()));
        assert_eq!(
            read(s.project(), 22_500),
            if key == Param::Time { 1. } else { 0.5 }
        );
        s.execute(ResumeAutomation(None)).unwrap();
        assert_eq!(read(s.project(), 22_500), 0.15625 * factor);
    }
}

#[test]
fn tempo_sync_splitter_preview_includes_slow_echo_and_reconstructs_both_outputs() {
    let (mut s, target) = echo(true);
    s.execute(Compound(vec![
        SetTempo(40.),
        SetDivision(target, Division::try_from([1, 1]).unwrap()),
    ]))
    .unwrap();
    let preview = splitter_preview(s.project(), target.owner(), None, Time::ZERO).unwrap();
    assert!(preview.matches_input);
    assert_eq!(preview.a.iter().position(|v| *v != 0.), Some(48_001));
}

#[test]
fn tempo_sync_resumes_a_free_delay_jump_on_the_exact_outgoing_frame() {
    let (mut s, target) = echo(false);
    // One quarter note in the fixture's 7/8 meter.
    let at = Time::new(2, 7);
    s.execute(Compound(vec![
        SetValue(target, 1000.),
        AddCurve(target),
        SetPoint(target, at, 875.),
        InsertPoint(target, at, 468.75),
        SetDivision(target, Division::try_from([1, 8]).unwrap()),
    ]))
    .unwrap();
    let mut overridden = Player::new(plan(s.project()));
    overridden.play();
    check_impulse(&mut overridden, 11_250, 127);
    s.execute(ResumeAutomation(None)).unwrap();
    let p = s.project();
    let clock = Clock::new(p, 48_000).unwrap();
    let lane = Parameters::node(p, p.node(target.owner()).unwrap(), clock).unwrap();
    assert_eq!(clock.at(at).unwrap(), 22_500);
    assert_eq!(lane.at(Param::Time, 11_250), 937.5);
    assert!(lane.at(Param::Time, 22_499) > 875.);
    assert_eq!(lane.at(Param::Time, 22_500), 468.75);
    for block in [31, 511] {
        let mut player = Player::new(plan(p));
        player.play();
        check_impulse(&mut player, 22_500, block);
    }
}
