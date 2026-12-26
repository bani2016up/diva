use super::*;

#[test]
fn phrase_editing_aborted_option_copy_keeps_draw_free_of_selected_notes() {
    for (delta, cancel) in [(0.25, false), (-0.25, false), (0., false), (0.5, true)] {
        let source = vec![c4(0, 2), c4(4, 2)];
        let (mut rt, id, pattern) = keyboard(source.clone(), 1);
        modifiers(&mut rt, Mods::ALT);
        gesture(&mut rt, id, (0.05, C4), (delta, 0.), cancel);
        modifiers(&mut rt, Mods::NONE);
        assert_eq!(notes(&rt, pattern), source);
        assert!(!rt.state.session.can_undo());
        gesture(&mut rt, id, (0.51, C4), (0., 0.), false);
        assert_eq!(notes(&rt, pattern).len(), 3);
        let before = rt.state.project().clone();
        key(&mut rt, Key::Up, Mods::NONE);
        assert_eq!(
            rt.state.project(),
            &before,
            "delta={delta}, cancel={cancel}"
        );
        assert!(
            rt.find(&format!("selected-{id}-{}", source[0].id))
                .is_none()
        );
        cmd(&mut rt, 'z');
        assert_eq!(notes(&rt, pattern), source);
    }
}

#[test]
fn phrase_editing_rejected_drag_on_another_note_restores_the_original_selection() {
    for mods in [Mods::NONE, Mods::ALT] {
        let (mut rt, id, pattern) = keyboard(vec![c4(0, 2), c4(4, 2)], 1);
        select_mode(&mut rt, id);
        gesture(&mut rt, id, (0.05, C4), (0., 0.), false);
        modifiers(&mut rt, mods);
        gesture(&mut rt, id, (0.30, C4), (-0.25, 0.), false);
        modifiers(&mut rt, Mods::NONE);
        assert!(!rt.state.session.can_undo());
        assert!(rt.state.notice.is_some());
        key(&mut rt, Key::Up, Mods::NONE);
        let after = notes(&rt, pattern);
        assert_eq!((after[0].pitch, after[1].pitch), (61, 60), "{mods:?}");
    }
}

#[test]
fn phrase_editing_option_copy_in_draw_selects_only_a_committed_copy() {
    let source = c4(0, 2);
    let (mut rt, id, pattern) = keyboard(vec![source.clone()], 1);
    modifiers(&mut rt, Mods::ALT);
    gesture(&mut rt, id, (0.05, C4), (0.25, 0.), false);
    modifiers(&mut rt, Mods::NONE);
    key(&mut rt, Key::Up, Mods::NONE);
    let after = notes(&rt, pattern);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0], source);
    assert_eq!((after[1].start, after[1].pitch), (Time::new(1, 4), 61));
}

#[test]
fn phrase_editing_option_resize_in_draw_does_not_select_its_source() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 1);
    modifiers(&mut rt, Mods::ALT);
    gesture(&mut rt, id, (0.122, C4), (0.125, 0.), false);
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(notes(&rt, pattern)[0].duration, Time::new(1, 4));
    let revision = rt.state.session.revision();
    key(&mut rt, Key::Up, Mods::NONE);
    assert_eq!(rt.state.session.revision(), revision);
}

#[test]
fn phrase_editing_one_fine_step_moves_and_resizes_the_whole_chord() {
    for division in [16, 32] {
        let original = chord();
        let (mut rt, id, pattern) = keyboard(original.clone(), 2);
        if division == 32 {
            click(&mut rt, &format!("division-{id}"));
            click(&mut rt, "division-32");
        }
        select_mode(&mut rt, id);
        rectangle(&mut rt, id);
        let step = Time::new(1, division * 16);
        let dx = step.as_f64() as f32;
        modifiers(&mut rt, Mods::CMD | Mods::LOGO);
        gesture(&mut rt, id, (0.05, C4), (dx, 0.), false);
        assert!(notes(&rt, pattern)[..3].iter().all(|n| n.start == step));
        gesture(&mut rt, id, (0.247 + dx, C4), (-dx, 0.), false);
        modifiers(&mut rt, Mods::NONE);
        let edited = notes(&rt, pattern);
        assert!(
            edited[..3]
                .iter()
                .all(|n| n.duration == Time::new(1, 4) - step)
        );
        assert_eq!(edited[3], original[3]);
        cmd(&mut rt, 'z');
        cmd(&mut rt, 'z');
        assert_eq!(notes(&rt, pattern), original);
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn phrase_editing_cancellation_keeps_navigation_during_drag() {
    for marquee in [false, true] {
        let (mut rt, id, _, a, b) = crate::tests::catalog::arrangement();
        select_mode(&mut rt, id);
        cmd(&mut rt, 'a');
        let [x, y, w, h] = grid(&rt, id);
        let row = y + (C4 - 4. / 12.) * h;
        rt.pointer_down(x + w * if marquee { 0.6 } else { 0.04 }, row);
        rt.pointer_move(x + w * 0.3, row);
        rt.frame(0.);
        rt.update(|s, _| s.seek(Time::bars(7)));
        rt.frame(0.);
        assert_eq!(rt.state.roll(id).pattern, Some(a));
        key_event_escape(&mut rt);
        rt.pointer_up(x + w * 0.3, row);
        rt.frame(0.);
        let roll = rt.state.roll(id);
        assert_eq!((roll.pattern, roll.page), (Some(b), 3), "marquee={marquee}");
        assert_eq!(rt.state.transport.cursor, Time::bars(7));
        assert!(!rt.state.session.can_undo());
        rt.update(|s, _| s.seek(Time::ZERO));
        rt.frame(0.);
        assert!(
            rt.find(&format!("selected-{id}-{}", notes(&rt, a)[0].id))
                .is_some()
        );
    }
}

#[test]
fn phrase_editing_selects_a_short_final_note_from_empty_space_past_the_pattern() {
    use diva_domain::Command;
    let (mut rt, id, pattern) = keyboard(vec![], 2);
    let slice = rt.state.project().placements[0].id;
    let note = c4(32, 1);
    let key_id = format!("selected-{id}-{}", note.id);
    rt.update(|s, _| {
        assert!(s.apply(Command::SetRate(slice, Time::new(1, 2))));
        assert!(s.apply(Command::Trim(slice, Time::ZERO, Time::new(33, 8))));
        assert!(s.apply(Command::AddNote(pattern, note)));
    });
    rt.frame(0.);
    assert_eq!(
        rt.state.project().pattern(pattern).unwrap().length,
        Time::new(33, 16)
    );
    for _ in 0..2 {
        click(&mut rt, &format!("next-page-{id}"));
    }
    let before = rt.state.session.revision();
    gesture(&mut rt, id, (0.20, C4), (0., 0.), false);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.20, C4), (-0.19, 0.), false);
    assert!(rt.find(&key_id).is_some());
    assert_eq!(rt.state.session.revision(), before);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(notes(&rt, pattern).is_empty());
}

#[test]
fn phrase_editing_returning_a_drag_to_its_origin_keeps_the_chord_selected() {
    for (from, delta, mods) in [
        (0.05, 0.25, Mods::NONE),
        (0.247, 0.125, Mods::NONE),
        (0.05, 1. / 256., Mods::CMD | Mods::LOGO),
        (0.247, 1. / 256., Mods::CMD | Mods::LOGO),
        (0.05, 0.25, Mods::ALT),
    ] {
        let original = chord()[..2].to_vec();
        let (mut rt, id, pattern) = keyboard(original.clone(), 2);
        select_mode(&mut rt, id);
        cmd(&mut rt, 'a');
        let [x, y, w, h] = grid(&rt, id);
        let (left, row) = (x + w * from, y + h * C4);
        modifiers(&mut rt, mods);
        rt.pointer_down(left, row);
        rt.pointer_move(left + w * delta, row);
        rt.frame(0.);
        assert_ne!(notes(&rt, pattern), original);
        rt.pointer_move(left, row);
        rt.frame(0.);
        assert_eq!(notes(&rt, pattern), original);
        rt.pointer_up(left, row);
        rt.frame(0.);
        modifiers(&mut rt, Mods::NONE);
        assert!(rt.state.notice.is_none());
        assert!(!rt.state.session.can_undo());
        key(&mut rt, Key::Up, Mods::NONE);
        let after = notes(&rt, pattern);
        assert_eq!(
            (after[0].pitch, after[1].pitch),
            (61, 65),
            "from={from}, mods={mods:?}"
        );
        cmd(&mut rt, 'z');
        assert_eq!(notes(&rt, pattern), original);
    }
}

#[test]
fn phrase_editing_returning_a_draw_drag_never_deletes_or_snaps_the_original() {
    for from in [0.05, 0.257] {
        let original = Note::new(60, Time::new(1, 100), Time::new(1, 4), 68);
        let (mut rt, id, pattern) = keyboard(vec![original.clone()], 1);
        let [x, y, w, h] = grid(&rt, id);
        let (left, row) = (x + w * from, y + h * C4);
        rt.pointer_down(left, row);
        rt.pointer_move(left + w * 0.125, row);
        rt.frame(0.);
        assert_ne!(notes(&rt, pattern)[0], original);
        rt.pointer_move(left, row);
        rt.frame(0.);
        assert_eq!(notes(&rt, pattern), std::slice::from_ref(&original));
        rt.pointer_up(left, row);
        rt.frame(0.);
        assert_eq!(notes(&rt, pattern), [original]);
        assert!(!rt.state.session.can_undo());
        gesture(&mut rt, id, (from, C4), (0., 0.), false);
        assert!(notes(&rt, pattern).is_empty());
    }
}

#[test]
fn phrase_editing_returning_a_marquee_clears_its_preview_before_release() {
    let source = chord()[..2].to_vec();
    let (mut rt, id, pattern) = keyboard(source.clone(), 1);
    select_mode(&mut rt, id);
    let [x, y, w, h] = grid(&rt, id);
    let (left, top) = (x + w * 0.34, y + h * 0.5);
    let box_key = format!("note-box-{id}");
    rt.pointer_down(left, top);
    rt.pointer_move(x + w * 0.05, y + h * C4);
    rt.frame(0.);
    let [_, _, width, height] = rt.presented(&box_key).unwrap().0;
    assert!(width > w * 0.25 && height > h * 0.4);
    for note in &source {
        assert!(rt.find(&format!("selected-{id}-{}", note.id)).is_some());
    }
    rt.pointer_move(left, top);
    rt.frame(0.);
    for note in &source {
        assert!(rt.find(&format!("selected-{id}-{}", note.id)).is_none());
    }
    assert!(rt.presented(&box_key).is_none());
    rt.pointer_up(left, top);
    rt.frame(0.);
    assert!(rt.find(&box_key).is_none());
    key(&mut rt, Key::Up, Mods::NONE);
    assert_eq!(notes(&rt, pattern), source);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_returning_a_shift_marquee_does_not_toggle_its_anchor() {
    for selected in [0, 1] {
        let source = chord()[..2].to_vec();
        let (mut rt, id, pattern) = keyboard(source.clone(), 1);
        select_mode(&mut rt, id);
        let e4 = C4 - 4. / 12.;
        gesture(&mut rt, id, (0.05, [C4, e4][selected]), (0., 0.), false);
        let [x, y, w, h] = grid(&rt, id);
        let (left, row) = (x + w * 0.05, y + h * C4);
        modifiers(&mut rt, Mods::SHIFT);
        rt.pointer_down(left, row);
        rt.pointer_move(x + w * 0.2, y + h * e4);
        rt.frame(0.);
        for note in &source {
            assert!(rt.find(&format!("selected-{id}-{}", note.id)).is_some());
        }
        rt.pointer_move(left, row);
        rt.frame(0.);
        for (i, note) in source.iter().enumerate() {
            assert_eq!(
                rt.find(&format!("selected-{id}-{}", note.id)).is_some(),
                i == selected
            );
        }
        rt.pointer_up(left, row);
        rt.frame(0.);
        modifiers(&mut rt, Mods::NONE);
        key(&mut rt, Key::Up, Mods::NONE);
        for (i, note) in notes(&rt, pattern).iter().enumerate() {
            assert_eq!(note.pitch, source[i].pitch + u8::from(i == selected));
        }
    }
}

#[test]
fn phrase_editing_a_click_with_small_pointer_jitter_still_selects_one_note() {
    let (mut rt, id, pattern) = keyboard(chord()[..2].to_vec(), 1);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    let width = grid(&rt, id)[2];
    gesture(&mut rt, id, (0.05, C4), (1. / width, 0.), false);
    key(&mut rt, Key::Up, Mods::NONE);
    let after = notes(&rt, pattern);
    assert_eq!((after[0].pitch, after[1].pitch), (61, 64));
}
