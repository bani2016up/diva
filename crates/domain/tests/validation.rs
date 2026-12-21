use diva_domain::*;

fn phrase() -> Project {
    let mut p = Project::new("Phrase");
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let keys = Node::new(NodeKind::Instrument, "Keys", 600., 0.);
    let mut pattern = Pattern::new("One", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, Time::ZERO, Time::new(1, 2), 100));
    p.placements
        .push(Placement::new(osc.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&osc, Port::Out, &keys, 0),
        Connection::new(&keys, Port::Out, p.master(), 0),
    ]);
    p.curves
        .push(Curve::new(Target::Node(keys.id, Param::Volume), 0.));
    p.nodes.extend([osc, keys]);
    p
}

#[test]
fn malformed_schema_time_identity_and_unsupported_bindings_fail_in_isolation() {
    let invalid: &[fn(&mut Project)] = &[
        |p| p.format = "Mock".into(),
        |p| p.schema_version = 2,
        |p| p.name.clear(),
        |p| p.nodes.remove(0).name.clear(),
        |p| p.nodes.push(Node::new(NodeKind::Master, "Extra", 1., 1.)),
        |p| p.length = Time::ZERO,
        |p| p.bpm = 241.,
        |p| p.bpm = f64::NAN,
        |p| p.meter.denominator = 0,
        |p| p.meter.beats = 0,
        |p| p.scale.root = 12,
        |p| p.loop_range.end = Time::bars(33),
        |p| p.loop_range.start = p.loop_range.end,
        |p| p.loop_range.start = Time::bars(-1),
        |p| p.nodes[1].x = f64::INFINITY,
        |p| p.nodes[2].name.clear(),
        |p| p.nodes[2].color = 32,
        |p| p.nodes[2].controls.clear(),
        |p| *p.nodes[2].controls.get_mut(&Param::Volume).unwrap() = -31.,
        |p| *p.nodes[2].controls.get_mut(&Param::Solo).unwrap() = 0.5,
        |p| p.connections[1].controls.clear(),
        |p| p.connections[0].display = Some(SignalDisplay::Peak),
        |p| p.id = p.placements[0].id,
        |p| p.patterns[0].notes[0].id = p.curves[0].points[0].id,
        |p| p.placements[0].oscillator = p.nodes[2].id,
        |p| p.placements[0].pattern = Id::new(),
        |p| p.placements[0].start = Time::bars(-1),
        |p| p.placements[0].start = Time::bars(i64::MAX),
        |p| p.placements[0].duration = Time::ZERO,
        |p| p.placements[0].offset = Time::ONE,
        |p| p.placements[0].rate = Time::new(1, 3),
        |p| p.placements[0].rate = Time::bars(2),
        |p| p.patterns[0].length = Time::ZERO,
        |p| p.patterns[0].notes[0].velocity = 0,
        |p| p.patterns[0].notes[0].pitch = 128,
        |p| p.patterns[0].notes[0].start = Time::bars(-1),
        |p| p.patterns[0].notes[0].duration = Time::ZERO,
        |p| p.patterns[0].notes[0].duration = Time::bars(2),
        |p| p.curves[0].target = Target::Node(p.nodes[1].id, Param::Volume),
        |p| p.curves[0].target = Target::Connection(p.connections[0].id, Param::Send),
        |p| p.curves[0].points.clear(),
        |p| p.curves[0].base = -3.,
        |p| p.curves[0].override_value = Some(8.),
        |p| p.curves[0].points[0].time = Time::bars(33),
        |p| p.curves[0].points[0].value = f64::NAN,
        |p| {
            p.curves[0]
                .points
                .extend([Point::new(Time::ZERO, 1.), Point::new(Time::ZERO, 2.)])
        },
        |p| p.curves.push(Curve::new(p.curves[0].target, 0.)),
    ];
    let original = phrase();
    original.validate().unwrap();
    for (index, corrupt) in invalid.iter().enumerate() {
        let mut damaged = original.clone();
        corrupt(&mut damaged);
        assert!(damaged.validate().is_err(), "accepted invalid case {index}");
    }
    original.validate().unwrap();
}

#[test]
fn note_and_placement_intersections_are_rejected_but_touching_is_legal() {
    let mut p = phrase();
    p.patterns[0]
        .notes
        .push(Note::new(60, Time::new(1, 2), Time::new(1, 2), 1));
    p.patterns[0]
        .notes
        .push(Note::new(62, Time::ZERO, Time::ONE, 127));
    p.placements
        .push(Placement::new(p.nodes[1].id, &p.patterns[0], Time::ONE));
    p.validate().unwrap();
    p.patterns[0].notes[1].start = Time::new(1, 4);
    assert!(p.validate().is_err());
    p.patterns[0].notes[1].pitch = 61;
    p.placements[1].start = Time::new(1, 2);
    assert!(p.validate().is_err());
}

#[test]
fn typed_ports_explain_invalid_routes_and_alternatives() {
    let p = phrase();
    let chord = &p.nodes[1];
    let keys = &p.nodes[2];
    for (from, port, to, input) in [
        (chord, Port::Out, p.master(), 0),
        (p.master(), Port::Out, keys, 0),
        (chord, Port::A, keys, 0),
        (chord, Port::Out, keys, 1),
        (keys, Port::Out, chord, 0),
        (keys, Port::Out, keys, 0),
        (chord, Port::Out, keys, 0),
    ] {
        let mut invalid = p.clone();
        invalid
            .connections
            .push(Connection::new(from, port, to, input));
        let message = invalid.validate().unwrap_err().to_string();
        assert!(
            message.contains(&from.name) && message.contains(&to.name),
            "{message}"
        );
        assert!(message.contains("input"), "{message}");
    }
    let mut direct = p.clone();
    direct
        .connections
        .push(Connection::new(chord, Port::Out, p.master(), 0));
    assert!(
        direct
            .validate()
            .unwrap_err()
            .to_string()
            .contains("Instrument")
    );
    let mut occupied = p.clone();
    let second = Node::new(NodeKind::Oscillator, "Other", 0., 0.);
    occupied
        .connections
        .push(Connection::new(&second, Port::Out, keys, 0));
    occupied.nodes.push(second);
    assert!(
        occupied
            .validate()
            .unwrap_err()
            .to_string()
            .contains("MIDI Combiner")
    );
}

#[test]
fn combiners_accept_two_distinct_inputs_and_splitters_reject_a_second() {
    let mut p = phrase();
    let other = Node::new(NodeKind::Oscillator, "Other", 0., 0.);
    let merge = Node::new(NodeKind::MidiCombiner, "Merge", 0., 0.);
    let split = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    let extra = Node::new(NodeKind::Instrument, "Extra", 0., 0.);
    p.connections.extend([
        Connection::new(&p.nodes[1], Port::Out, &merge, 0),
        Connection::new(&other, Port::Out, &merge, 1),
        Connection::new(&p.nodes[2], Port::Out, &split, 0),
        Connection::new(&split, Port::A, p.master(), 0),
        Connection::new(&split, Port::B, p.master(), 0),
    ]);
    p.nodes.extend([other, merge, split.clone(), extra.clone()]);
    p.validate().unwrap();
    let mut invalid = p.clone();
    invalid.connections[3].input = 0;
    assert!(invalid.validate().is_err());
    invalid = p.clone();
    invalid.connections[3].from = p.nodes[1].id;
    assert!(invalid.validate().is_err());
    invalid = p.clone();
    invalid
        .connections
        .push(Connection::new(&extra, Port::Out, &split, 0));
    assert!(
        invalid
            .validate()
            .unwrap_err()
            .to_string()
            .contains("Blender")
    );
}

#[test]
fn topology_includes_isolated_nodes_and_rejects_even_disconnected_cycles() {
    let mut p = phrase();
    let a = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 0., 0.);
    let b = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    let isolated = Node::new(NodeKind::Blender, "Empty", 0., 0.);
    p.nodes.extend([b.clone(), a.clone(), isolated.clone()]);
    p.connections.push(Connection::new(&a, Port::Out, &b, 0));
    let order = p.topological_order().unwrap();
    let index = |id| order.iter().position(|&n| n == id).unwrap();
    assert!(index(a.id) < index(b.id));
    assert!(index(p.nodes[1].id) < index(p.nodes[2].id));
    assert!(index(p.nodes[2].id) < index(p.master().id));
    assert!(order.contains(&isolated.id));
    p.connections.push(Connection::new(&b, Port::Out, &a, 0));
    assert!(p.validate().unwrap_err().to_string().contains("cycle"));
}

#[test]
fn cycle_diagnostics_identify_an_offending_port_even_if_master_is_blocked() {
    let mut p = phrase();
    let a = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 0., 0.);
    let b = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    p.nodes.extend([a.clone(), b.clone()]);
    p.connections.extend([
        Connection::new(&a, Port::Out, &b, 0),
        Connection::new(&b, Port::Out, &a, 0),
        Connection::new(&a, Port::Out, p.master(), 0),
    ]);
    let message = p.validate().unwrap_err().to_string();
    assert!(
        message.contains("Delay") && message.contains("EQ"),
        "{message}"
    );
    assert!(!message.contains("Master"), "{message}");
}

#[test]
fn direct_topology_query_rejects_duplicate_source_id_without_panicking() {
    let mut p = phrase();
    p.nodes.push(p.nodes[1].clone());
    assert!(p.topological_order().is_err());
}

#[test]
fn shared_paths_remain_neutral_even_when_instrument_colors_match() {
    let mut p = phrase();
    p.nodes[2].color = 5;
    let mut second = Node::new(NodeKind::Instrument, "Bass", 0., 0.);
    second.color = 5;
    let fx = Node::new(NodeKind::Effect(Effect::Reverb), "Reverb", 0., 0.);
    p.nodes.extend([second.clone(), fx.clone()]);
    p.connections
        .push(Connection::new(&p.nodes[2], Port::Out, &fx, 0));
    assert_eq!(p.branch_color(p.nodes[1].id), Some(5));
    assert_eq!(p.branch_color(fx.id), Some(5));
    assert_eq!(p.branch_color(p.master().id), None);
    p.connections
        .push(Connection::new(&second, Port::Out, &fx, 0));
    assert_eq!(p.branch_color(fx.id), None);
    assert_eq!(p.connection_color(p.connections[2].id), Some(5));
    p.connections
        .push(Connection::new(&p.nodes[1], Port::Out, &second, 0));
    assert_eq!(p.branch_color(p.nodes[1].id), None);
    assert_eq!(p.connection_color(p.connections[0].id), Some(5));
    p.validate().unwrap();
}

#[test]
fn solo_is_per_class_and_mute_wins_including_automated_switches() {
    let mut p = phrase();
    let mut other = Node::new(NodeKind::Instrument, "Bass", 0., 0.);
    other.controls.insert(Param::Solo, 1.);
    let mut gate = Curve::new(Target::Node(other.id, Param::Mute), 0.);
    gate.points.push(Point::new(Time::ONE, 1.));
    p.curves.push(gate);
    p.nodes.push(other.clone());
    assert!(p.audible(p.nodes[1].id, Time::ZERO));
    assert!(!p.audible(p.nodes[2].id, Time::ZERO));
    assert!(p.audible(other.id, Time::ZERO));
    assert!(!p.audible(other.id, Time::ONE));
    p.nodes[2].controls.insert(Param::Solo, 1.);
    assert!(p.audible(p.nodes[2].id, Time::ZERO));
    p.validate().unwrap();
}

#[test]
fn groups_have_distinct_members_and_asset_references_are_structural() {
    let mut p = phrase();
    let group = Group::new("Pair", 0, vec![p.nodes[1].id, p.nodes[2].id]);
    p.groups.push(group.clone());
    p.validate().unwrap();
    p.groups.push(Group::new("Another", 1, group.members));
    assert!(p.validate().is_err());
    p.groups.pop();
    let patch = Patch {
        id: Id::new(),
        bank: "Demo".into(),
        version: "1".into(),
        definition: Id::new(),
    };
    p.nodes[2].patch = Some(patch.clone());
    assert!(p.validate().is_err());
    p.assets.push(Asset {
        id: patch.definition,
        kind: AssetKind::Definition,
        path: "Assets/demo/patch.sfz".into(),
        bytes: 42,
        checksum: "0".repeat(64),
        patches: vec![patch.id],
    });
    let mut layer = p.nodes[2].clone();
    layer.id = Id::new();
    p.nodes.push(layer);
    p.validate().unwrap();
    let encoded = serde_json::to_value(&p).unwrap();
    assert_eq!(encoded["nodes"][2]["patch"]["implementation"], "sfizz");
    assert_eq!(serde_json::from_value::<Project>(encoded).unwrap(), p);
    p.assets[0].patches = vec![Id::new()];
    assert!(p.validate().is_err());
}

#[test]
fn branch_instruments_identify_midi_destinations_and_shared_audio_sources_once_in_project_order() {
    let mut p = phrase();
    let arp = Node::new(NodeKind::Arpeggiator, "Up", 0., 0.);
    let second = Node::new(NodeKind::Instrument, "Bass", 0., 0.);
    let fx = Node::new(NodeKind::Effect(Effect::Reverb), "Reverb", 0., 0.);
    let dry = Node::new(NodeKind::Effect(Effect::Eq), "Unused", 0., 0.);
    p.connections.extend([
        Connection::new(&p.nodes[1], Port::Out, &arp, 0),
        Connection::new(&arp, Port::Out, &second, 0),
        Connection::new(&second, Port::Out, &fx, 0),
        Connection::new(&p.nodes[2], Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    p.nodes
        .extend([second.clone(), fx.clone(), arp.clone(), dry.clone()]);
    p.validate().unwrap();
    let expected = vec![&p.nodes[2], &p.nodes[3]];
    assert_eq!(p.branch_instruments(p.nodes[1].id), expected);
    assert_eq!(p.branch_instruments(arp.id), [&p.nodes[3]]);
    assert_eq!(p.branch_instruments(second.id), [&p.nodes[3]]);
    assert_eq!(p.branch_instruments(fx.id), expected);
    assert_eq!(p.branch_instruments(p.master().id), expected);
    assert!(p.branch_instruments(dry.id).is_empty());
    assert!(p.branch_instruments(Id::new()).is_empty());
    assert_eq!(p.branch_color(fx.id), None);
    assert_eq!(p.branch_color(p.master().id), None);
}
