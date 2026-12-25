use super::*;

// Original one-pass arpeggiation used by existing projects.
fn legacy_arp(name: &str) -> Node {
    let mut node = Node::new(NodeKind::Arpeggiator, name, 0., 0.);
    node.controls = [(Param::Direction, 0.), (Param::Bypass, 0.)].into();
    node.sync.clear();
    node
}

fn drum_split() -> (Project, Id, Id, Id, Id, Id) {
    let (mut p, osc, kit) = reference();
    p.connections.retain(|c| c.from != osc);
    p.patterns[0].notes = [(61, 126), (64, 78), (68, 95), (69, 115), (80, 81)]
        .into_iter()
        .map(|(pitch, v)| Note::new(pitch, Time::ZERO, Time::new(1, 4), v))
        .collect();
    let mut split = Node::new(NodeKind::Splitter, "Drums", 0., 0.);
    split.midi_split.enabled = true;
    let kick = MidiGroup::new("Kick", vec![PitchRange::one(61)]);
    let snare = MidiGroup::new("Snare", vec![PitchRange::new(64, 68), PitchRange::one(80)]);
    let (id, low, mid) = (split.id, kick.id, snare.id);
    split.midi_split.groups.extend([kick, snare]);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &split, 0),
        Connection::new(&split, Port::MidiGroup(low), p.node(kit).unwrap(), 0),
    ]);
    p.nodes.push(split);
    (p, osc, kit, id, low, mid)
}

#[test]
fn midi_splitter_partitions_a_chord_and_recombines_it_without_retiming_or_duplicate_attacks() {
    let (mut p, osc, kit, id, low, mid) = drum_split();
    let preview = crate::midi_preview(&p).unwrap();
    let pitches = |id| preview[&id].iter().map(|g| g.pitch).collect::<Vec<_>>();
    assert_eq!(pitches(low), [61, 61]);
    assert_eq!(pitches(mid), [64, 68, 80, 64, 68, 80]);
    assert_eq!(pitches(id), [69, 69]);
    assert_eq!(sample(&p), [1., -0.5]);
    let first = Node::new(NodeKind::MidiCombiner, "Drums", 0., 0.);
    let last = Node::new(NodeKind::MidiCombiner, "All", 0., 0.);
    let split = p.node(id).unwrap().clone();
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(&split, Port::MidiGroup(low), &first, 0),
        Connection::new(&split, Port::MidiGroup(mid), &first, 1),
        Connection::new(&first, Port::Out, &last, 0),
        Connection::new(&split, Port::Remainder, &last, 1),
        Connection::new(&last, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    let combined = last.id;
    p.nodes.extend([first, last]);
    let joined = crate::midi_preview(&p).unwrap();
    assert_eq!(joined[&combined], preview[&osc]);
    assert_eq!(sample(&p), [5., -2.5]);
    let mut player = crate::render::Player::new(plan(&p));
    player.audition(osc, 61, 83);
    let mut frame = [[0.; 2]; 1];
    player.render(&mut frame, &mut ()).unwrap();
    assert_eq!(frame, [[1., -0.5]]);
}

#[test]
fn midi_splitter_audition_filters_nested_routes_and_obeys_mute() {
    let (mut p, osc, kit, id, _, mid) = drum_split();
    let mut branch = Node::new(NodeKind::Splitter, "High", 0., 0.);
    branch.midi_split.enabled = true;
    let highs = MidiGroup::new("Accent", vec![PitchRange::new(68, 80)]);
    let port = Port::MidiGroup(highs.id);
    branch.midi_split.groups.push(highs);
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(id).unwrap(), Port::MidiGroup(mid), &branch, 0),
        Connection::new(&branch, port, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.push(branch);
    for muted in [false, true] {
        node_mut(&mut p, osc)
            .controls
            .insert(Param::Mute, if muted { 1. } else { 0. });
        let mut player = crate::render::Player::new(plan(&p));
        for pitch in [61, 64, 68, 69, 80, 127] {
            player.audition(osc, pitch, 120);
            let mut frame = [[0.; 2]; 1];
            player.render(&mut frame, &mut ()).unwrap();
            let audible = !muted && matches!(pitch, 68 | 80);
            assert_eq!(frame[0][0], if audible { 1. } else { 0. }, "at {pitch}");
        }
    }
}

#[test]
fn midi_splitter_live_reroute_releases_held_notes_and_audition_without_late_attacks_or_heap_work() {
    use crate::{live_tests::no_heap, render::Player};
    let (p, osc, _, split, _, _) = drum_split();
    let mut next = p.clone();
    node_mut(&mut next, split).midi_split.groups[0].ranges = vec![PitchRange::one(69)];
    assert!(!crate::same_schedule(&p, &next));
    for running in [true, false] {
        let mut player = Player::new(plan(&p));
        let mut score = Score::new(&next, 48_000, None).unwrap();
        let mut frames = [[0.; 2]; 127];
        no_heap(|| {
            if running {
                player.play();
            } else {
                player.audition(osc, 61, 100);
            }
            player.render(&mut frames, &mut ()).unwrap();
        });
        assert!(frames.iter().all(|s| s[0] == 1.));
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut frames, &mut ()).unwrap();
        });
        assert!(frames.iter().all(|s| s[0] == 0.), "running {running}");
        no_heap(|| {
            if running {
                player.seek(Time::ONE);
            } else {
                player.audition(osc, 69, 100);
            }
            player.render(&mut frames, &mut ()).unwrap();
        });
        assert!(frames.iter().all(|s| s[0] == 1.));
        if running {
            player.seek(Time::new(9, 8));
            player.render(&mut frames, &mut ()).unwrap();
            assert!(frames.iter().all(|s| s[0] == 0.));
        }
    }
}

#[test]
fn midi_splitter_uses_the_same_remainder_after_a_loop_and_changes_group_count_live() {
    let (mut p, _, kit, split, _, _) = drum_split();
    p.connections.iter_mut().find(|c| c.to == kit).unwrap().port = Port::Remainder;
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 4),
    };
    let mut player = crate::render::Player::new(plan(&p));
    player.play();
    let mut frames = vec![[0.; 2]; 24_037];
    player.render(&mut frames, &mut ()).unwrap();
    assert!(frames.iter().all(|s| s[0] == 1.));
    node_mut(&mut p, split)
        .midi_split
        .groups
        .push(MidiGroup::new("Other", vec![PitchRange::one(69)]));
    let mut score = Score::new(&p, 48_000, None).unwrap();
    crate::live_tests::no_heap(|| {
        player.refresh(&mut score).unwrap();
        player.render(&mut frames, &mut ()).unwrap();
    });
    assert!(frames.iter().all(|s| s[0] == 0.));
}

#[test]
fn midi_splitter_retains_active_displays_by_id_when_an_unwired_group_disappears() {
    let (mut p, osc, _, split, low, mid) = drum_split();
    let mut player = crate::render::Player::new(plan(&p));
    player.play();
    let mut frames = [[0.; 2]; 64];
    player.render(&mut frames, &mut ()).unwrap();
    let held = player.midi().snapshot();
    assert_eq!(held[&osc].len(), 5);
    assert_eq!(held[&low][0].pitch, 61);
    assert_eq!(held[&mid].len(), 3);
    assert_eq!(held[&split][0].pitch, 69);
    node_mut(&mut p, split).midi_split.groups.pop();
    let mut next = Score::new(&p, 48_000, None).unwrap();
    crate::live_tests::no_heap(|| player.refresh(&mut next).unwrap());
    let after = player.midi().snapshot();
    for key in [osc, low, split] {
        assert_eq!(after[&key], held[&key]);
    }
    assert!(!after.contains_key(&mid));
}

#[test]
fn midi_splitter_separate_paths_duplicate_intentionally_and_feed_an_arpeggiator() {
    let (mut p, osc, _, _, _, _) = drum_split();
    let mut split = Node::new(NodeKind::Splitter, "Layer", 0., 0.);
    let layer = MidiGroup::new("Hit", vec![PitchRange::one(61)]);
    let port = Port::MidiGroup(layer.id);
    let key = layer.id;
    split.midi_split = MidiSplit {
        enabled: true,
        groups: vec![layer],
    };
    let arp = legacy_arp("ARP");
    let dup = Node::new(NodeKind::Instrument, "Layer", 0., 0.);
    let arp_key = arp.id;
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &split, 0),
        Connection::new(&split, port, &arp, 0),
        Connection::new(&arp, Port::Out, &dup, 0),
        Connection::new(&dup, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([split, arp, dup]);
    let notes = crate::midi_preview(&p).unwrap();
    assert_eq!(notes[&key].len(), 2);
    assert!(notes[&arp_key].iter().all(|gate| gate.pitch == 61));
    assert_eq!(sample(&p), [2., -1.]);
}

#[test]
fn midi_splitter_keeps_the_first_arpeggiated_voice_when_the_rest_of_a_chord_moves() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut pair, _, kit, split, low, _) = drum_split();
    pair.patterns[0].notes = vec![
        Note::new(61, Time::ZERO, Time::ONE, 113),
        Note::new(63, Time::ZERO, Time::ONE, 94),
    ];
    node_mut(&mut pair, split).midi_split.groups[0]
        .ranges
        .push(PitchRange::one(63));
    let arp = legacy_arp("Arp");
    pair.connections.retain(|c| c.to != kit);
    pair.connections.extend([
        Connection::new(pair.node(split).unwrap(), Port::MidiGroup(low), &arp, 0),
        Connection::new(&arp, Port::Out, pair.node(kit).unwrap(), 0),
    ]);
    pair.nodes.push(arp);
    let mut single = pair.clone();
    node_mut(&mut single, split).midi_split.groups[0]
        .ranges
        .pop();
    for (before, after) in [(&pair, &single), (&single, &pair)] {
        let mut player = Player::new(plan(before));
        let mut score = Score::new(after, 48_000, None).unwrap();
        let mut buffer = vec![[0.; 2]; 12_000];
        player.play();
        no_heap(|| player.render(&mut buffer, &mut ()).unwrap());
        assert_eq!(buffer[11999], [1., -0.5]);
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut buffer, &mut ()).unwrap();
        });
        assert!(buffer.iter().all(|v| v[0] == 1.));
    }
}

fn verify_split_gate(before: &Project, after: &Project) {
    use crate::{live_tests::no_heap, render::Player};
    let mut player = Player::new(plan(before));
    let mut score = Score::new(after, 48_000, None).unwrap();
    let mut buffer = vec![[0.; 2]; 1_024];
    player.play();
    no_heap(|| player.render(&mut buffer, &mut ()).unwrap());
    assert_eq!(buffer[1023], [1., -0.5]);
    no_heap(|| {
        player.refresh(&mut score).unwrap();
        player.render(&mut buffer, &mut ()).unwrap();
    });
    assert!(buffer.iter().all(|v| v[0] == 1.));
}

#[test]
fn midi_splitter_removing_one_path_into_two_arpeggiators_keeps_the_other_gate() {
    let (mut p, osc, kit, split, low, _) = drum_split();
    p.patterns[0].notes = vec![Note::new(61, Time::ZERO, Time::ONE, 113)];
    let a = legacy_arp("A");
    let b = legacy_arp("B");
    let mix = Node::new(NodeKind::MidiCombiner, "Mix", 0., 0.);
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(split).unwrap(), Port::MidiGroup(low), &a, 0),
        Connection::new(p.node(osc).unwrap(), Port::Out, &mix, 0),
        Connection::new(&a, Port::Out, &mix, 1),
        Connection::new(&mix, Port::Out, &b, 0),
        Connection::new(&b, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.extend([a, b, mix]);
    let mut changed = p.clone();
    node_mut(&mut changed, split).midi_split.groups[0].ranges[0] = PitchRange::one(62);
    verify_split_gate(&p, &changed);
    verify_split_gate(&changed, &p);

    // Nonidentical releases through A survive coalescing at B. The held
    // contributions now outnumber the attacks in the updated graph.
    p.patterns[0]
        .notes
        .push(Note::new(63, Time::ZERO, Time::ONE, 113));
    node_mut(&mut p, split).midi_split.groups[0]
        .ranges
        .push(PitchRange::one(63));
    let mut changed = p.clone();
    node_mut(&mut changed, split).midi_split.groups[0].ranges[0] = PitchRange::one(62);
    verify_split_gate(&p, &changed);
}

#[test]
fn midi_splitter_preserves_a_held_single_note_when_an_arpeggiator_is_bypassed() {
    let (mut p, osc, kit) = reference();
    p.patterns[0].notes = vec![Note::new(61, Time::ZERO, Time::ONE, 113)];
    let arp = legacy_arp("Arp");
    let id = arp.id;
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &arp, 0),
        Connection::new(&arp, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.push(arp);
    let mut bypass = p.clone();
    node_mut(&mut bypass, id).controls.insert(Param::Bypass, 1.);
    verify_split_gate(&p, &bypass);
    verify_split_gate(&bypass, &p);
}

fn split_chord_and_arpeggiate(first: u8) -> (Project, Id, Id, Id) {
    let (mut p, osc, kit, split, low, _) = drum_split();
    p.patterns[0].notes = vec![
        Note::new(60, Time::ZERO, Time::ONE, 113),
        Note::new(64, Time::ZERO, Time::ONE, 94),
    ];
    node_mut(&mut p, split).midi_split.groups.truncate(1);
    node_mut(&mut p, split).midi_split.groups[0].ranges = vec![PitchRange::one(first)];
    let arp = legacy_arp("A");
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(split).unwrap(), Port::MidiGroup(low), &arp, 0),
        Connection::new(&arp, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.push(arp);
    (p, osc, kit, split)
}

#[test]
fn midi_splitter_changes_do_not_replay_a_held_or_already_routed_note_on_a_later_step() {
    use crate::{live_tests::no_heap, render::Player};
    for first in [60, 64] {
        let (p, _, _, split) = split_chord_and_arpeggiate(first);
        let mut next = p.clone();
        node_mut(&mut next, split).midi_split.groups[0].ranges = vec![PitchRange::new(60, 64)];
        let mut player = Player::new(plan(&p));
        let mut score = Score::new(&next, 48_000, None).unwrap();
        let mut buf = vec![[0.; 2]; 85_000];
        player.play();
        no_heap(|| player.render(&mut buf[..12_000], &mut ()).unwrap());
        assert_eq!(buf[11999][0], 1.);
        no_heap(|| {
            player.refresh(&mut score).unwrap();
            player.render(&mut buf, &mut ()).unwrap();
        });
        // The chord that was already played must never attack again at beat 3.
        // A routed high note remains held even if a lower pitch now precedes it.
        assert_eq!(
            buf[36_001][0],
            if first == 64 { 1. } else { 0. },
            "first {first}"
        );
        if first == 64 {
            assert!(buf[..84_000].iter().all(|v| v[0] == 1.));
        }
        assert_eq!(buf[84_000][0], 1., "the next placement attacks normally");
    }
}

#[test]
fn midi_splitter_preserves_the_longer_direct_voice_through_an_unchanged_bypassed_arpeggiator() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, osc, kit, split) = split_chord_and_arpeggiate(65);
    let mix = Node::new(NodeKind::MidiCombiner, "Mix", 0., 0.);
    let mut b = legacy_arp("B");
    b.controls.insert(Param::Bypass, 1.);
    let a = p.connections.iter().find(|c| c.to == kit).unwrap().from;
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(a).unwrap(), Port::Out, &mix, 0),
        Connection::new(p.node(osc).unwrap(), Port::Out, &mix, 1),
        Connection::new(&mix, Port::Out, &b, 0),
        Connection::new(&b, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.extend([mix, b]);
    let mut next = p.clone();
    node_mut(&mut next, split).midi_split.groups[0].ranges = vec![PitchRange::new(60, 64)];
    let mut player = Player::new(plan(&p));
    let mut score = Score::new(&next, 48_000, None).unwrap();
    let mut buf = vec![[0.; 2]; 72_000];
    player.play();
    no_heap(|| player.render(&mut buf[..12_000], &mut ()).unwrap());
    assert_eq!(buf[11999][0], 2.);
    no_heap(|| {
        player.refresh(&mut score).unwrap();
        player.render(&mut buf, &mut ()).unwrap();
    });
    assert!(buf.iter().all(|v| v[0] == 2.));
}

#[test]
fn midi_splitter_identical_direct_and_bypassed_paths_reuse_the_original_event_budget() {
    let (mut p, osc, kit) = reference();
    p.placements.truncate(1);
    p.patterns[0].notes = (0..400)
        .map(|i| Note::new(60, Time::new(i, 10_000_000), Time::new(1, 10_000_000), 80))
        .collect();
    let mut arp = legacy_arp("Bypass");
    arp.controls.insert(Param::Bypass, 1.);
    let mix = Node::new(NodeKind::MidiCombiner, "Mix", 0., 0.);
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &mix, 0),
        Connection::new(p.node(osc).unwrap(), Port::Out, &arp, 0),
        Connection::new(&arp, Port::Out, &mix, 1),
        Connection::new(&mix, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.extend([arp, mix]);
    Score::new(&p, 48_000, None).unwrap();
}

#[test]
fn midi_splitter_refresh_keeps_distinct_steps_from_parallel_arpeggiators() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, osc, kit) = reference();
    p.patterns[0].notes = vec![
        Note::new(60, Time::ZERO, Time::ONE, 113),
        Note::new(64, Time::ZERO, Time::ONE, 94),
    ];
    let up = legacy_arp("Up");
    let mut down = legacy_arp("Down");
    down.controls.insert(Param::Direction, 1.);
    let mix = Node::new(NodeKind::MidiCombiner, "Mix", 0., 0.);
    let join = mix.id;
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &up, 0),
        Connection::new(p.node(osc).unwrap(), Port::Out, &down, 0),
        Connection::new(&up, Port::Out, &mix, 0),
        Connection::new(&down, Port::Out, &mix, 1),
        Connection::new(&mix, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.extend([up, down, mix]);
    let mut player = Player::new(plan(&p));
    let mut score = Score::new(&p, 48_000, None).unwrap();
    let mut buf = vec![[0.; 2]; 40_000];
    player.play();
    no_heap(|| player.render(&mut buf[..12_000], &mut ()).unwrap());
    let held = player.midi().snapshot()[&join].clone();
    assert_eq!(held.len(), 2);
    assert!(held.iter().all(|n| n.start == 0.));
    no_heap(|| player.refresh(&mut score).unwrap());
    assert_eq!(player.midi().snapshot()[&join], held);
    no_heap(|| player.render(&mut buf, &mut ()).unwrap());
    let after = player.midi().snapshot()[&join].clone();
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|n| n.start == 0.5));
}

#[test]
fn midi_splitter_newly_displayed_group_obeys_suppressed_upstream_steps() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, _, kit, split) = split_chord_and_arpeggiate(60);
    let arp = p.connections.iter().find(|c| c.to == kit).unwrap().from;
    let mut second = Node::new(NodeKind::Splitter, "More", 0., 0.);
    second.midi_split.enabled = true;
    let other = second.id;
    p.connections
        .push(Connection::new(p.node(arp).unwrap(), Port::Out, &second, 0));
    p.nodes.push(second);
    let mut next = p.clone();
    node_mut(&mut next, split).midi_split.groups[0].ranges = vec![PitchRange::new(60, 64)];
    let added = MidiGroup::new("Extra", vec![PitchRange::one(64)]);
    let id = added.id;
    node_mut(&mut next, other).midi_split.groups.push(added);
    let mut player = Player::new(plan(&p));
    let mut score = Score::new(&next, 48_000, None).unwrap();
    let mut buf = vec![[0.; 2]; 60000];
    player.play();
    no_heap(|| {
        player.render(&mut buf[..12000], &mut ()).unwrap();
        player.refresh(&mut score).unwrap();
        player.render(&mut buf[12000..], &mut ()).unwrap();
    });
    let gates = player.midi().snapshot();
    assert!(gates[&arp].is_empty());
    assert_eq!(gates[&id], gates[&arp]);
}

#[test]
fn midi_splitter_new_parallel_route_never_extends_a_shorter_held_arp_step() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, osc, kit, split) = split_chord_and_arpeggiate(65);
    let group = p.node(split).unwrap().midi_split.groups[0].id;
    let arp = p.connections.iter().find(|c| c.to == kit).unwrap().from;
    let mix = Node::new(NodeKind::MidiCombiner, "Sum", 0., 0.);
    let join = mix.id;
    p.connections.retain(|c| c.to != kit && c.to != arp);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, p.node(arp).unwrap(), 0),
        Connection::new(p.node(arp).unwrap(), Port::Out, &mix, 0),
        Connection::new(p.node(split).unwrap(), Port::MidiGroup(group), &mix, 1),
        Connection::new(&mix, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.push(mix);
    for (bpm, remaining) in [(120., 48000), (240., 24000), (60., 96000)] {
        let mut next = p.clone();
        next.bpm = bpm;
        node_mut(&mut next, split).midi_split.groups[0].ranges = vec![PitchRange::one(60)];
        let mut player = Player::new(plan(&p));
        let mut score = Score::new(&next, 48_000, None).unwrap();
        player.play();
        let mut buf = vec![[0.; 2]; 12_000 + remaining];
        no_heap(|| {
            player.render(&mut buf[..12000], &mut ()).unwrap();
            player.refresh(&mut score).unwrap();
            player.render(&mut buf[12000..], &mut ()).unwrap();
        });
        let screen = player.midi().snapshot();
        assert!(screen[&group].is_empty());
        assert_eq!(screen[&arp][0].pitch, 64);
        assert_eq!(screen[&join], screen[&arp], "{bpm} BPM");
        assert!(buf.iter().all(|v| v[0] == 1.));
    }
}

#[test]
fn midi_splitter_a_different_future_occurrence_cannot_authorize_an_earlier_retrigger() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, osc, kit) = reference();
    p.patterns[0].notes = [60, 64]
        .map(|pitch| Note::new(pitch, Time::ZERO, Time::ONE, 113))
        .to_vec();
    let up = legacy_arp("Up");
    let mut down = legacy_arp("Down");
    down.controls.insert(Param::Direction, 1.);
    let mut split = Node::new(NodeKind::Splitter, "Lower", 0., 0.);
    split.midi_split.enabled = true;
    let group = MidiGroup::new("Low", vec![PitchRange::one(56)]);
    let id = split.id;
    let low = group.id;
    split.midi_split.groups.push(group);
    let bass = Node::new(NodeKind::Oscillator, "Bass", 0., 0.);
    let mut pattern = Pattern::new("Single", Time::ONE);
    pattern
        .notes
        .push(Note::new(55, Time::ZERO, Time::ONE, 102));
    p.placements
        .push(Placement::new(bass.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    let a = Node::new(NodeKind::MidiCombiner, "Parallel", 0., 0.);
    let b = Node::new(NodeKind::MidiCombiner, "Together", 0., 0.);
    let common = legacy_arp("Common");
    let output = common.id;
    p.connections.retain(|c| c.to != kit);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &up, 0),
        Connection::new(p.node(osc).unwrap(), Port::Out, &down, 0),
        Connection::new(&up, Port::Out, &a, 0),
        Connection::new(&down, Port::Out, &a, 1),
        Connection::new(&a, Port::Out, &b, 0),
        Connection::new(&bass, Port::Out, &split, 0),
        Connection::new(&split, Port::MidiGroup(low), &b, 1),
        Connection::new(&b, Port::Out, &common, 0),
        Connection::new(&common, Port::Out, p.node(kit).unwrap(), 0),
    ]);
    p.nodes.extend([bass, split, up, down, a, b, common]);
    let mut next = p.clone();
    node_mut(&mut next, id).midi_split.groups[0].ranges = vec![PitchRange::one(55)];
    let mut player = Player::new(plan(&p));
    let mut score = Score::new(&next, 48_000, None).unwrap();
    let mut buf = vec![[0.; 2]; 96_000];
    player.play();
    no_heap(|| {
        player.render(&mut buf[..12000], &mut ()).unwrap();
        player.refresh(&mut score).unwrap();
        player.render(&mut buf[12000..16000], &mut ()).unwrap();
    });
    assert_eq!(player.midi().snapshot()[&output][0].pitch, 60);
    assert_eq!(buf[12_000][0], 1.);
    no_heap(|| player.render(&mut buf[16000..], &mut ()).unwrap());
    assert!(buf.iter().all(|v| v[0] == 1.));
}

#[test]
fn midi_splitter_display_preserves_the_actual_start_when_a_step_moves_earlier() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, _, kit, split) = split_chord_and_arpeggiate(64);
    let arp = p.connections.iter().find(|c| c.to == kit).unwrap().from;
    let mut score = Score::new(&p, 48_000, None).unwrap();
    node_mut(&mut p, split).midi_split.groups[0].ranges = vec![PitchRange::new(60, 64)];
    let mut player = Player::new(plan(&p));
    let mut buf = vec![[0.; 2]; 72000];
    player.play();
    player.render(&mut buf, &mut ()).unwrap();
    let previous = player.midi().snapshot()[&arp].clone();
    assert_eq!(previous[0].start, 0.5);
    no_heap(|| player.refresh(&mut score).unwrap());
    assert_eq!(player.midi().snapshot()[&arp], previous);
}

#[test]
fn splitter_keeps_overlap_when_one_contributor_is_muted_and_closes_at_the_final_release() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, first, _) = merged_events(Time::new(64, 96_000));
    let join = p.connections[0].to;
    let group = MidiGroup::new("C", vec![PitchRange::one(60)]);
    let id = group.id;
    let mut split = Node::new(NodeKind::Splitter, "Hits", 0., 0.);
    split.midi_split = MidiSplit {
        enabled: true,
        groups: vec![group],
    };
    let cable = p.connections.iter_mut().find(|c| c.from == join).unwrap();
    cable.from = split.id;
    cable.port = Port::MidiGroup(id);
    p.connections
        .push(Connection::new(p.node(join).unwrap(), Port::Out, &split, 0));
    p.nodes.push(split);
    let preview = crate::midi_preview(&p).unwrap();
    assert_eq!(preview[&join], preview[&id]);
    assert_eq!(preview[&id].len(), 1);
    let mut player = Player::new(plan(&p));
    player.play();
    let mut frames = [[0.; 2]; 321];
    no_heap(|| player.render(&mut frames[..128], &mut ()).unwrap());
    node_mut(&mut p, first).controls.insert(Param::Mute, 1.);
    let mut score = Score::new(&p, 48_000, None).unwrap();
    no_heap(|| {
        player.refresh(&mut score).unwrap();
        player.render(&mut frames[128..], &mut ()).unwrap();
    });
    assert!(frames[..320].iter().all(|f| f[0] == 1.));
    assert_eq!(frames[320], [0.; 2]);
    assert!(player.midi().snapshot()[&id].is_empty());
}

#[test]
fn an_upstream_arpeggiator_can_still_send_a_pending_step_to_a_new_group() {
    use crate::{live_tests::no_heap, render::Player};
    let (mut p, osc, kit, split) = split_chord_and_arpeggiate(60);
    let id = p.node(split).unwrap().midi_split.groups[0].id;
    let arp = p.connections.iter().find(|c| c.to == kit).unwrap().from;
    p.connections.retain(|c| c.from == kit);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, p.node(arp).unwrap(), 0),
        Connection::new(p.node(arp).unwrap(), Port::Out, p.node(split).unwrap(), 0),
        Connection::new(
            p.node(split).unwrap(),
            Port::MidiGroup(id),
            p.node(kit).unwrap(),
            0,
        ),
    ]);
    let mut player = Player::new(plan(&p));
    player.play();
    let mut frames = vec![[0.; 2]; 48_001];
    no_heap(|| player.render(&mut frames[..12_000], &mut ()).unwrap());
    node_mut(&mut p, split).midi_split.groups[0].ranges = vec![PitchRange::one(64)];
    let mut score = Score::new(&p, 48_000, None).unwrap();
    no_heap(|| {
        player.refresh(&mut score).unwrap();
        player.render(&mut frames[12_000..], &mut ()).unwrap();
    });
    assert!(frames[12_000..48_000].iter().all(|f| f[0] == 0.));
    assert_eq!(frames[48_000][0], 1.);
    assert_eq!(player.midi().snapshot()[&id][0].pitch, 64);
}

#[test]
fn label_and_order_edits_keep_the_same_schedule_while_moving_a_pitch_changes_it() {
    let (p, _, _, split, _, _) = drum_split();
    let mut renamed = p.clone();
    let groups = &mut node_mut(&mut renamed, split).midi_split.groups;
    groups[0].name = "Low".into();
    groups.reverse();
    assert_eq!(
        crate::midi_preview(&p).unwrap(),
        crate::midi_preview(&renamed).unwrap()
    );
    assert!(crate::same_schedule(&p, &renamed));
    node_mut(&mut renamed, split).midi_split.groups[0]
        .ranges
        .push(PitchRange::one(69));
    assert!(!crate::same_schedule(&p, &renamed));
}
