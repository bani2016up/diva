use crate::{
    EngineError,
    clock::Clock,
    fixtures::*,
    frames_for_range, midi_preview,
    schedule::{Sequence, Track},
};
use diva_domain::*;

#[test]
fn absolute_clock_rounds_half_frames_up_and_duration_once() {
    let (mut p, _, _) = reference();
    let clock = Clock::new(&p, 48_000).unwrap();
    assert_eq!(clock.at(Time::new(1, 192_000)).unwrap(), 1);
    assert_eq!(clock.at(Time::new(3, 192_000)).unwrap(), 2);
    assert_eq!(clock.at(Time::new(1, 192_001)).unwrap(), 0);
    assert_eq!(clock.at(Time::new(3, 7)).unwrap(), 41_143);
    assert_eq!(
        frames_for_range(&p, 48_000, Time::ZERO, p.length, 0.5).unwrap(),
        216_000
    );
    assert_eq!(
        frames_for_range(&p, 44_100, Time::ZERO, p.length, 0.).unwrap(),
        176_400
    );
    assert_eq!(
        frames_for_range(
            &p,
            48_000,
            Time::ZERO,
            Time::new(1, 384_000),
            0.25 / 48_000.
        )
        .unwrap(),
        1
    );
    for (start, end, tail) in [
        (Time::ONE, Time::ONE, 0.),
        (Time::ONE, Time::ZERO, 0.),
        (Time::bars(-1), Time::ONE, 0.),
        (Time::ZERO, Time::bars(3), 0.),
        (Time::ZERO, Time::ONE, 30.1),
        (Time::ZERO, Time::ONE, f64::NAN),
    ] {
        assert!(frames_for_range(&p, 48_000, start, end, tail).is_err());
    }
    assert!(frames_for_range(&p, 96_000, Time::ZERO, Time::ONE, 0.).is_err());
    p.meter = Meter {
        beats: 7,
        denominator: 8,
    };
    p.bpm = 124.5;
    let clock = Clock::new(&p, 44_100).unwrap();
    let late = Time::new(8_000_001, 7);
    assert_eq!(
        clock.at(late).unwrap(),
        ((44_100_u128 * 60 * 8_000_001 + 124) / 249) as u64
    );
    assert_eq!(
        clock.at(Time::new(i64::MAX - 1, i64::MAX)).unwrap(),
        clock.at(Time::ONE).unwrap()
    );
    assert!(clock.at(Time::bars(i64::MAX)).is_err());
}

#[test]
fn delivery_log_is_identical_at_every_block_size_and_flushes_the_final_release() {
    let (p, osc, _) = reference();
    let sequence = Sequence::compile(&p).unwrap();
    let track = Track::prepare(&sequence.gates[&osc], Clock::new(&p, 48_000).unwrap()).unwrap();
    let expected = [
        (0, 60, 100),
        (24_000, 60, 0),
        (48_000, 64, 80),
        (96_000, 64, 0),
        (96_000, 60, 100),
        (120_000, 60, 0),
        (144_000, 64, 80),
        (192_000, 64, 0),
    ];
    for sizes in [
        &[64][..],
        &[127],
        &[128],
        &[256],
        &[64, 3, 511, 128, 127, 7],
    ] {
        let mut frame = 0;
        let mut got = Vec::new();
        for size in sizes.iter().cycle() {
            if frame >= 192_000 {
                break;
            }
            let end = (frame + size).min(192_000);
            for event in track.range(frame, end) {
                if event.frame == 96_000 && sizes[0] == 127 {
                    assert_eq!(event.frame - frame, 115)
                }
                if event.frame == 96_000 && sizes[0] == 128 {
                    assert_eq!(event.frame - frame, 0)
                }
                got.push((event.frame, event.pitch, event.velocity));
            }
            frame = end;
        }
        got.extend(
            track
                .range(frame, frame + 1)
                .iter()
                .filter(|e| e.velocity == 0)
                .map(|e| (e.frame, e.pitch, e.velocity)),
        );
        assert_eq!(got, expected);
    }
    assert!(track.range(72_000, 96_000).is_empty());
}

#[test]
fn rate_and_left_trim_omit_earlier_attacks_and_clip_the_final_release() {
    let (mut p, osc, _) = reference();
    p.placements.truncate(1);
    let slice = &mut p.placements[0];
    slice.start = Time::ONE;
    slice.offset = Time::new(1, 8);
    slice.duration = Time::new(1, 4);
    slice.rate = Time::bars(2);
    node_mut(&mut p, osc)
        .controls
        .insert(Param::VelocityScale, 150.);
    let midi = midi_preview(&p).unwrap();
    let notes = &midi[&osc];
    assert_eq!(notes.len(), 1);
    assert_eq!(
        (
            notes[0].pitch,
            notes[0].velocity,
            notes[0].start,
            notes[0].end
        ),
        (64, 120, 1.1875, 1.25)
    );
    p.patterns[0].notes[1].duration = Time::new(1, 1_000_000);
    let seq = Sequence::compile(&p).unwrap();
    let track = Track::prepare(&seq.gates[&osc], Clock::new(&p, 48_000).unwrap()).unwrap();
    assert_eq!(track.events[1].frame - track.events[0].frame, 1);
}

fn combiner() -> (Project, Id, Id, Id) {
    let (mut p, a, inst) = reference();
    p.placements.clear();
    p.patterns.clear();
    p.connections.remove(0);
    let b = Node::new(NodeKind::Oscillator, "B", 100., 0.);
    let join = Node::new(NodeKind::MidiCombiner, "Overlap", 150., 0.);
    let ids = (b.id, join.id);
    p.connections.extend([
        Connection::new(&b, Port::Out, &join, 1),
        Connection::new(p.node(a).unwrap(), Port::Out, &join, 0),
        Connection::new(&join, Port::Out, p.node(inst).unwrap(), 0),
    ]);
    p.nodes.extend([b, join]);
    (p, a, ids.0, ids.1)
}
fn add_notes(p: &mut Project, osc: Id, notes: &[(u8, i64, i64, u8)]) {
    let mut pat = Pattern::new("Contributions", Time::bars(2));
    pat.notes = notes
        .iter()
        .map(|&(pitch, start, end, vel)| {
            Note::new(pitch, Time::new(start, 4), Time::new(end - start, 4), vel)
        })
        .collect();
    p.placements.push(Placement::new(osc, &pat, Time::ZERO));
    p.patterns.push(pat);
}

#[test]
fn overlap_is_transitive_and_input_order_beats_cable_order_while_touching_intervals_retrigger() {
    let (mut p, a, b, join) = combiner();
    add_notes(
        &mut p,
        a,
        &[(60, 0, 2, 100), (60, 3, 5, 50), (67, 0, 2, 80)],
    );
    add_notes(
        &mut p,
        b,
        &[
            (60, 1, 4, 70),
            (60, 5, 6, 60),
            (67, 0, 1, 127),
            (64, 1, 3, 90),
        ],
    );
    let midi = midi_preview(&p).unwrap();
    let log: Vec<_> = midi[&join]
        .iter()
        .map(|note| (note.pitch, note.velocity, note.start, note.end))
        .collect();
    assert_eq!(
        log,
        [
            (60, 100, 0., 1.25),
            (67, 80, 0., 0.5),
            (64, 90, 0.25, 0.75),
            (60, 60, 1.25, 1.5)
        ]
    );
}

#[test]
fn mixer_mute_and_solo_truncate_contributions_without_resurrecting_them() {
    let (mut p, a, b, join) = combiner();
    add_notes(&mut p, a, &[(60, 0, 4, 100), (64, 0, 5, 80)]);
    add_notes(&mut p, b, &[(60, 1, 3, 70), (72, 4, 5, 85)]);
    automation(
        &mut p,
        Target::Node(a, Param::Mute),
        &[
            (Time::ZERO, 0.),
            (Time::new(1, 2), 1.),
            (Time::new(5, 8), 0.),
        ],
    );
    let midi = midi_preview(&p).unwrap();
    assert_eq!(midi[&join][0].end, 0.75);
    assert_eq!(midi[&join][1].end, 0.5);
    assert_eq!(midi[&join].len(), 3);
    node_mut(&mut p, b).controls.insert(Param::Solo, 1.);
    assert!(midi_preview(&p).unwrap()[&a].is_empty());
    node_mut(&mut p, b).controls.insert(Param::Mute, 1.);
    assert!(midi_preview(&p).unwrap()[&join].is_empty());
}

#[test]
fn arpeggiator_uses_shortest_gate_and_samples_bypass_and_direction_at_group_start() {
    let (mut p, osc, inst) = reference();
    p.patterns.clear();
    p.placements.clear();
    add_notes(
        &mut p,
        osc,
        &[
            (64, 0, 3, 90),
            (60, 0, 2, 100),
            (67, 0, 2, 50),
            (75, 4, 8, 90),
            (72, 4, 7, 80),
        ],
    );
    let mut arp = Node::new(NodeKind::Arpeggiator, "Arpeggiator", 0., 0.);
    arp.controls = [(Param::Direction, 0.), (Param::Bypass, 0.)].into();
    arp.sync.clear();
    let id = arp.id;
    p.connections[0].to = id;
    p.connections
        .push(Connection::new(&arp, Port::Out, p.node(inst).unwrap(), 0));
    p.nodes.push(arp);
    automation(
        &mut p,
        Target::Node(id, Param::Direction),
        &[(Time::ZERO, 1.), (Time::new(1, 8), 0.)],
    );
    automation(
        &mut p,
        Target::Node(id, Param::Bypass),
        &[(Time::ZERO, 0.), (Time::new(1, 8), 1.)],
    );
    let seq = Sequence::compile(&p).unwrap();
    let out = &seq.gates[&id];
    assert_eq!(
        out.iter().map(|g| g.pitch).collect::<Vec<_>>(),
        [67, 64, 60, 72, 75]
    );
    assert_eq!(
        (out[0].start, out[0].end, out[0].velocity),
        (Time::ZERO, Time::new(1, 6), 50)
    );
    assert_eq!(
        (out[2].start, out[2].end),
        (Time::new(1, 3), Time::new(1, 2))
    );
    assert_eq!((out[4].start, out[4].end), (Time::ONE, Time::bars(2)));
}

#[test]
fn rejects_an_overfull_prepared_event_window_but_accepts_long_sparse_tracks() {
    let (mut p, osc, _) = reference();
    p.placements.truncate(1);
    p.patterns[0].notes = (0..3000)
        .map(|i| Note::new(60, Time::new(i, 10_000_000), Time::new(1, 10_000_000), 100))
        .collect();
    let seq = Sequence::compile(&p).unwrap();
    let clock = Clock::new(&p, 48_000).unwrap();
    assert!(matches!(
        Track::prepare(&seq.gates[&osc], clock),
        Err(EngineError::Density { .. })
    ));
    for (i, note) in p.patterns[0].notes.iter_mut().enumerate() {
        note.start = Time::new(i as i64, 3000);
    }
    let seq = Sequence::compile(&p).unwrap();
    assert!(Track::prepare(&seq.gates[&osc], clock).is_ok());
}

#[test]
fn bend_segment_arpeggiator_switches_match_the_musical_chord_onset() {
    let (mut p, _, instrument) = reference();
    p.bpm = 240.;
    p.placements.truncate(1);
    let at = Time::new(1, 4);
    let change = Time::new(48001, 192000);
    p.patterns[0].notes = [60, 64, 67]
        .into_iter()
        .map(|pitch| Note::new(pitch, at, Time::new(1, 4), 92))
        .collect();
    let mut arp = Node::new(NodeKind::Arpeggiator, "Arpeggiator", 0., 0.);
    arp.controls = [(Param::Direction, 0.), (Param::Bypass, 0.)].into();
    arp.sync.clear();
    let id = arp.id;
    p.connections[0].to = id;
    p.connections.push(Connection::new(
        &arp,
        Port::Out,
        p.node(instrument).unwrap(),
        0,
    ));
    p.nodes.push(arp);
    for key in [Param::Direction, Param::Bypass] {
        automation(
            &mut p,
            Target::Node(id, key),
            &[(Time::ZERO, 0.), (change, 1.)],
        );
    }
    let seq = Sequence::compile(&p).unwrap();
    let out = &seq.gates[&id];
    assert_eq!(out[0].pitch, 60);
    assert!(out[1].start > at);
    let clock = Clock::new(&p, 48_000).unwrap();
    assert_eq!(clock.at(at).unwrap(), clock.at(change).unwrap());
    for key in [Param::Direction, Param::Bypass] {
        let target = Target::Node(id, key);
        assert_eq!(
            crate::control_value_at(&p, target, at, Some(48000)),
            Some(0.),
            "{key:?}"
        );
        assert_eq!(
            crate::control_value_at(&p, target, change, Some(48000)),
            Some(1.)
        );
    }
}

#[test]
fn bend_segment_midi_mute_and_solo_readouts_match_the_exact_gate_time() {
    for key in [Param::Mute, Param::Solo] {
        let (mut p, osc, _) = reference();
        p.bpm = 240.;
        p.placements.truncate(1);
        let at = Time::new(1, 4);
        let change = Time::new(48001, 192000);
        p.patterns[0].notes = vec![Note::new(60, at, Time::new(1, 4), 92)];
        let other = Node::new(NodeKind::Oscillator, "Second", 0., 0.);
        let id = if key == Param::Mute { osc } else { other.id };
        p.nodes.push(other);
        let target = Target::Node(id, key);
        automation(&mut p, target, &[(Time::ZERO, 1.), (change, 0.)]);
        let seq = Sequence::compile(&p).unwrap();
        assert!(seq.gates[&osc].is_empty());
        assert_eq!(
            crate::control_value_at(&p, target, at, Some(48000)),
            Some(1.),
            "{key:?}"
        );
        assert_eq!(
            crate::control_value_at(&p, target, change, Some(48000)),
            Some(0.)
        );
    }
}

mod arpeggiator;
