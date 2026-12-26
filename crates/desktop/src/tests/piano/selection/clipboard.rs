use super::*;

#[test]
fn phrase_editing_cut_and_paste_rebases_exact_onsets_when_the_common_delta_overflows() {
    let source_start = Time::new(1, (1_i64 << 60) + 1);
    let destination = Time::new(1, 16);
    assert!(destination.checked_sub(source_start).is_err());
    for bars in [2, 3] {
        let mut source = vec![Note::new(60, source_start, Time::ONE, 90)];
        if bars == 3 {
            source.push(Note::new(67, source_start + Time::ONE, Time::ONE, 71));
        }
        let (mut rt, id, pattern) = keyboard(source.clone(), bars);
        select_mode(&mut rt, id);
        cmd(&mut rt, 'a');
        cmd(&mut rt, 'x');
        assert!(notes(&rt, pattern).is_empty());
        key(&mut rt, Key::Right, Mods::NONE);
        cmd(&mut rt, 'v');
        let pasted = notes(&rt, pattern);
        assert_eq!(pasted.len(), source.len());
        for (i, (copy, original)) in pasted.iter().zip(&source).enumerate() {
            assert_ne!(copy.id, original.id);
            assert_eq!(copy.start, destination + Time::bars(i as i64));
            assert_eq!(copy.end(), destination + Time::bars(i as i64 + 1));
            assert_eq!(
                (copy.pitch, copy.velocity),
                (original.pitch, original.velocity)
            );
        }
        assert!(rt.state.notice.is_none());
        cmd(&mut rt, 'z');
        assert!(notes(&rt, pattern).is_empty());
        cmd(&mut rt, 'z');
        assert_eq!(notes(&rt, pattern), source);
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn phrase_editing_paste_keeps_a_representable_delta_when_a_note_offset_overflows() {
    let later = Time::ONE + Time::new(1, (1_i64 << 60) + 1);
    let first = Time::new(1, 16);
    assert!(later.checked_sub(first).is_err());
    let source = vec![
        Note::new(60, first, Time::ONE, 90),
        Note::new(64, later, Time::ONE, 70),
    ];
    let (mut rt, id, pattern) = keyboard(source, 4);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'x');
    click(&mut rt, &format!("next-page-{id}"));
    key(&mut rt, Key::Right, Mods::NONE);
    cmd(&mut rt, 'v');
    let after = notes(&rt, pattern);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].start, first + Time::ONE);
    assert_eq!(after[1].start, later + Time::ONE);
}

#[test]
fn phrase_editing_paste_cancels_fractions_before_subtracting_a_tiny_onset() {
    let first = Time::new(1, (1_i64 << 60) + 1);
    let later = Time::new(3, 16);
    let destination = Time::new(1, 16);
    assert!(destination.checked_sub(first).is_err());
    assert!(later.checked_sub(first).is_err());
    let source = vec![
        Note::new(60, first, Time::ONE, 90),
        Note::new(64, later, Time::ONE, 70),
    ];
    let (mut rt, id, pattern) = keyboard(source, 2);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'x');
    key(&mut rt, Key::Right, Mods::NONE);
    cmd(&mut rt, 'v');
    let after = notes(&rt, pattern);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].start, destination);
    assert_eq!(after[1].start, Time::new(1, 4) - first);
}

#[test]
fn phrase_editing_paste_rejects_an_unrepresentable_final_onset_as_one_edit() {
    let first = Time::new(1, (1_i64 << 60) + 1);
    let later = first + first;
    assert!(Time::new(1, 16).checked_add(first).is_err());
    let source = vec![
        Note::new(60, first, Time::ONE, 90),
        Note::new(64, later, Time::ONE, 70),
    ];
    let (mut rt, id, pattern) = keyboard(source.clone(), 2);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'x');
    let revision = rt.state.session.revision();
    key(&mut rt, Key::Right, Mods::NONE);
    cmd(&mut rt, 'v');
    assert!(notes(&rt, pattern).is_empty());
    assert_eq!(rt.state.session.revision(), revision);
    assert!(rt.state.notice.is_some());
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern), source);
}

#[test]
fn phrase_editing_paste_handles_a_5_4_grid_when_every_intermediate_time_overflows() {
    let q = 1_600_000_000_000_000_017;
    let first = Time::new(1, 5 * q);
    let later = Time::new(5, 4 * q);
    let destination = Time::new(1, 20);
    assert!(destination.checked_sub(first).is_err());
    assert!(later.checked_sub(first).is_err());
    assert!(later.checked_add(destination).is_err());
    let source = vec![
        Note::new(60, first, Time::ONE, 90),
        Note::new(64, later, Time::ONE, 70),
    ];
    let (mut rt, id, pattern) = keyboard(source, 2);
    click(&mut rt, "meter");
    click(&mut rt, "meter-5-4");
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'x');
    key(&mut rt, Key::Right, Mods::NONE);
    cmd(&mut rt, 'v');
    let after = notes(&rt, pattern);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].start, destination);
    // 1/20 + 5/(4q) - 1/(5q) = (q + 21)/(20q). Reduce by six before narrowing.
    let expected = Time::new((q + 21) / 6, 10 * (q / 3));
    assert_eq!(after[1].start, expected);
    assert_eq!(after[1].end(), expected + Time::ONE);
}
