use super::*;
use crate::{live_tests::no_heap, render::Player};

fn arpeggiated_phrase(gate: f64) -> (Project, Id, Id, Id) {
    let (mut p, osc, instrument) = reference();
    p.placements.truncate(1);
    p.patterns[0].notes = vec![
        Note::new(60, Time::ZERO, Time::new(1, 8), 90),
        Note::new(64, Time::ZERO, Time::new(1, 8), 110),
    ];
    let mut arp = Node::new(NodeKind::Arpeggiator, "Pattern", 0., 0.);
    let id = arp.id;
    arp.controls.insert(Param::ArpGate, gate);
    arp.controls.insert(Param::ArpHold, 1.);
    p.connections[0].to = id;
    p.connections.push(Connection::new(
        &arp,
        Port::Out,
        p.node(instrument).unwrap(),
        0,
    ));
    p.nodes.push(arp);
    (p, osc, instrument, id)
}

#[test]
fn clocked_arpeggiator_renders_the_same_gates_at_different_buffer_sizes() {
    for gate in [50., 150.] {
        let (p, _, _, id) = arpeggiated_phrase(gate);
        let midi = crate::midi_preview(&p).unwrap();
        let clock = Clock::new(&p, 48_000).unwrap();
        let mut output = vec![[0.; 2]; clock.at(Time::ONE).unwrap() as usize];
        for chunk in [17, 128, 511, 4096] {
            let mut player = Player::new(plan(&p));
            player.play();
            no_heap(|| {
                for buffer in output.chunks_mut(chunk) {
                    player.render(buffer, &mut ()).unwrap();
                }
            });
            for (frame, sample) in output.iter().enumerate() {
                let bar = frame as f64 / 96_000.;
                let voices = midi[&id]
                    .iter()
                    .filter(|gate| gate.start <= bar && bar < gate.end)
                    .count();
                assert_eq!(
                    *sample,
                    [voices as f32, -0.5 * voices as f32],
                    "frame {frame} with {chunk}-frame buffers"
                );
            }
        }
    }
}

#[test]
fn clocked_arpeggiator_stop_seek_and_loop_wrap_clear_held_voices() {
    let (mut p, _, _, _) = arpeggiated_phrase(150.);
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::new(1, 16),
        end: Time::new(5, 16),
    };
    let mut player = Player::new(plan(&p));
    let mut output = vec![[0.; 2]; 48_031];
    no_heap(|| {
        player.seek(p.loop_range.start);
        player.play();
        player.render(&mut output, &mut ()).unwrap();
    });
    for (frame, sample) in output.iter().enumerate() {
        let offset = frame % 24_000;
        let voices = match offset {
            0..6_000 => 0.,
            18_000..24_000 => 2.,
            _ => 1.,
        };
        assert_eq!(*sample, [voices, -0.5 * voices], "frame {frame}");
    }
    no_heap(|| {
        player.seek(Time::new(1, 4));
        player.render(&mut output[..31], &mut ()).unwrap();
    });
    assert!(output[..31].iter().all(|sample| *sample == [1., -0.5]));
    no_heap(|| {
        player.stop();
        player.render(&mut output[..31], &mut ()).unwrap();
    });
    assert!(output[..31].iter().all(|sample| *sample == [0.; 2]));
}

#[test]
fn clocked_arpeggiator_live_mute_bypass_and_style_edits_release_old_attacks() {
    let (p, osc, _, arp) = arpeggiated_phrase(100.);
    for (id, param, value) in [
        (osc, Param::Mute, 1.),
        (arp, Param::Bypass, 1.),
        (arp, Param::ArpStyle, 1.),
    ] {
        let mut edited = p.clone();
        node_mut(&mut edited, id).controls.insert(param, value);
        let mut score = Score::new(&edited, 48_000, None).unwrap();
        let mut player = Player::new(plan(&p));
        let mut first = [[0.; 2]; 19];
        let mut later = vec![[0.; 2]; 11_982];
        player.play();
        no_heap(|| player.render(&mut first, &mut ()).unwrap());
        assert!(first.iter().all(|sample| *sample == [1., -0.5]));
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut later, &mut ()).unwrap();
        });
        assert!(later[..11_981].iter().all(|sample| *sample == [0.; 2]));
        let expected = if param == Param::ArpStyle {
            [1., -0.5]
        } else {
            [0.; 2]
        };
        assert_eq!(later[11_981], expected);
    }
}

#[test]
fn clocked_arpeggiator_routes_via_named_splitter_outputs_and_combiner() {
    let (mut p, _, instrument, id) = arpeggiated_phrase(150.);
    let mut splitter = Node::new(NodeKind::Splitter, "Register", 0., 0.);
    let low = MidiGroup::new("Low", vec![PitchRange::one(60)]);
    let port = Port::MidiGroup(low.id);
    splitter.midi_split = MidiSplit {
        enabled: true,
        groups: vec![low],
    };
    let combiner = Node::new(NodeKind::MidiCombiner, "Combine", 0., 0.);
    p.connections.retain(|edge| edge.to != instrument);
    p.connections.extend([
        Connection::new(p.node(id).unwrap(), Port::Out, &splitter, 0),
        Connection::new(&splitter, port, &combiner, 1),
        Connection::new(&splitter, Port::Remainder, &combiner, 0),
        Connection::new(&combiner, Port::Out, p.node(instrument).unwrap(), 0),
    ]);
    let combined = combiner.id;
    p.nodes.extend([splitter, combiner]);
    let preview = crate::midi_preview(&p).unwrap();
    assert_eq!(preview[&id], preview[&combined]);
    let mut player = Player::new(plan(&p));
    let mut output = vec![[0.; 2]; 18_001];
    player.play();
    no_heap(|| player.render(&mut output, &mut ()).unwrap());
    assert_eq!(output[11_999], [1., -0.5]);
    assert_eq!(output[12_000], [2., -1.]);
    assert_eq!(output[17_999], [2., -1.]);
    assert_eq!(output[18_000], [1., -0.5]);
}

#[test]
fn narrowing_a_midi_splitter_group_releases_only_the_removed_arpeggio_pitch() {
    for upstream in [false, true] {
        let (mut p, osc, instrument, arp) = arpeggiated_phrase(150.);
        let mut splitter = Node::new(NodeKind::Splitter, "Register", 0., 0.);
        let group = MidiGroup::new("Notes", vec![PitchRange::new(60, 64)]);
        let named = Port::MidiGroup(group.id);
        splitter.midi_split = MidiSplit {
            enabled: true,
            groups: vec![group],
        };
        let splitter_id = splitter.id;
        let (source, destination) = if upstream {
            (osc, arp)
        } else {
            (arp, instrument)
        };
        p.connections
            .retain(|edge| edge.from != source || edge.to != destination);
        p.connections.extend([
            Connection::new(p.node(source).unwrap(), Port::Out, &splitter, 0),
            Connection::new(&splitter, named, p.node(destination).unwrap(), 0),
        ]);
        p.nodes.push(splitter);
        let mut player = Player::new(plan(&p));

        let mut next = p.clone();
        node_mut(&mut next, splitter_id).midi_split.groups[0].ranges = vec![PitchRange::one(64)];
        let mut score = Score::new(&next, 48_000, None).unwrap();
        let mut buffer = vec![[0.; 2]; 36_001];
        player.play();
        no_heap(|| player.render(&mut buffer[..12_001], &mut ()).unwrap());
        assert_eq!(buffer[12_000], [2., -1.]);
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut buffer[12_001..], &mut ()).unwrap();
        });
        assert!(
            buffer[12_001..30_000]
                .iter()
                .all(|sample| *sample == [1., -0.5])
        );
        let expected = if upstream { [1., -0.5] } else { [0.; 2] };
        assert!(
            buffer[30_000..36_000]
                .iter()
                .all(|sample| *sample == expected)
        );
        assert_eq!(buffer[36_000], [1., -0.5]);
    }
}

#[test]
fn arpeggiator_keeps_a_sounding_pitch_when_a_duplicate_combiner_source_is_muted() {
    let (mut p, osc, _, arp) = arpeggiated_phrase(150.);
    let second = Node::new(NodeKind::Oscillator, "Unchanged route", 0., 0.);
    let join = Node::new(NodeKind::MidiCombiner, "Combined input", 0., 0.);
    p.patterns[0].notes.truncate(1);
    p.placements
        .push(Placement::new(second.id, &p.patterns[0], Time::ZERO));
    p.connections[0].to = join.id;
    p.connections.extend([
        Connection::new(&second, Port::Out, &join, 1),
        Connection::new(&join, Port::Out, p.node(arp).unwrap(), 0),
    ]);
    p.nodes.extend([second, join]);
    let mut next = p.clone();
    node_mut(&mut next, osc).controls.insert(Param::Mute, 1.);
    for frames in [64, 12_064] {
        let mut player = Player::new(plan(&p));
        let mut score = Score::new(&next, 48_000, None).unwrap();
        let mut before = vec![[0.; 2]; frames];
        let mut after = [[0.; 2]; 64];
        player.play();
        no_heap(|| player.render(&mut before, &mut ()).unwrap());
        assert!(before.iter().all(|sample| *sample == [1., -0.5]));
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut after, &mut ()).unwrap();
        });
        assert!(after.iter().all(|sample| *sample == [1., -0.5]));
    }
}
