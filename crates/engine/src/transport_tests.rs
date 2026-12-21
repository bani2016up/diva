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
