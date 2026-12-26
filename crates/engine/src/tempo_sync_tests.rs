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
            (6, 15_000),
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
        } else {
            s.execute(SetDivision(target, Division::try_from([1, 4]).unwrap()))
                .unwrap();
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
        let cursor = Time::new(249_999, 1_000_000);
        let at =
            |p: &Project, time| crate::control_value_at(p, target, time, Some(48_000)).unwrap();
        assert_eq!(
            at(s.project(), cursor),
            read(s.project(), 22_500),
            "Free override"
        );
        s.execute(ResumeAutomation(None)).unwrap();
        assert_eq!(read(s.project(), 22_500), 0.15625 * factor);
        assert_eq!(at(s.project(), cursor), 1. / 12.);
        // Two distinct positions round to frame 22,500. Only the last is heard.
        let last = Time::new(250_001, 1_000_000);
        s.execute(SetPoint(target, last, 0.25)).unwrap();
        for (time, frame) in [(Time::new(22_499, 90_000), 22_499), (cursor, 22_500)] {
            let raw = at(s.project(), time);
            assert_eq!(
                key.physical(raw, true, s.project().bpm),
                Some(read(s.project(), frame))
            );
        }
        assert_eq!(at(s.project(), cursor), 0.25);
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

#[test]
fn tempo_sync_switching_to_free_at_the_echo_keeps_it_exactly_once() {
    // At 112 BPM an eighth lands on an exact half frame. The binary
    // tempo just above 112 puts the same tap just below that boundary.
    for (bpm, rate, den, tap) in [
        (112., 44_100, 8, 11_813),
        (112_f64.next_up(), 44_100, 8, 11_812),
        (51.2, 48_000, 16, 14_062),
    ] {
        for linked in [false, true] {
            let (mut s, target) = echo(linked);
            s.execute(SetTempo(bpm)).unwrap();
            s.execute(SetDivision(target, Division::try_from([1, den]).unwrap()))
                .unwrap();
            if linked {
                s.execute(AddCurve(target)).unwrap();
            }
            let mut player = Player::new(plan_at_rate(s.project(), rate));
            player.play();
            let mut first = vec![[0.; 2]; tap];
            no_heap(|| player.render(&mut first, &mut ()).unwrap());
            assert!(first.iter().all(|&frame| frame == [0.; 2]));
            let physical = s.project().value(target, Time::ZERO).unwrap();
            s.execute(SetValue(target, physical)).unwrap();
            let mut score = Score::new(s.project(), rate, None).unwrap();
            no_heap(|| player.refresh(&mut score).unwrap());
            check_impulse(&mut player, 0, 7);

            s.execute(SetTempo(80.)).unwrap();
            let json = serde_json::to_string(s.project()).unwrap();
            let reopened: Project = serde_json::from_str(&json).unwrap();
            assert_eq!(reopened.value(target, Time::ZERO), Some(physical));
            let mut free = Player::new(plan_at_rate(&reopened, rate));
            free.play();
            check_impulse(&mut free, tap, 31);
        }
    }
}

#[test]
fn tempo_sync_keeps_free_conversion_on_the_clock_frame_at_integer_and_fractional_tempos() {
    let (s, target) = echo(false);
    let mut p = s.project().clone();
    for bpm in [112., 112_f64.next_up(), 51.2, 43.2, 57.6, 102.4, 124., 128.] {
        p.bpm = bpm;
        for rate in [
            8_000, 22_050, 44_100, 48_000, 88_200, 96_000, 192_000, 384_000,
        ] {
            let clock = Clock::new(&p, rate).unwrap();
            for &d in Division::ALL {
                let (n, den) = d.parts();
                let bars = Time::new(i64::from(n) * 8, i64::from(den) * 7);
                let tap = clock.at(bars).unwrap();
                let ms = target.param().physical(d.fraction(), true, bpm).unwrap();
                assert_eq!(
                    (f64::from(rate) * ms / 1000.).round() as u64,
                    tap,
                    "{d:?}, {bpm} BPM at {rate} Hz"
                );
            }
        }
    }
}

#[test]
fn tempo_sync_keeps_the_legacy_free_tap_just_below_a_half_frame() {
    let (mut s, target) = echo(false);
    s.execute(SetTempo(112.)).unwrap();
    s.execute(SetValue(target, 267.85714285714283)).unwrap();
    let mut player = Player::new(plan_at_rate(s.project(), 44_100));
    player.play();
    check_impulse(&mut player, 11_812, 31);
}

#[test]
fn tempo_sync_default_echo_is_audible_in_stopped_audition_at_starter_tempos() {
    for split in [false, true] {
        let (mut s, target) = echo(split);
        let source = s.project().placements[0].oscillator;
        for (bpm, first) in [(124., 15_484), (128., 15_000)] {
            s.execute(SetTempo(bpm)).unwrap();
            let mut player = Player::new(plan(s.project()));
            let mut output = vec![[0.; 2]; 18_241];
            no_heap(|| {
                player.audition(source, 61, 100);
                player.render(&mut output, &mut ()).unwrap();
            });
            assert_eq!(
                output.iter().position(|f| f[0] != 0.),
                Some(first),
                "{bpm} BPM"
            );
            assert!(output[first..18_240].iter().all(|&f| f == [1., -0.5]));
            assert_eq!(output[18_240], [0.; 2]);
            assert!(!player.active());
            assert_eq!(player.position(), 0.);
        }
        // An explicitly longer delay stays intact for normal playback.
        s.execute(SetDivision(target, Division::try_from([1, 4]).unwrap()))
            .unwrap();
        let mut player = Player::new(plan(s.project()));
        player.audition(source, 61, 100);
        let mut output = vec![[0.; 2]; 24_000];
        player.render(&mut output, &mut ()).unwrap();
        assert!(output.iter().all(|&f| f == [0.; 2]));
        player.play();
        check_impulse(&mut player, 22_500, 127);
    }
}

#[test]
fn tempo_sync_default_attack_and_delay_pass_a_native_sfz_preview_to_master() {
    use crate::{
        PatchPaths,
        fixtures::{collected, node_mut},
        live::{Action, Controller},
    };

    let root = tempfile::tempdir().unwrap();
    let (mut p, source, instrument) = reference();
    p.bpm = 124.;
    let attack = p.node(instrument).unwrap().sync[&Param::Attack];
    let path = collected(&mut p, instrument, root.path());
    // The sample fixture sets Attack to zero for impulse tests.
    node_mut(&mut p, instrument)
        .sync
        .insert(Param::Attack, attack);
    let delay = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 0., 0.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(instrument).unwrap(), Port::Out, &delay, 0),
        Connection::new(&delay, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(delay);

    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &PatchPaths::from([(instrument, path)]))
        .unwrap();
    ui.action(Action::Audition(source, 60, 127));
    let mut output = vec![[0.; 2]; 18_241];
    no_heap(|| {
        for chunk in output.chunks_mut(127) {
            audio.render(chunk);
        }
    });
    assert!(output[..15_484].iter().all(|&f| f == [0.; 2]));
    assert!(output[15_484..18_240].iter().any(|f| f[0].abs() > 0.05));
    assert_eq!(output[18_240], [0.; 2]);
}

#[test]
fn tempo_sync_repeated_loop_status_and_compiled_points_share_a_frame() {
    use crate::{
        AudioStatus, PatchPaths,
        live::{Action, Controller},
    };
    let (mut session, target) = echo(false);
    session
        .execute(Compound(vec![
            SetTempo(124.),
            SetMeter(Meter {
                beats: 4,
                denominator: 4,
            }),
            SetLoop(LoopRange {
                start: Time::ONE,
                end: Time::new(100_551, 100_000),
                enabled: true,
            }),
            SetDivision(target, Division::try_from([1, 4]).unwrap()),
            AddCurve(target),
            SetPoint(target, Time::ONE, 0.5),
        ]))
        .unwrap();
    let p = session.project();
    let clock = Clock::new(p, 48_000).unwrap();
    assert_eq!(
        clock.loop_frames(p.loop_range).unwrap(),
        Some((92_903, 93_415))
    );
    let lane = Parameters::node(p, p.node(target.owner()).unwrap(), clock).unwrap();
    assert_eq!(lane.at(Param::Time, 92_902), 23_226. / 48.);
    for frame in 92_903..93_415 {
        assert_eq!(lane.at(Param::Time, frame), 46_452. / 48.);
    }
    let (mut control, mut audio) = Controller::channel(48_000).unwrap();
    control.update(p, &PatchPaths::new()).unwrap();
    control.action(Action::PlayFrom(Time::ONE));
    let mut status = AudioStatus::default();
    for _ in 0..3 {
        no_heap(|| audio.render(&mut [[0.; 2]; 512]));
        control.poll(&mut status);
        assert!(status.playing && status.position < 1.);
        let cursor = Time::new((status.position * 1e9).round() as i64, 1_000_000_000);
        assert_eq!(clock.at(cursor).unwrap(), 92_903);
        let raw = crate::control_value_at(p, target, cursor, Some(48_000)).unwrap();
        assert_eq!(raw, 0.5);
        assert_eq!(
            Param::Time.physical(raw, true, p.bpm),
            Some(120_000. / 124.)
        );
        assert_eq!(crate::control_value_at(p, target, cursor, None), Some(0.25));
        assert_eq!(p.value(target, cursor), Some(60_000. / 124.));
    }
}

#[test]
fn tempo_sync_free_freeze_preserves_the_native_sfz_echo_at_loop_start() {
    use crate::{Offline, PatchPaths, fixtures::collected};
    let root = tempfile::tempdir().unwrap();
    let (session, target) = echo(false);
    let mut p = session.project().clone();
    p.bpm = 124.;
    p.meter = Meter {
        beats: 4,
        denominator: 4,
    };
    p.placements[0].start = Time::ONE;
    p.patterns[0].notes[0].duration = Time::new(1, 4);
    let inst = p
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Instrument)
        .unwrap()
        .id;
    let patches = PatchPaths::from([(inst, collected(&mut p, inst, root.path()))]);
    let range = LoopRange {
        start: Time::ONE,
        end: Time::new(100_551, 100_000),
        enabled: true,
    };
    p.loop_range = range;
    let first_echo = |project: &Project| {
        let mut audio =
            Offline::new(project, &patches, 48_000, range.start, range.end, 0.).unwrap();
        let mut out = [[0.; 2]; 512];
        assert_eq!(audio.read(&mut out).unwrap(), out.len());
        out.iter().position(|f| f[0] != 0.).unwrap()
    };
    let cursor = Time::new(999_997_569, 1_000_000_000);
    let mut held_echoes = Vec::new();
    for at in [Time::ONE, Time::new(99_999, 100_000)] {
        let mut s = Session::new(p.clone()).unwrap();
        s.execute(Compound(vec![
            SetValue(target, 2.),
            AddCurve(target),
            SetPoint(target, at, 2.),
            InsertPoint(target, Time::ONE, 8.),
        ]))
        .unwrap();
        assert_eq!(first_echo(s.project()), 384);
        let current = crate::control_value_at(s.project(), target, cursor, Some(48_000)).unwrap();
        s.execute(SetValue(target, current)).unwrap();
        held_echoes.push(first_echo(s.project()));
    }
    assert_eq!(held_echoes, [384, 384]);
}

#[test]
fn tempo_sync_free_controls_match_lane_interpolation_between_rounded_points() {
    let (mut p, _, instrument) = reference();
    p.bpm = 124.;
    let split = Node::new(NodeKind::Splitter, "Both effects", 0., 0.);
    let split_id = split.id;
    p.nodes.push(split);
    for (id, key) in [
        (instrument, Param::Attack),
        (instrument, Param::Release),
        (split_id, Param::Decay),
        (split_id, Param::Time),
    ] {
        let target = Target::Node(id, key);
        let mut s = Session::new(p.clone()).unwrap();
        s.execute(Compound(vec![
            SetValue(target, 2.),
            AddCurve(target),
            SetPoint(target, Time::new(99_997, 100_000), 2.),
            SetPoint(target, Time::ONE, 5.),
            InsertPoint(target, Time::ONE, 7.),
            SetPoint(target, Time::new(1_000_001, 1_000_000), 8.),
            SetPoint(target, Time::new(100_003, 100_000), 2.),
        ]))
        .unwrap();
        let p = s.project();
        let clock = Clock::new(p, 48_000).unwrap();
        let lane = Parameters::node(p, p.node(id).unwrap(), clock).unwrap();
        for (frame, expected) in [
            (92_900, 2.),
            (92_901, 3.),
            (92_902, 4.),
            (92_903, 8.),
            (92_904, 6.),
            (92_905, 4.),
            (92_906, 2.),
        ] {
            assert_eq!(lane.at(key, frame), expected);
            let cursor = Time::new((clock.bars(frame) * 1e9).round() as i64, 1_000_000_000);
            let playing = crate::control_value_at(p, target, cursor, Some(48_000));
            assert_eq!(playing, Some(expected), "{key:?} frame {frame}");
            assert_eq!(
                crate::control_value_at(p, target, cursor, None),
                p.value(target, cursor)
            );
        }
    }
}

#[test]
fn delay_sync_dual_eighth_and_dotted_eighth_retime_independently() {
    for split in [false, true] {
        let (mut session, left) = echo(split);
        let right = Target::Node(left.owner(), Param::DelayRightTime);
        session
            .execute(Compound(vec![
                SetTempo(120.),
                SetValue(Target::Node(left.owner(), Param::DelayStereo), 1.),
                SetDivision(left, Division::try_from([1, 8]).unwrap()),
                SetDivision(right, Division::try_from([3, 16]).unwrap()),
            ]))
            .unwrap();
        let check = |player: &mut Player, l: usize, r: usize, block: usize| {
            let mut out = vec![[0.; 2]; r + 10];
            for chunk in out.chunks_mut(block) {
                player.render(chunk, &mut ()).unwrap();
            }
            assert_eq!(out.iter().position(|sample| sample[0] != 0.), Some(l));
            assert_eq!(out.iter().position(|sample| sample[1] != 0.), Some(r));
            assert_eq!(out[l], [1., 0.]);
            assert_eq!(out[r], [0., -0.5]);
        };
        let mut player = Player::new(plan(session.project()));
        player.play();
        check(&mut player, 12_000, 18_000, 127);

        player.stop();
        player.play();
        player.render(&mut [[0.; 2]; 1000], &mut ()).unwrap();
        session.execute(SetTempo(96.)).unwrap();
        let mut score = Score::new(session.project(), 48_000, None).unwrap();
        no_heap(|| player.refresh(&mut score).unwrap());
        check(&mut player, 14_000, 21_500, 301);
    }
}
