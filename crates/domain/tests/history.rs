use diva_domain::{Command::*, *};

fn session() -> Session {
    Session::new(Project::new("Studio")).unwrap()
}

#[test]
fn committed_compound_edits_are_atomic_across_editors_and_restore_the_same_ids() {
    let mut s = session();
    let original = s.snapshot();
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let mut pattern = Pattern::new("Motif", Time::ONE);
    pattern
        .notes
        .push(Note::new(72, Time::ZERO, Time::ONE, 115));
    let placement = Placement::new(osc.id, &pattern, Time::ZERO);
    let keys = Node::new(NodeKind::Instrument, "Keys", 600., 0.);
    let midi = Connection::new(&osc, Port::Out, &keys, 0);
    let audio = Connection::new(&keys, Port::Out, original.master(), 0);
    let setup = Compound(vec![
        AddNode(osc),
        AddPlacement(placement),
        AddPattern(pattern),
        AddNode(keys),
        Connect(midi),
        Connect(audio),
        SetTempo(120.),
    ]);
    assert!(!s.is_dirty() && !s.can_undo() && !s.can_redo());
    assert!(s.execute(setup).unwrap());
    let arranged = s.snapshot();
    assert_eq!(original.nodes.len(), 1);
    assert_eq!(arranged.nodes.len(), 3);
    assert!(s.is_dirty() && s.can_undo() && !s.can_redo());
    s.mark_saved(s.revision());
    assert!(!s.is_dirty());
    assert!(s.undo());
    assert_eq!(s.snapshot(), original);
    assert!(s.is_dirty() && s.can_redo());
    assert!(!s.undo());
    assert!(s.redo());
    assert!(!s.redo() && !s.is_dirty());
    assert_eq!(s.snapshot(), arranged);
    assert_eq!(
        serde_json::from_slice::<Project>(&serde_json::to_vec(s.project()).unwrap()).unwrap(),
        *arranged
    );
    let reopened = Session::new((*arranged).clone()).unwrap();
    assert!(!reopened.is_dirty() && !reopened.can_undo());
}

#[test]
fn invalid_noop_and_cancelled_edits_preserve_both_stacks_and_selection_independent_state() {
    let mut s = session();
    let master = s.project().master().id;
    s.execute(SetTempo(100.)).unwrap();
    s.execute(MoveNode(master, -40., 29.)).unwrap();
    let moved = s.snapshot();
    s.undo();
    let stable = s.snapshot();
    let revision = s.revision();
    assert!(
        s.execute(Compound(vec![SetTempo(200.), DeleteNode(master)]))
            .is_err()
    );
    assert!(s.execute(SetTempo(f64::NAN)).is_err());
    assert!(!s.execute(SetTempo(100.)).unwrap());
    assert!(
        !s.execute(Compound(vec![SetTempo(201.), SetTempo(100.)]))
            .unwrap()
    );
    let preview = s.prepare(MoveNode(master, 10., 10.)).unwrap();
    assert_eq!(preview.project().master().x, 10.);
    drop(preview);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.snapshot(), stable);
    assert!(s.can_undo() && s.can_redo());
    assert!(s.redo());
    assert_eq!(s.snapshot(), moved);
    assert!(s.undo() && s.undo());
    assert!(!s.is_dirty());
}

#[test]
fn stale_gestures_and_late_saves_never_overwrite_later_edits() {
    let mut s = session();
    let stale = s.prepare(SetTempo(105.)).unwrap();
    let valid = s.prepare(SetTempo(110.)).unwrap();
    s.commit(valid).unwrap();
    let saved = s.revision();
    assert!(s.commit(stale).is_err());
    s.execute(SetTempo(115.)).unwrap();
    s.mark_saved(saved);
    assert!(s.is_dirty());
    assert!(s.undo());
    assert_eq!(s.project().bpm, 110.);
    assert!(!s.is_dirty());
    let mut other = Session::new(s.project().clone()).unwrap();
    assert!(other.commit(s.prepare(SetTempo(90.)).unwrap()).is_err());
    s.undo();
    s.execute(SetTempo(99.)).unwrap();
    assert!(s.is_dirty() && !s.can_redo());
    assert_ne!(s.revision(), saved);
}

#[test]
fn retired_ids_cannot_be_recycled_by_fresh_edits() {
    let mut s = session();
    let node = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    s.execute(AddNode(node.clone())).unwrap();
    s.undo();
    assert!(s.execute(AddNode(node.clone())).is_err());
    assert!(s.redo());
    s.execute(DeleteNode(node.id)).unwrap();
    assert!(s.execute(AddNode(node.clone())).is_err());
    assert!(s.undo());
    assert_eq!(s.project().node(node.id), Some(&node));
}

#[test]
fn nested_compounds_cannot_reconnect_or_change_entity_kind_under_an_existing_identity() {
    let mut s = session();
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let keys = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let bass = Node::new(NodeKind::Instrument, "Bass", 0., 0.);
    let mut audio = Connection::new(&keys, Port::Out, s.project().master(), 0);
    audio.controls.insert(Param::Send, -17.);
    s.execute(Compound(vec![
        AddNode(osc.clone()),
        AddNode(keys),
        AddNode(bass.clone()),
        Connect(audio.clone()),
    ]))
    .unwrap();
    let original = s.snapshot();
    audio.from = bass.id;
    let mut replacement = Node::new(NodeKind::Instrument, "Replacement", 0., 0.);
    replacement.id = osc.id;
    let reconnect = Compound(vec![Disconnect(audio.id), Compound(vec![Connect(audio)])]);
    let switch = Compound(vec![DeleteNode(osc.id), AddNode(replacement)]);
    let temporary = Node::new(NodeKind::Blender, "Mix", 0., 0.);
    let recycle = Compound(vec![
        AddNode(temporary.clone()),
        DeleteNode(temporary.id),
        AddNode(temporary),
    ]);
    for edit in [reconnect, switch, recycle] {
        assert!(s.execute(edit).is_err());
        assert_eq!(s.snapshot(), original);
    }
}

#[test]
fn a_compound_edit_cannot_reuse_a_note_identity_for_a_placement() {
    let mut s = session();
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let mut pattern = Pattern::new("One", Time::ONE);
    let note = Note::new(60, Time::ZERO, Time::ONE, 100);
    pattern.notes.push(note.clone());
    let mut slice = Placement::new(osc.id, &pattern, Time::ZERO);
    slice.id = note.id;
    s.execute(Compound(vec![AddNode(osc), AddPattern(pattern.clone())]))
        .unwrap();
    let before = s.snapshot();
    assert!(
        s.execute(Compound(vec![
            DeleteNote(pattern.id, note.id),
            AddPlacement(slice)
        ]))
        .is_err()
    );
    assert_eq!(s.snapshot(), before);
}

#[test]
fn settings_are_one_history_per_open_project_and_do_not_retime_the_music() {
    let mut s = session();
    let before = s.snapshot();
    let scale = Scale {
        enabled: true,
        root: 4,
        mode: Mode::Dorian,
    };
    let rhythm = Metronome {
        enabled: true,
        rhythm: Rhythm::Sixteenths,
    };
    let meter = Meter {
        beats: 7,
        denominator: 8,
    };
    let range = LoopRange {
        enabled: true,
        start: Time::new(3, 2),
        end: Time::bars(5),
    };
    for edit in [
        RenameProject("Renamed".into()),
        SetTempo(80.5),
        SetMeter(meter),
        SetLoop(range),
        SetScale(scale),
        SetMetronome(rhythm),
    ] {
        assert!(s.execute(edit).unwrap());
    }
    let after = s.snapshot();
    assert_eq!(after.name, "Renamed");
    assert_eq!(after.bpm, 80.5);
    assert_eq!(after.scale, scale);
    assert_eq!(after.metronome, rhythm);
    assert_eq!(after.meter, meter);
    assert_eq!(after.loop_range, range);
    for _ in 0..6 {
        assert!(s.undo());
    }
    assert_eq!(s.snapshot(), before);
    for _ in 0..6 {
        assert!(s.redo());
    }
    assert_eq!(s.snapshot(), after);
}

#[test]
fn trim_before_adding_the_pattern_keeps_final_state_validation_in_nested_edits() {
    for length in [Time::new(1, 2), Time::bars(2)] {
        let mut s = session();
        let initial = s.snapshot();
        let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
        let pattern = Pattern::new("New", Time::ONE);
        let placement = Placement::new(osc.id, &pattern, Time::ZERO);
        let id = placement.id;
        let edits = Compound(vec![
            AddNode(osc),
            AddPlacement(placement),
            Compound(vec![Trim(id, Time::ZERO, length)]),
        ]);
        assert!(s.execute(edits.clone()).is_err());
        assert_eq!(s.snapshot(), initial);
        s.execute(Compound(vec![edits, AddPattern(pattern)]))
            .unwrap();
        assert_eq!(s.project().placements[0].duration, length);
        assert_eq!(s.project().patterns[0].length, Time::ONE.max(length));
        assert!(s.undo());
        assert_eq!(s.snapshot(), initial);
    }
}

#[test]
fn compound_can_correct_a_temporary_source_end_overflow_before_validation() {
    let mut s = session();
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let pattern = Pattern::new("One", Time::ONE);
    let slice = Placement::new(osc.id, &pattern, Time::ZERO);
    let id = slice.id;
    s.execute(Compound(vec![
        AddNode(osc),
        AddPattern(pattern),
        AddPlacement(slice),
        SetRate(id, Time::new(1, 2)),
    ]))
    .unwrap();
    let original = s.snapshot();
    let tiny = Trim(id, Time::ZERO, Time::new(1, i64::MAX));
    assert!(s.execute(tiny.clone()).is_err());
    assert_eq!(s.snapshot(), original);
    s.execute(Compound(vec![tiny, Trim(id, Time::ZERO, Time::ONE)]))
        .unwrap();
    assert_eq!(s.project().placements[0].duration, Time::ONE);
    assert_eq!(s.project().patterns[0].length, Time::ONE);
    assert!(s.undo());
    assert_eq!(s.snapshot(), original);
}
