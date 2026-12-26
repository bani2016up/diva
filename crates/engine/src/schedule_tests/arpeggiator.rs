use super::*;
use crate::MidiGate;

fn phrase(notes: Vec<Note>) -> (Project, Id, Id) {
    let (mut p, osc, instrument) = reference();
    p.placements.truncate(1);
    p.patterns[0].notes = notes;
    let arp = Node::new(NodeKind::Arpeggiator, "Pattern", 0., 0.);
    let id = arp.id;
    p.connections[0].to = id;
    p.connections.push(Connection::new(
        &arp,
        Port::Out,
        p.node(instrument).unwrap(),
        0,
    ));
    p.nodes.push(arp);
    (p, osc, id)
}

fn chord(pitches: &[u8]) -> (Project, Id, Id) {
    phrase(
        pitches
            .iter()
            .map(|&pitch| Note::new(pitch, Time::ZERO, Time::ONE, 100))
            .collect(),
    )
}

fn output(p: &Project, id: Id) -> Vec<MidiGate> {
    midi_preview(p).unwrap().remove(&id).unwrap()
}

fn pitches(p: &Project, id: Id) -> Vec<u8> {
    output(p, id).iter().map(|note| note.pitch).collect()
}

#[test]
fn one_held_note_repeats_on_the_eighth_note_grid_without_changing_the_pattern() {
    let (p, osc, id) = chord(&[48]);
    let original = p.patterns.clone();
    assert_eq!(output(&p, osc).len(), 1);
    assert_eq!(pitches(&p, id), [48; 8]);
    let sequence = Sequence::compile(&p).unwrap();
    let track = Track::prepare(&sequence.gates[&id], Clock::new(&p, 48_000).unwrap()).unwrap();
    assert_eq!(
        track
            .events
            .iter()
            .filter(|e| e.velocity > 0)
            .map(|e| e.frame)
            .collect::<Vec<_>>(),
        [0, 12_000, 24_000, 36_000, 48_000, 60_000, 72_000, 84_000]
    );
    assert_eq!(p.patterns, original);
}

#[test]
fn staggered_note_arrivals_and_releases_use_a_running_clock() {
    let (p, _, id) = phrase(vec![
        Note::new(60, Time::ZERO, Time::ONE, 90),
        Note::new(67, Time::new(1, 16), Time::new(5, 16), 70),
        Note::new(64, Time::new(1, 2), Time::new(1, 2), 80),
    ]);
    assert_eq!(pitches(&p, id), [60, 67, 60, 60, 60, 64, 60, 64]);
}

#[test]
fn schema_one_direction_lanes_keep_the_original_single_pass() {
    let (mut p, _, id) = chord(&[48, 52, 55]);
    let arp = node_mut(&mut p, id);
    arp.controls = [(Param::Direction, 0.), (Param::Bypass, 0.)].into();
    arp.sync.clear();
    automation(
        &mut p,
        Target::Node(id, Param::Direction),
        &[(Time::ZERO, 1.), (Time::new(1, 8), 0.)],
    );
    let reopened: Project = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(pitches(&reopened, id), [55, 52, 48]);
    assert_eq!(output(&reopened, id)[1].start, 1. / 3.);
}

fn set(p: &mut Project, id: Id, key: Param, value: f64) {
    let node = node_mut(p, id);
    node.sync.remove(&key);
    node.controls.insert(key, value);
}

fn choose(p: &mut Project, id: Id, key: Param, label: &str) {
    let index = key.spec().choices.iter().position(|&s| s == label).unwrap();
    set(p, id, key, index as f64);
}

#[test]
fn gate_overlap_gaps_and_repeated_pitches_have_exact_frame_boundaries() {
    let (mut p, _, id) = chord(&[48, 52]);
    for (gate, duration) in [(50., 6_000), (150., 18_000)] {
        set(&mut p, id, Param::ArpGate, gate);
        let seq = Sequence::compile(&p).unwrap();
        let clock = Clock::new(&p, 48_000).unwrap();
        for (i, event) in seq.gates[&id].iter().enumerate() {
            let frame = i as u64 * 12_000;
            assert_eq!(clock.at(event.start).unwrap(), frame);
            assert_eq!(clock.at(event.end).unwrap(), frame + duration);
        }
    }
    p.patterns[0].notes.truncate(1);
    let held = output(&p, id);
    assert_eq!(held.len(), 8);
    assert!(held.windows(2).all(|pair| pair[0].end == pair[1].start));
}

#[test]
fn every_deterministic_style_has_a_complete_four_note_cycle() {
    let (mut p, _, id) = chord(&[60, 62, 64, 65]);
    set(&mut p, id, Param::ArpRepeats, 1.);
    for (style, cycle) in [
        ("Up", "0123"),
        ("Down", "3210"),
        ("UpDown", "012321"),
        ("DownUp", "321012"),
        ("Up & Down", "01233210"),
        ("Down & Up", "32100123"),
        ("Converge", "0312"),
        ("Diverge", "2130"),
        ("Con & Diverge", "031213"),
        ("Pinky Up", "031323"),
        ("Pinky UpDown", "03132313"),
        ("Thumb Up", "010203"),
        ("Thumb UpDown", "01020302"),
        ("Play Order", "0123"),
        ("Chord Trigger", "0123"),
    ] {
        choose(&mut p, id, Param::ArpStyle, style);
        let expected = cycle
            .bytes()
            .map(|n| [60, 62, 64, 65][(n - b'0') as usize])
            .collect::<Vec<_>>();
        assert_eq!(pitches(&p, id), expected, "{style}");
        if style == "Chord Trigger" {
            assert!(output(&p, id).iter().all(|note| note.start == 0.));
        }
    }
}

#[test]
fn random_styles_recall_the_same_schedule_and_respect_their_draw_rules() {
    let (mut p, _, id) = chord(&[60, 62, 64, 65]);
    node_mut(&mut p, id)
        .sync
        .insert(Param::ArpRate, Division::try_from([1, 128]).unwrap());
    for style in ["Random Other", "Random Once", "Random"] {
        choose(&mut p, id, Param::ArpStyle, style);
        let notes = pitches(&p, id);
        let reopened: Project = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(notes, pitches(&reopened, id));
        assert_eq!(notes.len(), 128);
        if style == "Random" {
            assert!(notes.windows(2).any(|pair| pair[0] == pair[1]));
        } else {
            assert!(notes.windows(2).all(|pair| pair[0] != pair[1]));
            let (orders, remainder) = notes.as_chunks::<4>();
            assert!(remainder.is_empty());
            for &group in orders {
                let mut sorted = group;
                sorted.sort_unstable();
                assert_eq!(sorted, [60, 62, 64, 65]);
            }
            assert_eq!(
                orders[1..].iter().all(|next| next == &orders[0]),
                style == "Random Once"
            );
        }
    }
}

#[test]
fn free_and_synced_rates_and_gate_automation_follow_song_time() {
    let (mut p, _, id) = chord(&[60]);
    p.meter = Meter {
        beats: 3,
        denominator: 4,
    };
    for (division, spacing) in [([1, 8], 12_000), ([3, 16], 18_000), ([1, 12], 8_000)] {
        node_mut(&mut p, id)
            .sync
            .insert(Param::ArpRate, Division::try_from(division).unwrap());
        let seq = Sequence::compile(&p).unwrap();
        let clock = Clock::new(&p, 48_000).unwrap();
        assert_eq!(clock.at(seq.gates[&id][1].start).unwrap(), spacing);
    }
    set(&mut p, id, Param::ArpRate, 125.);
    p.bpm = 90.;
    automation(
        &mut p,
        Target::Node(id, Param::ArpGate),
        &[(Time::ZERO, 50.), (Time::new(1, 2), 100.)],
    );
    let seq = Sequence::compile(&p).unwrap();
    let clock = Clock::new(&p, 48_000).unwrap();
    let notes = &seq.gates[&id];
    assert_eq!(notes.len(), 16);
    assert_eq!(clock.at(notes[1].start).unwrap(), 6_000);
    assert_eq!(clock.at(notes[0].end).unwrap(), 3_000);
    assert_eq!(clock.at(notes[8].end).unwrap(), 54_000);
}

#[test]
fn played_order_staggered_chords_retrigger_and_pattern_offset() {
    let (mut p, _, id) = phrase(vec![
        Note::new(67, Time::ZERO, Time::ONE, 90),
        Note::new(60, Time::new(1, 16), Time::new(15, 16), 70),
        Note::new(64, Time::new(3, 16), Time::new(13, 16), 80),
    ]);
    choose(&mut p, id, Param::ArpStyle, "Play Order");
    assert_eq!(pitches(&p, id), [67, 60, 64, 67, 60, 64, 67, 60]);
    choose(&mut p, id, Param::ArpRetrigger, "Note");
    assert_eq!(&pitches(&p, id)[..5], [67, 67, 67, 60, 64]);
    assert_eq!(output(&p, id)[1].start, 1. / 16.);
    set(&mut p, id, Param::ArpOffset, 1.);
    assert_eq!(&pitches(&p, id)[..5], [67, 60, 60, 64, 67]);
}

#[test]
fn distance_steps_scale_sources_and_pitch_bounds() {
    let (mut p, _, id) = chord(&[48]);
    set(&mut p, id, Param::ArpSteps, 2.);
    assert_eq!(&pitches(&p, id)[..4], [48, 60, 72, 48]);
    set(&mut p, id, Param::ArpDistance, -12.);
    assert_eq!(&pitches(&p, id)[..4], [48, 36, 24, 48]);
    set(&mut p, id, Param::ArpDistance, 1.);
    choose(&mut p, id, Param::ArpUnit, "Octaves");
    assert_eq!(&pitches(&p, id)[..4], [48, 60, 72, 48]);
    choose(&mut p, id, Param::ArpUnit, "Scale degrees");
    assert_eq!(&pitches(&p, id)[..4], [48, 50, 52, 48]);
    p.scale = Scale {
        enabled: true,
        root: 0,
        mode: Mode::Minor,
    };
    set(&mut p, id, Param::ArpFollowScale, 1.);
    assert_eq!(&pitches(&p, id)[..4], [48, 50, 51, 48]);
    let mut changed = p.clone();
    changed.scale.mode = Mode::Major;
    assert!(!crate::same_schedule(&p, &changed));
    choose(&mut p, id, Param::ArpUnit, "Octaves");
    p.patterns[0].notes[0].pitch = 125;
    assert_eq!(pitches(&p, id), [125, 125, 125]);
    p.patterns[0].notes[0].pitch = 2;
    set(&mut p, id, Param::ArpDistance, -1.);
    assert_eq!(pitches(&p, id), [2, 2, 2]);
    p.patterns[0].notes[0].pitch = 48;
    p.scale.enabled = false;
    choose(&mut p, id, Param::ArpUnit, "Scale degrees");
    assert_eq!(&pitches(&p, id)[..4], [48, 46, 44, 48]);
}

#[test]
fn hold_adds_and_toggles_while_down_and_replaces_after_all_keys_are_up() {
    let (mut p, _, id) = phrase(vec![
        Note::new(48, Time::ZERO, Time::new(1, 2), 90),
        Note::new(55, Time::new(1, 16), Time::new(1, 16), 70),
        Note::new(55, Time::new(5, 16), Time::new(1, 16), 70),
        Note::new(60, Time::new(3, 4), Time::new(1, 16), 80),
    ]);
    set(&mut p, id, Param::ArpHold, 1.);
    assert_eq!(
        pitches(&p, id),
        [
            48, 55, 48, 48, 48, 48, 60, 60, 60, 60, 60, 60, 60, 60, 60, 60
        ]
    );
    assert_eq!(output(&p, id).last().unwrap().end, 2.);
    automation(
        &mut p,
        Target::Node(id, Param::ArpHold),
        &[(Time::ZERO, 1.), (Time::ONE, 0.)],
    );
    assert_eq!(pitches(&p, id).len(), 8);
}

#[test]
fn beat_retrigger_reopens_finite_strums_and_optionally_resets_velocity() {
    let (mut p, _, id) = chord(&[60, 64]);
    choose(&mut p, id, Param::ArpRetrigger, "Beat");
    choose(&mut p, id, Param::ArpInterval, "1/2");
    set(&mut p, id, Param::ArpRepeats, 1.);
    set(&mut p, id, Param::ArpVelocity, 1.);
    set(&mut p, id, Param::ArpTarget, 20.);
    let velocities = |p: &Project| output(p, id).iter().map(|g| g.velocity).collect::<Vec<_>>();
    assert_eq!(velocities(&p), [100, 80, 20, 20]);
    set(&mut p, id, Param::ArpVelocityReset, 1.);
    assert_eq!(velocities(&p), [100, 80, 100, 80]);
    assert_eq!(output(&p, id)[2].start, 0.5);
    set(&mut p, id, Param::ArpTarget, 0.);
    set(&mut p, id, Param::ArpDecay, 250.);
    assert_eq!(velocities(&p), [100, 100]);
}

#[test]
fn bypass_and_mute_flush_latched_gates_without_restarting_old_notes() {
    let (mut p, osc, id) = chord(&[60, 64]);
    p.patterns[0]
        .notes
        .iter_mut()
        .for_each(|n| n.duration = Time::new(1, 4));
    set(&mut p, id, Param::ArpHold, 1.);
    set(&mut p, id, Param::ArpGate, 150.);
    for target in [
        Target::Node(osc, Param::Mute),
        Target::Node(id, Param::Bypass),
    ] {
        p.curves.clear();
        automation(
            &mut p,
            target,
            &[(Time::ZERO, 0.), (Time::new(1, 2), 1.), (Time::ONE, 0.)],
        );
        let gates = output(&p, id);
        assert_eq!(gates.len(), 4);
        assert_eq!(gates.last().unwrap().end, 0.5);
    }
    p.curves.clear();
    set(&mut p, id, Param::Bypass, 1.);
    assert_eq!(output(&p, id), output(&p, osc));
}

#[test]
fn groove_uses_shared_timing_and_accents_for_each_generated_gate() {
    let (mut p, _, id) = chord(&[60, 64]);
    set(&mut p, id, Param::ArpGate, 50.);
    let straight = Sequence::compile(&p).unwrap();
    for (name, groove) in [("Swing", Groove::Swing), ("Push & Pull", Groove::PushPull)] {
        choose(&mut p, id, Param::ArpGroove, name);
        set(&mut p, id, Param::ArpGrooveAmount, 75.);
        let shifted = Sequence::compile(&p).unwrap();
        for (a, b) in straight.gates[&id].iter().zip(&shifted.gates[&id]) {
            assert_eq!(b.start, groove.position(a.start, p.meter, 75).unwrap());
            assert_eq!(b.end, groove.position(a.end, p.meter, 75).unwrap());
            assert_eq!(
                b.velocity,
                groove.velocity(a.start, p.meter, 75, a.velocity)
            );
        }
    }
    set(&mut p, id, Param::ArpGrooveAmount, 0.);
    assert_eq!(output(&p, id), straight.preview()[&id]);
}

#[test]
fn beat_markers_follow_the_song_grid_after_an_off_grid_arrival() {
    let (mut p, _, id) = phrase(vec![Note::new(
        60,
        Time::new(1, 16),
        Time::new(15, 16),
        100,
    )]);
    choose(&mut p, id, Param::ArpRetrigger, "Beat");
    choose(&mut p, id, Param::ArpInterval, "1/2");
    set(&mut p, id, Param::ArpRepeats, 1.);
    let preview = crate::midi_preview_with_restarts(&p).unwrap();
    assert_eq!(preview.restarts[&id], [Time::new(1, 16), Time::new(1, 2)]);
    assert_eq!(
        preview.gates[&id]
            .iter()
            .map(|gate| gate.start)
            .collect::<Vec<_>>(),
        [1. / 16., 0.5]
    );
}

#[test]
fn hold_and_repeats_rearm_for_a_new_chord_after_the_strum_is_finished() {
    let (mut p, _, id) = phrase(vec![
        Note::new(60, Time::ZERO, Time::new(1, 16), 100),
        Note::new(62, Time::new(1, 2), Time::new(1, 8), 90),
    ]);
    set(&mut p, id, Param::ArpHold, 1.);
    set(&mut p, id, Param::ArpRepeats, 1.);
    let notes = output(&p, id);
    assert_eq!(notes.len(), 2);
    assert_eq!((notes[0].pitch, notes[0].start), (60, 0.));
    assert_eq!((notes[1].pitch, notes[1].start), (62, 0.5));
}

#[test]
fn silent_infinite_generation_is_bounded_even_on_an_extremely_long_project() {
    let (mut p, _, id) = chord(&[60]);
    p.length = Time::bars(1_000_000);
    set(&mut p, id, Param::ArpHold, 1.);
    set(&mut p, id, Param::ArpVelocity, 1.);
    set(&mut p, id, Param::ArpTarget, 0.);
    set(&mut p, id, Param::ArpDecay, 1.);
    assert!(matches!(
        midi_preview(&p),
        Err(EngineError::ArpeggiatorLimit { .. })
    ));
    set(&mut p, id, Param::ArpRepeats, 1.);
    assert_eq!(output(&p, id).len(), 1);
}

#[test]
fn arpeggiator_keeps_a_combined_pitch_when_one_of_its_sources_is_muted() {
    let (mut p, osc, id) = chord(&[60]);
    let second = Node::new(NodeKind::Oscillator, "Unmuted source", 0., 0.);
    let join = Node::new(NodeKind::MidiCombiner, "Combined input", 0., 0.);
    let mut pattern = Pattern::new("Overlapping note", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, Time::new(1, 4), Time::new(3, 4), 90));
    p.placements
        .push(Placement::new(second.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections[0].to = join.id;
    p.connections.extend([
        Connection::new(&second, Port::Out, &join, 1),
        Connection::new(&join, Port::Out, p.node(id).unwrap(), 0),
    ]);
    let second_id = second.id;
    p.nodes.extend([second, join]);
    for (source, at) in [(osc, Time::new(1, 2)), (second_id, Time::new(3, 4))] {
        automation(
            &mut p,
            Target::Node(source, Param::Mute),
            &[(Time::ZERO, 0.), (at, 1.)],
        );
    }
    let gates = output(&p, id);
    assert_eq!(
        gates.iter().map(|gate| gate.start).collect::<Vec<_>>(),
        [0., 0.125, 0.25, 0.375, 0.5, 0.625]
    );
    assert_eq!(gates.last().unwrap().end, 0.75);
}

#[test]
fn random_other_finishes_each_shuffle_across_beat_retriggers_and_chord_changes() {
    let (mut p, _, id) = chord(&[60, 62, 64, 65]);
    p.patterns[0]
        .notes
        .push(Note::new(67, Time::new(3, 16), Time::new(13, 16), 100));
    choose(&mut p, id, Param::ArpStyle, "Random Other");
    choose(&mut p, id, Param::ArpRetrigger, "Beat");
    choose(&mut p, id, Param::ArpInterval, "1/4");
    set(&mut p, id, Param::ArpOffset, 2.);
    let notes = pitches(&p, id);
    let mut new_chord = notes[2..7].to_vec();
    new_chord.sort_unstable();
    assert_eq!(new_chord, [60, 62, 64, 65, 67]);
}

#[test]
fn synced_velocity_decay_keeps_the_same_musical_envelope_after_a_tempo_edit() {
    let (mut p, _, id) = chord(&[60]);
    set(&mut p, id, Param::ArpVelocity, 1.);
    set(&mut p, id, Param::ArpTarget, 20.);
    let envelope = |p: &Project| {
        output(p, id)
            .iter()
            .map(|gate| gate.velocity)
            .collect::<Vec<_>>()
    };
    for bpm in [128., 80.] {
        p.bpm = bpm;
        assert_eq!(envelope(&p), [100, 80, 60, 40, 20, 20, 20, 20]);
    }
    set(&mut p, id, Param::ArpDecay, 500.);
    assert_eq!(envelope(&p)[1], 40);
    p.bpm = 128.;
    assert_eq!(envelope(&p)[1], 63);
}
