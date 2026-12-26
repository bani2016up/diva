use diva_domain::{Command::*, *};

fn setup() -> (Session, Id, Id) {
    let mut p = Project::new("Drums");
    let osc = Node::new(NodeKind::Oscillator, "Hits", 0., 0.);
    let split = Node::new(NodeKind::Splitter, "Drums", 550., 0.);
    let ids = (osc.id, split.id);
    let route = Connection::new(&osc, Port::Out, &split, 0);
    p.nodes.extend([osc, split]);
    let mut session = Session::new(p).unwrap();
    session.execute(Connect(route)).unwrap();
    (session, ids.0, ids.1)
}

#[test]
fn midi_splitter_partition_is_total_and_reports_a_collision_at_a_shared_boundary() {
    let (mut s, osc, id) = setup();
    let node = s.project().node(id).unwrap();
    assert_eq!(node.input(), Some(Signal::Midi));
    assert_eq!(node.output(Port::Remainder), Some(Signal::Midi));
    assert_eq!(node.output(Port::A), None);
    assert_eq!(
        s.project().node(osc).unwrap().output(Port::Out),
        Some(Signal::Midi)
    );
    let drums = MidiGroup::new("Drums", vec![PitchRange::one(61), PitchRange::new(64, 68)]);
    let id_a = drums.id;
    s.execute(AddMidiGroup(id, drums)).unwrap();
    let previous = s.snapshot();
    let overlap = MidiGroup::new("Cymbals", vec![PitchRange::new(68, 72)]);
    let error = s
        .execute(AddMidiGroup(id, overlap))
        .unwrap_err()
        .to_string();
    for what in ["Drums", "Cymbals", "68"] {
        assert!(error.contains(what), "{error}");
    }
    for ranges in [
        vec![],
        vec![PitchRange::new(11, 10)],
        vec![PitchRange::one(128)],
        vec![PitchRange::one(61)],
    ] {
        assert!(
            s.execute(AddMidiGroup(id, MidiGroup::new("Test", ranges)))
                .is_err()
        );
    }
    assert_eq!(s.snapshot(), previous);
    let cymbals = MidiGroup::new("Cymbals", vec![PitchRange::new(69, 127)]);
    let id_b = cymbals.id;
    s.execute(AddMidiGroup(id, cymbals)).unwrap();
    let node = s.project().node(id).unwrap();
    assert_eq!(
        node.output_ports().collect::<Vec<_>>(),
        [
            Port::MidiGroup(id_a),
            Port::MidiGroup(id_b),
            Port::Remainder
        ]
    );
    assert_eq!(node.output(Port::VstBus(id_a)), None);
    assert_eq!(
        s.project()
            .node(osc)
            .unwrap()
            .output_ports()
            .collect::<Vec<_>>(),
        [Port::Out]
    );
    let split = &node.midi_split;
    for pitch in 0..=127 {
        let expected = match pitch {
            61 | 64..=68 => Port::MidiGroup(id_a),
            69..=127 => Port::MidiGroup(id_b),
            _ => Port::Remainder,
        };
        assert_eq!(split.route(pitch), expected);
    }
    assert!(s.undo());
    assert_eq!(s.snapshot(), previous);
    assert!(s.redo());
    assert_eq!(
        s.project().node(id).unwrap().midi_split.route(127),
        Port::MidiGroup(id_b)
    );
}

#[test]
fn midi_splitter_output_identity_survives_rename_and_reorder_and_disconnects_on_removal() {
    let (mut s, _, id) = setup();
    let mut a = MidiGroup::new("Kick", vec![PitchRange::one(61)]);
    let mut b = MidiGroup::new("Hats", vec![PitchRange::one(66), PitchRange::one(69)]);
    let hit = Node::new(NodeKind::Instrument, "Kit", 960., 0.);
    let cable = Connection::new(
        s.project().node(id).unwrap(),
        Port::MidiGroup(a.id),
        &hit,
        0,
    );
    s.execute(Compound(vec![
        AddMidiGroup(id, a.clone()),
        AddMidiGroup(id, b.clone()),
        AddNode(hit.clone()),
        Connect(cable.clone()),
    ]))
    .unwrap();
    let before = s.snapshot();
    a.name = "Low".into();
    s.execute(EditMidiGroup(id, a.clone())).unwrap();
    s.execute(MoveMidiGroup(id, a.id, 1)).unwrap();
    assert_eq!(
        s.project().node(id).unwrap().midi_split.groups,
        [b.clone(), a.clone()]
    );
    assert_eq!(s.project().connection(cable.id), Some(&cable));
    assert_eq!(s.project().branch_instruments(id)[0].id, hit.id);
    let selected = s.snapshot();
    b.ranges = vec![PitchRange::one(61)];
    assert!(s.execute(EditMidiGroup(id, b)).is_err());
    assert!(s.execute(SetSplitMidi(id, false)).is_err());
    assert_eq!(s.snapshot(), selected);
    s.execute(RemoveMidiGroup(id, a.id)).unwrap();
    assert!(s.project().connection(cable.id).is_none());
    assert!(s.execute(AddMidiGroup(id, a.clone())).is_err());
    assert!(
        s.execute(Connect(Connection::new(
            s.project().node(id).unwrap(),
            Port::MidiGroup(Id::new()),
            &hit,
            0
        )))
        .is_err()
    );
    assert!(s.undo());
    assert_eq!(s.snapshot(), selected);
    assert!(s.undo() && s.undo());
    assert_eq!(s.snapshot(), before);
}

#[test]
fn midi_splitter_preserves_audio_settings_and_old_document_shape() {
    let mut p = Project::new("Audio");
    let node = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    let id = node.id;
    p.nodes.push(node);
    let legacy = serde_json::to_string(&p).unwrap();
    assert!(!legacy.contains("midiSplit"));
    let mut s = Session::new(serde_json::from_str(&legacy).unwrap()).unwrap();
    let controls = s.project().node(id).unwrap().controls.clone();
    s.execute(SetSplitMidi(id, true)).unwrap();
    s.execute(AddMidiGroup(
        id,
        MidiGroup::new("All", vec![PitchRange::new(0, 127)]),
    ))
    .unwrap();
    let full = s.snapshot();
    s.execute(SetSplitMidi(id, false)).unwrap();
    let node = s.project().node(id).unwrap();
    assert_eq!(node.controls, controls);
    assert_eq!(node.input(), Some(Signal::Audio));
    assert_eq!(node.output(Port::A), Some(Signal::Audio));
    assert_eq!(node.output(Port::Remainder), None);
    s.execute(SetSplitMidi(id, true)).unwrap();
    assert_eq!(s.snapshot(), full);
    assert!(s.execute(SetSplitMidi(p.master().id, true)).is_err());
    let mut broken = p.clone();
    broken.nodes[0].midi_split.enabled = true;
    assert!(broken.validate().is_err());
}
