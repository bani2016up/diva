use crate::{
    Fault,
    fixtures::*,
    render::{Player, Score, Window},
    render_tests::plan,
};
use diva_domain::*;

#[test]
fn transport_splits_variable_requests_and_excludes_the_final_onset() {
    let (p, _, _) = reference();
    let mut player = Player::new(plan(&p));
    player.play();
    let mut rendered = Vec::new();
    for size in [64, 127, 128, 256, 1025, 3].iter().cycle() {
        let start = rendered.len();
        rendered.resize(start + size, [f32::NAN; 2]);
        player.render(&mut rendered[start..], &mut ()).unwrap();
        if rendered.len() > 192_000 {
            break;
        }
    }
    for (i, sample) in rendered.iter().enumerate() {
        let expected = matches!(i,0..24_000|48_000..120_000|144_000..192_000);
        assert_eq!(sample[0], if expected { 1. } else { 0. }, "at {i}");
    }
    assert!(!player.playing);
    assert_eq!(player.position(), 2.);
    player.play();
    assert_eq!(player.position(), 0.);
    let mut one = [[0.; 2]; 1];
    player.render(&mut one, &mut ()).unwrap();
    assert_eq!(one[0][0], 1.);
}

#[test]
fn pause_seek_stop_and_loop_clear_stale_events_and_tails() {
    let (mut p, _, _) = reference();
    p.loop_range.enabled = true;
    let mut player = Player::new(plan(&p));
    let mut out = [[0.; 2]; 256];
    player.play();
    player.render(&mut out, &mut ()).unwrap();
    player.pause();
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(player.cursor, 256);
    assert_eq!(out, [[0.; 2]; 256]);
    player.play();
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out, [[0.; 2]; 256]);
    player.seek(Time::new(3, 4));
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out, [[0.; 2]; 256]);
    player.seek(Time::new(1, 2));
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[0][0], 1.);
    player.seek(Time::new(191_890, 96_000));
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[109][0], 0.);
    assert_eq!(out[110][0], 1.);
    assert_eq!(player.cursor, 146);
    player.stop();
    assert_eq!(player.cursor, 0);
    assert!(!player.playing);
    p.loop_range.start = Time::ONE;
    player
        .refresh(&mut Score::new(&p, 48_000, None).unwrap())
        .unwrap();
    player.stop();
    player.play();
    assert_eq!(player.cursor, 96_000);
}

#[test]
fn seek_resets_echo_buffers_and_only_the_new_onset_plays() {
    let (mut p, _, inst) = reference();
    let mut fx = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    fx.sync.remove(&Param::Time);
    fx.controls.insert(Param::Time, 40.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(inst).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(fx);
    let mut player = Player::new(plan(&p));
    player.play();
    let mut out = [[0.; 2]; 2048];
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[1919][0], 0.);
    assert_eq!(out[1920][0], 1.);
    player.seek(Time::new(3, 4));
    player.render(&mut out, &mut ()).unwrap();
    assert!(out.iter().all(|v| *v == [0.; 2]));
}

#[test]
fn tempo_and_meter_edit_preserve_fractional_cursor_and_recalculate_held_releases() {
    let (mut p, _, _) = reference();
    let mut player = Player::new(plan(&p));
    player.play();
    let mut out = vec![[0.; 2]; 12_000];
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(player.position(), 0.125);
    p.bpm = 80.;
    p.meter = Meter {
        beats: 3,
        denominator: 4,
    };
    let mut next = Score::new(&p, 48_000, None).unwrap();
    player.refresh(&mut next).unwrap();
    assert_eq!(player.position(), 0.125);
    assert_eq!(player.cursor, 13_500);
    out.resize(13_501, [0.; 2]);
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[13_499][0], 1.);
    assert_eq!(out[13_500][0], 0.);
}

#[test]
fn structural_switch_pauses_at_cursor_and_a_rejected_score_preserves_the_playing_plan() {
    let (mut p, _, _) = reference();
    let mut player = Player::new(plan(&p));
    player.play();
    let mut out = [[0.; 2]; 256];
    player.render(&mut out, &mut ()).unwrap();
    p.connections.pop();
    let mut new_score = Score::new(&p, 48_000, None).unwrap();
    assert_eq!(player.refresh(&mut new_score), Err(Fault::Topology));
    assert!(player.playing);
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[0][0], 1.);
    let mut replacement = Player::new(plan(&p));
    player.replace(&mut replacement);
    assert!(!player.playing);
    assert_eq!(player.cursor, 512);
    player.play();
    player.render(&mut out, &mut ()).unwrap();
    assert!(out.iter().all(|f| f[0] == 0.));
}

#[test]
fn preview_uses_connected_paths_pan_and_sends_and_never_steals_a_song_gate() {
    let (mut p, osc, inst) = reference();
    node_mut(&mut p, inst).controls.insert(Param::Pan, 100.);
    p.connections[1].controls.insert(Param::Send, -6.);
    let mut player = Player::new(plan(&p));
    let mut out = vec![[0.; 2]; 18_241];
    player.audition(osc, 61, 100);
    player.render(&mut out, &mut ()).unwrap();
    assert!(!player.playing);
    assert_eq!(player.cursor, 0);
    assert!(out[0][0].abs() < 1e-6);
    assert!((out[18_239][1] + 0.2505936).abs() < 1e-5);
    assert_eq!(out[18_240], [0.; 2]);
    player.audition(osc, 62, 100);
    player.render(&mut out[..8], &mut ()).unwrap();
    player.release();
    player.render(&mut out[..8], &mut ()).unwrap();
    assert_eq!(out[0], [0.; 2]);
    player.play();
    player.render(&mut out[..8], &mut ()).unwrap();
    player.audition(osc, 60, 90);
    player.release();
    player.render(&mut out[..8], &mut ()).unwrap();
    assert!(out[0][1].abs() > 0.2);
    player.stop();
    player.audition(Id::new(), 60, 100);
    player.render(&mut out[..8], &mut ()).unwrap();
    assert_eq!(out[0], [0.; 2]);
    node_mut(&mut p, osc).controls.insert(Param::Mute, 1.);
    player
        .refresh(&mut Score::new(&p, 48_000, None).unwrap())
        .unwrap();
    player.audition(osc, 62, 100);
    player.render(&mut out[..8], &mut ()).unwrap();
    assert_eq!(out[0], [0.; 2]);
}

#[test]
fn unexpected_overflow_silences_and_flushes_the_block_until_explicit_play() {
    let (p, _, _) = reference();
    let mut graph = plan(&p);
    let mut out = [[1.; 2]; 128];
    // Inject a duplicate request at frame zero with the prepared polyphony slot full.
    graph
        .process(Window::running(0, 0), &mut out, &mut ())
        .unwrap();
    let mut player = Player::new(graph);
    player.play();
    assert_eq!(player.render(&mut out, &mut ()), Err(Fault::Overflow));
    assert!(!player.playing);
    assert_eq!(out, [[0.; 2]; 128]);
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out, [[0.; 2]; 128]);
    player.play();
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[0][0], 1.);
}

#[test]
fn metronome_accents_first_beat_and_stays_out_of_master_and_export() {
    use crate::{Offline, PatchPaths, render::Observer};
    #[derive(Default)]
    struct Capture {
        peak: f32,
    }
    impl Observer for Capture {
        fn master(&mut self, frames: &[[f32; 2]]) {
            for frame in frames {
                self.peak = self.peak.max(frame[0].abs())
            }
        }
    }
    let (mut p, _, _) = reference();
    p.placements.clear();
    p.metronome.enabled = true;
    p.meter = Meter {
        beats: 3,
        denominator: 4,
    };
    let mut player = Player::new(plan(&p));
    player.play();
    let mut out = vec![[0.; 2]; 73_000];
    let mut monitor = Capture::default();
    for block in out.chunks_mut(193) {
        player.render(block, &mut monitor).unwrap()
    }
    let peak = |frames: &[[f32; 2]]| frames.iter().map(|f| f[0].abs()).fold(0., f32::max);
    assert!(peak(&out[..1_000]) > peak(&out[24_000..25_000]));
    assert!(peak(&out[24_000..25_000]) > 0.005);
    assert_eq!(&out[24_000..25_000], &out[48_000..49_000]);
    assert_eq!(&out[..1_000], &out[72_000..]);
    assert_eq!(peak(&out[1_000..24_000]), 0.);
    assert_eq!(monitor.peak, 0.);
    assert!(out.iter().all(|f| f[0] == f[1]));
    let mut offline =
        Offline::new(&p, &PatchPaths::new(), 48_000, Time::ZERO, Time::ONE, 0.).unwrap();
    let n = offline.read(&mut out).unwrap();
    assert_eq!(peak(&out[..n]), 0.);
    for (rhythm, step) in [(Rhythm::Sixteenths, 6_000), (Rhythm::Eighths, 12_000)] {
        p.metronome.rhythm = rhythm;
        player
            .refresh(&mut Score::new(&p, 48_000, None).unwrap())
            .unwrap();
        player.seek(Time::ZERO);
        player.render(&mut out[..step + 1000], &mut ()).unwrap();
        assert_eq!(peak(&out[1_000..step]), 0.);
        assert!(peak(&out[step..step + 1000]) > 0.005);
    }
    player.seek(Time::new(1, 72_000));
    player.render(&mut out[..1000], &mut ()).unwrap();
    assert_eq!(peak(&out[..1000]), 0.);
    player.seek(Time::ZERO);
    player.render(&mut out[..25], &mut ()).unwrap();
    player.stop();
    player.render(&mut out[..1000], &mut ()).unwrap();
    assert_eq!(peak(&out[..1000]), 0.);
}

#[test]
fn midi_activity_tracks_live_routes_and_never_resurrects_pre_seek_or_retuned_notes() {
    let (mut p, osc, inst) = reference();
    let arp = Node::new(NodeKind::Arpeggiator, "Roll", 0., 0.);
    let combiner = Node::new(NodeKind::MidiCombiner, "Merge", 0., 0.);
    p.patterns[0]
        .notes
        .push(Note::new(67, Time::ZERO, Time::new(1, 4), 91));
    p.connections[0].to = combiner.id;
    p.connections
        .push(Connection::new(&combiner, Port::Out, &arp, 0));
    p.connections
        .push(Connection::new(&arp, Port::Out, p.node(inst).unwrap(), 0));
    let (chord, roll) = (combiner.id, arp.id);
    p.nodes.extend([combiner, arp]);
    let mut player = Player::new(plan(&p));
    player.play();
    let mut out = vec![[0.; 2]; 12_001];
    player.render(&mut out[..128], &mut ()).unwrap();
    let screen = player.midi();
    let held = screen.snapshot();
    assert_eq!(held[&osc].len(), 2);
    assert_eq!(held[&chord].len(), 2);
    assert_eq!(held[&roll].len(), 1);
    assert_eq!(held[&roll][0].pitch, 60);
    player.seek(Time::new(1, 16));
    player.render(&mut out[..128], &mut ()).unwrap();
    assert!(screen.snapshot().values().all(Vec::is_empty));
    player.seek(Time::ZERO);
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(screen.snapshot()[&roll][0].pitch, 67);
    p.patterns[0].notes[2].pitch = 65;
    player
        .refresh(&mut Score::new(&p, 48_000, None).unwrap())
        .unwrap();
    let updated = player.midi().snapshot();
    assert_eq!(updated[&osc].len(), 1);
    assert_eq!(updated[&osc][0].pitch, 60);
    assert!(updated[&roll].is_empty());
    player.stop();
    assert!(player.midi().snapshot().values().all(Vec::is_empty));
}

#[test]
fn density_preflight_limits_whole_plan_across_individually_valid_fanouts() {
    let (mut p, osc, _) = reference();
    p.placements.truncate(1);
    p.patterns[0].notes = (0..1_500)
        .map(|i| Note::new(60, Time::new(i, 10_000_000), Time::new(1, 10_000_000), 80))
        .collect();
    let second = Node::new(NodeKind::Instrument, "Other", 0., 0.);
    p.connections
        .push(Connection::new(p.node(osc).unwrap(), Port::Out, &second, 0));
    p.connections
        .push(Connection::new(&second, Port::Out, p.master(), 0));
    p.nodes.push(second);
    for range in [None, Some((Time::ZERO, p.length))] {
        assert!(matches!(
            Score::new(&p, 48_000, range),
            Err(crate::EngineError::Density { .. })
        ));
    }
}

fn frames(player: &mut Player, count: usize) -> Vec<[f32; 2]> {
    let mut out = vec![[f32::NAN; 2]; count];
    player.render(&mut out, &mut ()).unwrap();
    out
}

fn publish(player: &mut Player, project: &Project) {
    player
        .refresh(&mut Score::new(project, 48_000, None).unwrap())
        .unwrap();
}

#[test]
fn gain_edits_while_idle_are_applied_before_a_new_audition() {
    let (mut project, osc, instrument) = reference();
    let mut player = Player::new(plan(&project));
    node_mut(&mut project, instrument)
        .controls
        .insert(Param::Volume, -20.);
    publish(&mut player, &project);
    player.audition(osc, 60, 100);
    let sound = frames(&mut player, 512);
    assert!(
        sound.iter().all(|[l, _]| (*l - 0.1).abs() < 1e-6),
        "first and last samples {:?} {:?}",
        sound[0],
        sound[511]
    );
    assert_eq!(player.cursor, 0);
}

#[test]
fn gain_ramps_during_audition_advance_in_audio_frames_with_a_stationary_cursor() {
    for stage in 0..3 {
        let (mut project, osc, instrument) = reference();
        let master = project.master().id;
        let mut player = Player::new(plan(&project));
        player.audition(osc, 60, 100);
        assert_eq!(frames(&mut player, 1)[0][0], 1.);
        match stage {
            0 => node_mut(&mut project, instrument)
                .controls
                .insert(Param::Volume, -20.),
            1 => project.connections[1].controls.insert(Param::Send, -20.),
            _ => node_mut(&mut project, master)
                .controls
                .insert(Param::Volume, -20.),
        };
        publish(&mut player, &project);
        for (index, [actual, _]) in frames(&mut player, 512).into_iter().enumerate() {
            let expected = 1. - 0.9 * (index.min(240) as f32 / 240.);
            assert!(
                (actual - expected).abs() < 1e-6,
                "stage {stage}, frame {index}: {actual} vs {expected}"
            );
        }
        assert_eq!(player.cursor, 0);
    }
}

#[test]
fn gain_ramp_keeps_remaining_frames_after_tempo_changes_in_both_directions() {
    for bpm in [80., 180.] {
        let (mut project, _, id) = reference();
        let mut player = Player::new(plan(&project));
        player.play();
        frames(&mut player, 1024);
        node_mut(&mut project, id)
            .controls
            .insert(Param::Volume, -20.);
        publish(&mut player, &project);
        let mut sound = frames(&mut player, 120);
        project.bpm = bpm;
        publish(&mut player, &project);
        sound.extend(frames(&mut player, 192));
        for (index, [actual, _]) in sound.into_iter().enumerate() {
            let expected = 1. - 0.9 * (index.min(240) as f32 / 240.);
            assert!(
                (actual - expected).abs() < 1e-6,
                "{bpm} BPM at frame {index}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn gain_override_starts_from_the_rendered_curve_after_a_pending_point_edit() {
    let (project, _, instrument) = reference();
    for target in [
        Target::Node(instrument, Param::Volume),
        Target::Connection(project.connections[1].id, Param::Send),
        Target::Node(project.master().id, Param::Volume),
    ] {
        let mut p = project.clone();
        automation(&mut p, target, &[(Time::ZERO, 0.)]);
        let mut player = Player::new(plan(&p));
        player.play();
        assert_eq!(frames(&mut player, 16)[15][0], 1.);
        // The point edit has no ramp and is never rendered before the override.
        p.curves[0].points[0].value = -9.;
        publish(&mut player, &p);
        p.curves[0].override_value = Some(-20.);
        publish(&mut player, &p);
        for (frame, [actual, _]) in frames(&mut player, 241).into_iter().enumerate() {
            let expected = 1. - 0.9 * (frame as f32 / 240.);
            assert!(
                (actual - expected).abs() < 1e-6,
                "{target:?} frame {frame}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn cancelling_a_pending_gain_edit_preserves_the_remaining_audition_ramp() {
    let (project, osc, instrument) = reference();
    for target in [
        Target::Node(instrument, Param::Volume),
        Target::Connection(project.connections[1].id, Param::Send),
        Target::Node(project.master().id, Param::Volume),
    ] {
        let mut session = Session::new(project.clone()).unwrap();
        let mut player = Player::new(plan(&project));
        player.audition(osc, 60, 100);
        assert_eq!(frames(&mut player, 1)[0][0], 1.);
        session.execute(Command::SetValue(target, -20.)).unwrap();
        publish(&mut player, session.project());
        frames(&mut player, 80);
        session.execute(Command::SetValue(target, -3.)).unwrap();
        publish(&mut player, session.project());
        assert!(session.undo());
        publish(&mut player, session.project());
        for (frame, [actual, _]) in frames(&mut player, 161).into_iter().enumerate() {
            let expected = 1. - 0.9 * ((80 + frame) as f32 / 240.);
            assert!(
                (actual - expected).abs() < 1e-6,
                "{target:?} frame {frame}: {actual} vs {expected}"
            );
        }
        assert_eq!(player.cursor, 0);
    }
}

#[test]
fn gain_return_to_automation_during_audition_targets_the_frozen_curve_position() {
    let (mut project, osc, id) = reference();
    automation(
        &mut project,
        Target::Node(id, Param::Volume),
        &[(Time::ZERO, -20.), (Time::new(1, 400), 0.)],
    );
    project.curves[0].override_value = Some(0.);
    let mut player = Player::new(plan(&project));
    player.audition(osc, 60, 100);
    assert_eq!(frames(&mut player, 1)[0][0], 1.);
    project.curves[0].override_value = None;
    publish(&mut player, &project);
    let sound = frames(&mut player, 512);
    assert!((sound[120][0] - 0.55).abs() < 1e-6, "{}", sound[120][0]);
    assert!((sound[240][0] - 0.1).abs() < 1e-6);
    assert!((sound[511][0] - 0.1).abs() < 1e-6);
}

#[test]
fn muted_or_solo_excluded_oscillator_releases_an_audition_even_while_paused() {
    for excluded in [Param::Mute, Param::Solo] {
        let (mut project, osc, _) = reference();
        let other = Node::new(NodeKind::Oscillator, "Other", 0., 0.);
        let target = if excluded == Param::Solo {
            other.id
        } else {
            osc
        };
        project.nodes.push(other);
        let mut player = Player::new(plan(&project));
        player.audition(osc, 61, 100);
        assert_eq!(frames(&mut player, 1)[0][0], 1.);
        for next in [1., 0.] {
            node_mut(&mut project, target)
                .controls
                .insert(excluded, next);
            publish(&mut player, &project);
            let block = frames(&mut player, 127);
            assert!(
                block.iter().all(|f| *f == [0.; 2]),
                "{excluded:?} {next} {}",
                block[0][0]
            );
            assert!(!player.active());
        }
    }
}

#[test]
fn muted_automation_ends_audition_at_the_exact_sample_and_keeps_other_voices() {
    let (mut project, osc, inst) = reference();
    let other = Node::new(NodeKind::Oscillator, "Audition", 40., 40.);
    let merge = Node::new(NodeKind::MidiCombiner, "Merge", 60., 40.);
    let preview = other.id;
    project.connections.remove(0);
    project.connections.extend([
        Connection::new(project.node(osc).unwrap(), Port::Out, &merge, 0),
        Connection::new(&other, Port::Out, &merge, 1),
        Connection::new(&merge, Port::Out, project.node(inst).unwrap(), 0),
    ]);
    project.nodes.extend([other, merge]);
    automation(
        &mut project,
        Target::Node(preview, Param::Mute),
        &[
            (Time::ZERO, 0.),
            (Time::new(61, 96_000), 1.),
            (Time::new(94, 96_000), 0.),
        ],
    );
    let mut player = Player::new(plan(&project));
    player.play();
    player.audition(preview, 61, 100);
    let sound = frames(&mut player, 256);
    assert!(sound[..61].iter().all(|f| f[0] == 2.));
    assert!(
        sound[61..].iter().all(|f| f[0] == 1.),
        "at 61 and 94: {} {}",
        sound[61][0],
        sound[94][0]
    );
    assert!(player.playing);
}

#[test]
fn play_retargets_volume_and_send_returns_from_a_frozen_curve() {
    let (project, osc, instrument) = reference();
    for target in [
        Target::Node(instrument, Param::Volume),
        Target::Connection(project.connections[1].id, Param::Send),
        Target::Node(project.master().id, Param::Volume),
    ] {
        for elapsed in [0, 80, 239] {
            let remaining = 240 - elapsed;
            let mut p = project.clone();
            automation(
                &mut p,
                target,
                &[
                    (Time::ZERO, -20.),
                    (Time::new(remaining as i64, 96_000), 0.),
                ],
            );
            p.curves[0].override_value = Some(0.);
            let mut player = Player::new(plan(&p));
            player.audition(osc, 60, 100);
            frames(&mut player, 16);
            p.curves[0].override_value = None;
            publish(&mut player, &p);
            frames(&mut player, elapsed);
            crate::live_tests::no_heap(|| player.play());
            let start = 1. - 0.9 * (elapsed as f32 / 240.);
            for (i, [level, _]) in frames(&mut player, remaining + 1).into_iter().enumerate() {
                let expected = start + (1. - start) * (i as f32 / remaining as f32);
                assert!(
                    (level - expected).abs() < 1e-6,
                    "{target:?} after {elapsed} frames, {i}: {level} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn adding_a_curve_and_undoing_it_preserves_direct_volume_and_send_edits() {
    let (project, _, instrument) = reference();
    for target in [
        Target::Node(instrument, Param::Volume),
        Target::Connection(project.connections[1].id, Param::Send),
        Target::Node(project.master().id, Param::Volume),
    ] {
        for elapsed in [0, 16] {
            let mut session = Session::new(project.clone()).unwrap();
            let mut player = Player::new(plan(&project));
            player.play();
            frames(&mut player, 16);
            session.execute(Command::SetValue(target, -20.)).unwrap();
            publish(&mut player, session.project());
            let mut sound = frames(&mut player, elapsed);
            session.execute(Command::AddCurve(target)).unwrap();
            publish(&mut player, session.project());
            sound.extend(frames(&mut player, 80 - elapsed));
            assert!(session.undo());
            publish(&mut player, session.project());
            sound.extend(frames(&mut player, 161));
            for (i, [level, _]) in sound.into_iter().enumerate() {
                let expected = 1. - 0.9 * (i as f32 / 240.);
                assert!(
                    (level - expected).abs() < 1e-6,
                    "{target:?} curve at {elapsed}, frame {i}: {level} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn editing_the_initial_curve_point_ends_the_manual_volume_or_send_ramp() {
    let (project, _, instrument) = reference();
    for target in [
        Target::Node(instrument, Param::Volume),
        Target::Connection(project.connections[1].id, Param::Send),
        Target::Node(project.master().id, Param::Volume),
    ] {
        let mut session = Session::new(project.clone()).unwrap();
        let mut player = Player::new(plan(&project));
        player.play();
        session.execute(Command::SetValue(target, -20.)).unwrap();
        publish(&mut player, session.project());
        frames(&mut player, 16);
        session.execute(Command::AddCurve(target)).unwrap();
        publish(&mut player, session.project());
        frames(&mut player, 16);
        session
            .execute(Command::SetPoint(target, Time::ZERO, -6.))
            .unwrap();
        publish(&mut player, session.project());
        let expected = crate::dsp::amplitude(-6.);
        for [level, _] in frames(&mut player, 209) {
            assert!(
                (level - expected).abs() < 1e-6,
                "{target:?}: {level} vs {expected}"
            );
        }
    }
}

#[test]
fn resuming_during_audition_does_not_delay_a_scheduled_jump() {
    for elapsed in [0, 80, 120, 239] {
        let (mut p, osc, _) = reference();
        p.placements.clear();
        let master = p
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Master)
            .unwrap()
            .id;
        automation(
            &mut p,
            Target::Node(master, Param::Volume),
            &[(Time::ZERO, 0.), (Time::ONE, 0.), (Time::ONE, -20.)],
        );
        p.curves[0].override_value = Some(0.);
        let mut player = Player::new(plan(&p));
        player.seek(Time::new(95_880, 96_000));
        player.audition(osc, 61, 100);
        assert_eq!(frames(&mut player, 1)[0][0], 1.);
        p.curves[0].override_value = None;
        publish(&mut player, &p);
        if elapsed != 0 {
            frames(&mut player, elapsed);
        }
        player.play();
        let out = frames(&mut player, 241);
        assert_eq!(out[119][0], 1.);
        assert!(
            (out[120][0] - 0.1).abs() < 1e-6,
            "elapsed {elapsed}, level {}",
            out[120][0]
        );
    }
}

#[test]
fn releasing_an_override_at_the_jump_already_under_the_stopped_audition_cursor_is_immediate() {
    let (mut p, osc, _) = reference();
    p.placements.clear();
    let master = p
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Master)
        .unwrap()
        .id;
    automation(
        &mut p,
        Target::Node(master, Param::Volume),
        &[(Time::ZERO, 0.), (Time::ONE, 0.), (Time::ONE, -20.)],
    );
    p.curves[0].override_value = Some(0.);
    let mut player = Player::new(plan(&p));
    player.seek(Time::ONE);
    player.audition(osc, 61, 100);
    assert_eq!(frames(&mut player, 1)[0][0], 1.);
    p.curves[0].override_value = None;
    publish(&mut player, &p);
    let output = frames(&mut player, 241);
    assert!(output.iter().all(|v| (v[0] - 0.1).abs() < 1e-6));
}

#[test]
fn return_ramp_uses_the_first_and_last_levels_of_a_frame_that_contains_a_jump() {
    let (mut p, osc, _) = reference();
    p.placements.clear();
    let master = p.master().id;
    automation(
        &mut p,
        Target::Node(master, Param::Volume),
        &[
            (Time::ZERO, 0.),
            (Time::new(999_999, 1_000_000), 0.),
            (Time::ONE, -20.),
            (Time::ONE, -30.),
            (Time::new(1_000_001, 1_000_000), -10.),
        ],
    );
    p.curves[0].override_value = Some(0.);
    let mut player = Player::new(plan(&p));
    player.seek(Time::new(95_879, 96_000));
    player.audition(osc, 61, 100);
    player.play();
    assert_eq!(frames(&mut player, 1)[0][0], 1.);
    p.curves[0].override_value = None;
    publish(&mut player, &p);
    let out = frames(&mut player, 241);
    assert_eq!(out[119][0], 1.);
    assert!(
        out[120..]
            .iter()
            .all(|v| (v[0] - crate::dsp::amplitude(-10.)).abs() < 1e-6)
    );
}

#[test]
fn master_meter_keeps_measuring_when_audition_did_not_start_a_voice() {
    let (p, osc, _) = reference();
    let mut player = Player::new(plan(&p));
    player.play();
    frames(&mut player, 511);
    player.audition(osc, 60, 100);
    assert!(frames(&mut player, 511).iter().all(|v| *v == [1., -0.5]));
    player.release();
    assert!(!player.programme_held);
}

#[test]
fn master_meter_holds_after_resume_and_immediate_release_with_delayed_preview_tails() {
    let (mut p, osc, inst) = reference();
    p.placements.clear();
    let mut fx = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    fx.sync.remove(&Param::Time);
    fx.controls.insert(Param::Time, 40.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(inst).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(fx);
    let mut player = Player::new(plan(&p));
    player.audition(osc, 61, 100);
    frames(&mut player, 511);
    player.play();
    player.release();
    let out = frames(&mut player, 2200);
    assert!(out.iter().any(|v| v[0] > 0.));
    assert!(player.programme_held);
    player.seek(Time::ZERO);
    assert!(!player.programme_held);
}

#[test]
fn disabled_vst_instruments_do_not_consume_the_live_midi_budget() {
    let (mut project, source, _) = reference();
    project.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 96000),
    };
    project.patterns[0].notes = (60..68)
        .map(|p| Note::new(p, Time::ZERO, Time::new(1, 8), 127))
        .collect();
    crate::validate_schedule(&project, 48000).unwrap();
    let extra = Node::new(NodeKind::Instrument, "Drums", 0., 0.);
    let id = extra.id;
    project.connections.extend([
        Connection::new(project.node(source).unwrap(), Port::Out, &extra, 0),
        Connection::new(&extra, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(extra);
    let mut session = Session::new(project).unwrap();
    let layout = VstInstrument {
        outputs: vec![VstBus {
            id: Id::new(),
            index: 0,
            channels: 2,
            name: "Kick".into(),
            arrangement: 3,
        }],
    };
    let requirement = Requirement {
        kind: "VST3".into(),
        product_id: "44495641565354335445535400000002".into(),
        name: "Drums".into(),
        vendor: "Diva".into(),
        version: "1".into(),
        nodes: vec![id],
        state: Some("unavailable".into()),
    };
    session
        .execute(Command::BindVstInstrument(
            id,
            layout,
            Box::new(requirement),
        ))
        .unwrap();
    assert!(matches!(
        crate::validate_schedule(session.project(), 48000),
        Err(crate::EngineError::Density { .. })
    ));
    session.execute(Command::SetDisabled(id, true)).unwrap();
    crate::validate_schedule(session.project(), 48000).unwrap();
    let mut player = Player::prepare(
        session.project(),
        &Default::default(),
        &Default::default(),
        48000,
    )
    .unwrap();
    player.play();
    assert_eq!(frames(&mut player, 128), [[0.; 2]; 128]);
    assert!(session.undo());
    assert!(matches!(
        crate::validate_schedule(session.project(), 48000),
        Err(crate::EngineError::Density { .. })
    ));
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_bypass_retains_the_aligned_first_sample_at_each_loop_wrap() {
    for splitter in [false, true] {
        let (mut p, _, instrument) = reference();
        let kind = if splitter {
            NodeKind::Splitter
        } else {
            NodeKind::Effect(Effect::Hollow)
        };
        let mut fx = Node::new(kind, "Delayed", 0., 0.);
        fx.controls.insert(Param::Bypass, 1.);
        if splitter {
            fx.controls
                .insert(Param::Effect, Effect::Hollow.selector().unwrap() as f64);
        }
        p.connections.pop();
        p.connections.extend([
            Connection::new(p.node(instrument).unwrap(), Port::Out, &fx, 0),
            Connection::new(
                &fx,
                if splitter { Port::A } else { Port::Out },
                p.master(),
                0,
            ),
        ]);
        p.nodes.push(fx);
        p.loop_range = LoopRange {
            enabled: true,
            start: Time::ZERO,
            end: Time::new(1, 750),
        };
        let mut player = Player::new(plan(&p));
        player.play();
        let out = frames(&mut player, 512);
        for (frame, x) in out.iter().enumerate() {
            assert_eq!(
                x[0],
                if frame < 11 { 0. } else { 1. },
                "frame {frame}, splitter={splitter}"
            );
        }
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_plays_short_ranges_through_the_last_aligned_frame() {
    let (mut p, _, instrument) = reference();
    p.patterns[0].notes[1].start = Time::new(95_992, 96_000);
    p.patterns[0].notes[1].duration = Time::new(8, 96_000);
    let mut fx = Node::new(NodeKind::Effect(Effect::Hollow), "Latency", 0., 0.);
    fx.controls.insert(Param::Bypass, 1.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(fx);
    let mut player = Player::new(plan(&p));
    player.seek(Time::new(191_992, 96_000));
    player.play();
    let mut samples = [[f32::NAN; 2]; 22];
    crate::live_tests::no_heap(|| {
        for chunk in samples.chunks_mut(3) {
            player.render(chunk, &mut ()).unwrap();
        }
    });
    for (i, sample) in samples.into_iter().enumerate() {
        assert_eq!(
            sample,
            if (11..19).contains(&i) {
                [1., -0.5]
            } else {
                [0.; 2]
            },
            "frame {i}"
        );
    }
    assert!(!player.active());
    assert_eq!(player.position(), 2.);
}
