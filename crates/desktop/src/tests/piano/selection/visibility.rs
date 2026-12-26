use super::*;

#[test]
fn phrase_editing_selected_note_outline_stays_legible_during_playback() {
    let note = c4(0, 4);
    let (mut rt, id, _) = keyboard(vec![note.clone()], 1);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    click(&mut rt, "play");
    rt.update(move |s, tx| {
        s.seek(Time::new(1, 8));
        s.status.midi.insert(
            id,
            vec![diva_engine::MidiGate {
                pitch: 60,
                velocity: 100,
                start: 0.,
                end: 0.25,
            }],
        );
        tx.instant()
    });
    rt.frame(0.);
    let elements = rt.elements();
    let element = |name| {
        let key = format!("{name}-{id}-{}", note.id);
        elements
            .iter()
            .find(|e| e.key.as_deref() == Some(&key) && !e.exiting)
            .unwrap()
    };
    let fill = element("note").fill.luminance();
    let border = element("selected").border_color.unwrap().luminance();
    let sounding = element("sounding").fill.luminance();
    for marker in [border, sounding] {
        let contrast = (fill.max(marker) + 0.05) / (fill.min(marker) + 0.05);
        assert!(contrast >= 3., "contrast {contrast} against selected note");
    }
}

fn select_across_bars_and_octaves(high_step: i64) -> (Runtime<Workspace>, Id, Id) {
    let source = vec![
        c4(0, 4),
        Note::new(72, Time::new(high_step, 16), Time::new(1, 16), 87),
    ];
    let (mut rt, id, pattern) = keyboard(source, 4);
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, id, (0.02, C4), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    click(&mut rt, &format!("next-page-{id}"));
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave-5");
    modifiers(&mut rt, Mods::SHIFT);
    let at = (high_step - 16) as f32 / 16. + 0.02;
    gesture(&mut rt, id, (at, C4), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    assert_selected_in_view(&rt, id, &notes(&rt, pattern)[1], 1, 5);
    (rt, id, pattern)
}

fn assert_selected_in_view(rt: &Runtime<Workspace>, id: Id, note: &Note, page: i64, octave: i8) {
    let view = rt.state.roll(id);
    assert_eq!((view.page, view.octave), (page, octave));
    assert!(rt.find(&format!("selected-{id}-{}", note.id)).is_some());
}

#[test]
fn phrase_editing_visible_selection_survives_horizontal_nudges_and_bar_crossings() {
    for (high_step, page) in [(16, 1), (31, 2)] {
        let (mut rt, id, pattern) = select_across_bars_and_octaves(high_step);
        key(&mut rt, Key::Right, Mods::NONE);
        let after = notes(&rt, pattern);
        assert_eq!(after[0].start, Time::new(1, 16));
        assert_eq!(after[1].start, Time::new(high_step + 1, 16));
        assert_selected_in_view(&rt, id, &after[1], page, 5);
        cmd(&mut rt, 'z');
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn phrase_editing_visible_selection_tracks_its_own_octave_and_keyboard_cursor() {
    let (mut rt, id, pattern) = select_across_bars_and_octaves(16);
    key(&mut rt, Key::Up, Mods::NONE);
    let after = notes(&rt, pattern);
    assert_eq!((after[0].pitch, after[1].pitch), (61, 73));
    assert_selected_in_view(&rt, id, &after[1], 1, 5);
    key(&mut rt, Key::Up, Mods::SHIFT);
    assert_selected_in_view(&rt, id, &notes(&rt, pattern)[1], 1, 6);
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Up, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    let added = &notes(&rt, pattern)[2];
    assert_eq!((added.start, added.pitch), (Time::ONE, 86));
}

#[test]
fn phrase_editing_visible_selection_follows_the_copy_of_the_note_on_screen() {
    for mods in [Mods::CMD, Mods::CMD | Mods::SHIFT] {
        let (mut rt, id, pattern) = select_across_bars_and_octaves(16);
        let original = notes(&rt, pattern).to_vec();
        key(&mut rt, Key::Command('d'), mods);
        let after = notes(&rt, pattern);
        assert_eq!(after.len(), 4);
        assert_eq!(&after[..2], &original);
        assert_eq!(after[3].pitch, 72);
        assert_selected_in_view(&rt, id, &after[3], 2, 5);
        cmd(&mut rt, 'z');
        assert_eq!(notes(&rt, pattern), original);
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn phrase_editing_visible_selection_reveals_a_paste_from_another_octave() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 2);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'c');
    click(&mut rt, &format!("next-page-{id}"));
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave-5");
    cmd(&mut rt, 'v');
    let after = notes(&rt, pattern);
    assert_eq!(after[1].start, Time::ONE);
    assert_selected_in_view(&rt, id, &after[1], 1, 4);
}

#[test]
fn phrase_editing_visible_selection_keeps_the_current_page_of_a_sustained_note() {
    let (mut rt, id, pattern) = keyboard(vec![c4(12, 8)], 2);
    select_mode(&mut rt, id);
    click(&mut rt, &format!("next-page-{id}"));
    gesture(&mut rt, id, (0.05, C4), (0., 0.), false);
    key(&mut rt, Key::Right, Mods::NONE);
    let after = notes(&rt, pattern);
    assert_eq!(after[0].start, Time::new(13, 16));
    assert_selected_in_view(&rt, id, &after[0], 1, 4);
}

#[test]
fn phrase_editing_visible_selection_does_not_redirect_playback() {
    let (mut rt, id, pattern) = select_across_bars_and_octaves(16);
    rt.update(|s, _| s.status.playing = true);
    key(&mut rt, Key::Command('d'), Mods::CMD | Mods::SHIFT);
    key(&mut rt, Key::Down, Mods::SHIFT);
    assert_eq!(notes(&rt, pattern)[3].pitch, 60);
    let view = rt.state.roll(id);
    assert_eq!((view.page, view.octave), (1, 5));
    assert!(rt.state.status.playing);
}

#[test]
fn phrase_editing_visible_selection_rejects_an_unrepresentable_note_end_before_following() {
    let tiny = Time::new(1, (1_i64 << 60) + 1);
    assert!(Time::new(1, 16).checked_add(tiny).is_err());
    let note = Note::new(60, Time::ZERO, tiny, 83);
    let (mut rt, id, pattern) = keyboard(vec![note.clone()], 1);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    key(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(notes(&rt, pattern), std::slice::from_ref(&note));
    assert_selected_in_view(&rt, id, &note, 0, 4);
    assert!(rt.state.notice.is_some());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_visible_selection_stays_put_if_another_copy_is_already_in_view() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2), c4(20, 2)], 3);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    click(&mut rt, &format!("next-page-{id}"));
    key(&mut rt, Key::Command('d'), Mods::CMD | Mods::SHIFT);
    let after = notes(&rt, pattern);
    assert_eq!(after.len(), 4);
    assert_eq!(after[2].start, Time::ONE);
    assert_selected_in_view(&rt, id, &after[2], 1, 4);
}

#[test]
fn phrase_editing_pointer_reveals_a_copy_dragged_into_the_next_bar() {
    for select in [false, true] {
        let (mut rt, id, pattern) = keyboard(vec![c4(15, 1)], 2);
        if select {
            select_mode(&mut rt, id);
        }
        modifiers(&mut rt, Mods::ALT);
        gesture(&mut rt, id, (0.95, C4), (1. / 16., 0.), false);
        modifiers(&mut rt, Mods::NONE);
        let after = notes(&rt, pattern);
        assert_eq!(after.len(), 2);
        assert_eq!(after[1].start, Time::ONE);
        assert_selected_in_view(&rt, id, &after[1], 1, 4);
        key(&mut rt, Key::Delete, Mods::NONE);
        assert_eq!(notes(&rt, pattern).len(), 1);
        assert_eq!(notes(&rt, pattern)[0].start, Time::new(15, 16));
    }
}

#[test]
fn phrase_editing_pointer_follows_transposition_across_the_octave_edge() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 2);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.05, C4), (0., 1. / 12.), false);
    let note = &notes(&rt, pattern)[0];
    assert_eq!(note.pitch, 59);
    assert_selected_in_view(&rt, id, note, 0, 3);
}

#[test]
fn phrase_editing_pointer_can_start_above_the_last_midi_row_without_drawing_notes() {
    let note = Note::new(127, Time::ZERO, Time::new(1, 4), 90);
    let (mut rt, id, pattern) = keyboard(vec![note.clone()], 1);
    if rt.state.roll(id).octave != 9 {
        click(&mut rt, &format!("octave-{id}"));
        click(&mut rt, "octave-9");
    }
    gesture(&mut rt, id, (0.30, 0.12), (-0.2, 0.4), false);
    assert_eq!(notes(&rt, pattern), std::slice::from_ref(&note));
    assert!(!rt.state.session.can_undo());
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.30, 0.12), (-0.2, 0.4), false);
    assert_selected_in_view(&rt, id, &note, 0, 9);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_invalid_pitch_rows_still_position_paste_in_the_requested_column() {
    let n = Note::new(127, Time::ZERO, Time::new(1, 16), 91);
    let (mut rt, id, pattern) = keyboard(vec![n], 1);
    if rt.state.roll(id).octave != 9 {
        click(&mut rt, &format!("octave-{id}"));
        click(&mut rt, "octave-9");
    }
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.02, 4.5 / 12.), (0., 0.), false);
    cmd(&mut rt, 'c');
    gesture(&mut rt, id, (0.51, 0.12), (0., 0.), false);
    cmd(&mut rt, 'v');
    let after = notes(&rt, pattern);
    assert_eq!(after.len(), 2);
    assert_eq!((after[1].start, after[1].pitch), (Time::new(1, 2), 127));
    assert_selected_in_view(&rt, id, &after[1], 0, 9);
}
