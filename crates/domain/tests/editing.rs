use diva_domain::{Command::*, *};

fn setup() -> (Session, Id, Id, Id) {
    let mut p = Project::new("Song");
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let mut pattern = Pattern::new("MIDI 1", Time::bars(4));
    pattern
        .notes
        .push(Note::new(60, Time::ZERO, Time::new(1, 2), 80));
    let slice = Placement::new(osc.id, &pattern, Time::ONE);
    let ids = (osc.id, pattern.id, slice.id);
    p.nodes.push(osc);
    p.patterns.push(pattern);
    p.placements.push(slice);
    (Session::new(p).unwrap(), ids.0, ids.1, ids.2)
}

fn round_trip(s: &mut Session) {
    let project = s.snapshot();
    assert!(s.undo() && s.redo());
    assert_eq!(s.snapshot(), project);
    let json = serde_json::to_string(s.project()).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), *project);
}

#[test]
fn shared_patterns_propagate_note_edits_and_survive_last_placement_deletion() {
    let (mut s, _, pattern, first) = setup();
    s.execute(Repeat(first)).unwrap();
    let other = s.project().placements[1].clone();
    assert_eq!(other.start, Time::bars(5));
    assert_ne!(other.id, first);
    assert_eq!(other.pattern, pattern);
    let mut note = Note::new(60, Time::new(1, 2), Time::new(1, 4), 1);
    s.execute(AddNote(pattern, note.clone())).unwrap();
    note.pitch = 63;
    note.start = Time::ONE;
    note.velocity = 127;
    note.duration = Time::ONE;
    s.execute(EditNote(pattern, note.clone())).unwrap();
    s.execute(RenamePattern(pattern, "Chords".into())).unwrap();
    assert_eq!(s.project().pattern(other.pattern).unwrap().notes[1], note);
    assert_eq!(s.project().pattern(other.pattern).unwrap().name, "Chords");
    assert_eq!(s.project().uses(pattern), 2);
    round_trip(&mut s);
    s.execute(DeleteNote(pattern, note.id)).unwrap();
    assert_eq!(s.project().pattern(pattern).unwrap().notes.len(), 1);
    s.execute(DeletePlacements(vec![first, other.id])).unwrap();
    assert_eq!(s.project().uses(pattern), 0);
    assert_eq!(s.project().patterns.len(), 1);
    assert!(s.undo());
    assert_eq!(s.project().uses(pattern), 2);
}

#[test]
fn independent_copy_gets_new_pattern_and_note_ids_and_retains_slice_rate_and_row() {
    let (mut s, row, pattern, first) = setup();
    s.execute(Trim(first, Time::bars(2), Time::bars(4)))
        .unwrap();
    s.execute(SetRate(first, Time::bars(2))).unwrap();
    s.execute(Repeat(first)).unwrap();
    let before = s.snapshot();
    let copy_id = before.placements[1].id;
    s.execute(MakeIndependent(copy_id)).unwrap();
    let independent = s.project().placement(copy_id).unwrap();
    assert_eq!(independent.oscillator, row);
    assert_eq!(independent.start, Time::bars(3));
    assert_eq!(independent.offset, Time::ONE);
    assert_eq!(independent.duration, Time::ONE);
    assert_eq!(independent.rate, Time::bars(2));
    assert_ne!(independent.pattern, pattern);
    assert_eq!(s.project().placement(first).unwrap().pattern, pattern);
    let source = s.project().pattern(pattern).unwrap();
    let copied = s.project().pattern(independent.pattern).unwrap();
    assert_eq!(source.length, copied.length);
    assert_ne!(source.notes[0].id, copied.notes[0].id);
    assert_eq!(source.notes[0].velocity, copied.notes[0].velocity);
    round_trip(&mut s);
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
}

#[test]
fn empty_ranges_and_replacements_clamp_offsets_before_shortening_durations() {
    let (mut s, row, pattern, first) = setup();
    s.execute(PlaceRange(row, pattern, Time::bars(5), Time::bars(13)))
        .unwrap();
    assert_eq!(s.project().placements[1].end(), Time::bars(9));
    s.execute(PlaceRange(row, pattern, Time::bars(9), Time::bars(10)))
        .unwrap();
    assert_eq!(s.project().placements[2].duration, Time::ONE);
    s.execute(Trim(first, Time::bars(3), Time::bars(5)))
        .unwrap();
    let short = Pattern::new("Short", Time::bars(3));
    let tiny = Pattern::new("Tiny", Time::ONE);
    s.execute(Compound(vec![
        AddPattern(short.clone()),
        AddPattern(tiny.clone()),
    ]))
    .unwrap();
    s.execute(ReplacePattern(first, short.id)).unwrap();
    let placed = s.project().placement(first).unwrap();
    assert_eq!((placed.offset, placed.duration), (Time::ONE, Time::bars(2)));
    s.execute(ReplacePattern(first, tiny.id)).unwrap();
    let placed = s.project().placement(first).unwrap();
    assert_eq!((placed.offset, placed.duration), (Time::ZERO, Time::ONE));
    s.execute(ReplacePattern(first, pattern)).unwrap();
    assert_eq!(s.project().placement(first).unwrap().duration, Time::ONE);
    round_trip(&mut s);
}

#[test]
fn trimming_back_restores_source_material_and_colliding_rate_changes_are_rejected() {
    let (mut s, _, _, first) = setup();
    let original = s.project().placement(first).unwrap().clone();
    s.execute(Trim(first, Time::bars(2), Time::bars(3)))
        .unwrap();
    s.execute(Trim(first, original.start, original.end()))
        .unwrap();
    assert_eq!(s.project().placement(first).unwrap(), &original);
    s.execute(Repeat(first)).unwrap();
    let before = s.snapshot();
    assert!(s.execute(SetRate(first, Time::new(1, 2))).is_err());
    assert!(s.execute(Trim(first, Time::ZERO, Time::ONE)).is_err());
    assert!(s.execute(Trim(first, Time::ONE, Time::bars(6))).is_err());
    assert_eq!(s.snapshot(), before);
}

#[test]
fn multirow_moves_are_all_or_nothing_and_do_not_shift_automation() {
    let (mut s, row, pattern, first) = setup();
    let other = Node::new(NodeKind::Oscillator, "Other", 0., 200.);
    let second = Placement::new(
        other.id,
        s.project().pattern(pattern).unwrap(),
        Time::bars(2),
    );
    let volume = Target::Node(s.project().master().id, Param::Volume);
    s.execute(Compound(vec![
        AddNode(other),
        AddPlacement(second.clone()),
        AddCurve(volume),
        PlaceRange(row, pattern, Time::bars(6), Time::bars(7)),
    ]))
    .unwrap();
    let ids = vec![first, second.id];
    let before = s.snapshot();
    assert!(
        s.execute(MovePlacements(ids.clone(), Time::bars(-2)))
            .is_err()
    );
    assert!(
        s.execute(MovePlacements(ids.clone(), Time::bars(2)))
            .is_err()
    );
    assert!(
        s.execute(MovePlacements(vec![first, Id::new()], Time::ONE))
            .is_err()
    );
    assert_eq!(s.snapshot(), before);
    s.execute(MovePlacements(ids.clone(), Time::ONE)).unwrap();
    assert_eq!(s.project().placement(first).unwrap().start, Time::bars(2));
    assert_eq!(
        s.project().placement(second.id).unwrap().start,
        Time::bars(3)
    );
    assert_eq!(s.project().curves, before.curves);
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    s.execute(CopyPlacements(ids, Time::new(55, 2))).unwrap();
    assert_eq!(s.project().length, Time::bars(34));
    assert_eq!(s.project().uses(pattern), 5);
    assert_eq!(s.project().curves, before.curves);
    round_trip(&mut s);
    let copied = s.project().placements[3..].iter().map(|p| p.id).collect();
    s.execute(DeletePlacements(copied)).unwrap();
    assert_eq!(s.project().length, Time::bars(34));
}

#[test]
fn points_and_placements_extend_the_song_at_whole_bar_boundaries_only() {
    let (mut s, _, _, first) = setup();
    let volume = Target::Node(s.project().master().id, Param::Volume);
    s.execute(MovePlacements(vec![first], Time::bars(28)))
        .unwrap();
    assert_eq!(s.project().length, Time::bars(33));
    s.execute(AddCurve(volume)).unwrap();
    s.execute(SetPoint(volume, Time::new(67, 2), -8.)).unwrap();
    assert_eq!(s.project().length, Time::bars(34));
    s.execute(RemoveCurve(volume)).unwrap();
    assert_eq!(s.project().length, Time::bars(34));
}

#[test]
fn extending_a_shared_pattern_accounts_for_source_offset_rate_and_other_rows() {
    for rate in [Time::new(1, 2), Time::ONE, Time::bars(2)] {
        let (mut s, _, pattern, first) = setup();
        let other = Node::new(NodeKind::Oscillator, "Unchanged", 0., 200.);
        let use_elsewhere =
            Placement::new(other.id, s.project().pattern(pattern).unwrap(), Time::ZERO);
        s.execute(Compound(vec![
            AddNode(other),
            AddPlacement(use_elsewhere.clone()),
            Trim(first, Time::bars(2), Time::bars(4)),
            SetRate(first, rate),
        ]))
        .unwrap();
        let before = s.snapshot();
        let new_end = Time::bars(2) + Time::bars(5) / rate;
        s.execute(Trim(first, Time::bars(2), new_end)).unwrap();
        let source = s.project().pattern(pattern).unwrap();
        assert_eq!(source.length, Time::bars(6));
        assert_eq!(source.notes, before.patterns[0].notes);
        assert_eq!(
            s.project().placement(use_elsewhere.id),
            Some(&use_elsewhere)
        );
        let changed = s.project().placement(first).unwrap();
        assert_eq!(
            (changed.offset, changed.rate, changed.end()),
            (Time::ONE, rate, new_end)
        );
        assert!(s.undo());
        assert_eq!(s.snapshot(), before);
        assert!(s.redo());
        round_trip(&mut s);

        // A shorter use still refers to all the music in the expanded pattern.
        let added = Note::new(66, Time::bars(5), Time::ONE, 90);
        s.execute(AddNote(pattern, added.clone())).unwrap();
        s.execute(Trim(first, Time::bars(2), Time::bars(3)))
            .unwrap();
        let source = s.project().pattern(pattern).unwrap();
        assert_eq!(source.length, Time::bars(6));
        assert_eq!(source.notes.last(), Some(&added));
        s.execute(Trim(first, Time::bars(2), new_end)).unwrap();
        assert_eq!(
            s.project().pattern(pattern).unwrap().notes.last(),
            Some(&added)
        );
        assert_eq!(
            s.project().placement(use_elsewhere.id),
            Some(&use_elsewhere)
        );
    }
}

#[test]
fn replacing_an_independent_slice_preserves_a_valid_offset_into_an_extended_fraction() {
    let mut p = Project::new("Take");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let pattern = Pattern::new("Shared", Time::bars(2));
    let fine = Time::new(1, 1_000_000_000_000_000_001);
    let mut a = Placement::new(osc.id, &pattern, Time::ZERO);
    a.duration = Time::ONE;
    a.offset = fine;
    let mut b = Placement::new(osc.id, &pattern, Time::bars(4));
    b.duration = Time::new(1, 4);
    let (a_id, b_id, id) = (a.id, b.id, pattern.id);
    p.nodes.push(osc);
    p.patterns.push(pattern);
    p.placements.extend([a, b.clone()]);
    let mut s = Session::new(p).unwrap();
    s.execute(MakeIndependent(b_id)).unwrap();
    s.execute(Trim(a_id, Time::ZERO, Time::bars(3))).unwrap();
    assert_eq!(
        s.project().pattern(id).unwrap().length,
        Time::bars(3) + fine
    );
    s.execute(ReplacePattern(b_id, id)).unwrap();
    assert_eq!(s.project().placement(b_id), Some(&b));
    round_trip(&mut s);
}

#[test]
fn phrase_edits_validate_the_complete_chord_before_publishing_one_revision() {
    let (mut s, _, pattern, _) = setup();
    let next = Note::new(60, Time::new(1, 2), Time::new(1, 2), 94);
    s.execute(AddNote(pattern, next.clone())).unwrap();
    let before = s.snapshot();
    let mut notes = before.pattern(pattern).unwrap().notes.clone();
    for note in &mut notes {
        note.start = note.start + Time::new(1, 2);
    }
    s.execute(EditNotes(pattern, notes.clone())).unwrap();
    assert_eq!(s.project().pattern(pattern).unwrap().notes, notes);
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
    for invalid in [
        vec![notes[0].clone()],
        vec![next.clone(), next.clone()],
        vec![Note::new(60, Time::ONE, Time::ONE, 90)],
    ] {
        assert!(s.execute(EditNotes(pattern, invalid)).is_err());
    }
    assert!(
        s.execute(DeleteNotes(pattern, vec![Id::new(), next.id]))
            .is_err()
    );
    assert!(
        s.execute(DeleteNotes(pattern, vec![next.id, next.id]))
            .is_err()
    );
    assert_eq!(s.snapshot(), before);
    s.execute(DeleteNotes(pattern, notes.iter().map(|n| n.id).collect()))
        .unwrap();
    assert!(s.project().pattern(pattern).unwrap().notes.is_empty());
    assert!(s.undo());
    assert_eq!(s.snapshot(), before);
}
