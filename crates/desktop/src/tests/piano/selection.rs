use super::*;

mod clipboard;
mod drag;
mod focus;
mod visibility;

fn cmd(rt: &mut Runtime<Workspace>, c: char) {
    key(rt, Key::Command(c), Mods::CMD);
}

fn select_mode(rt: &mut Runtime<Workspace>, id: Id) {
    click(rt, &format!("note-select-{id}"));
}

fn chord() -> Vec<Note> {
    [60, 64, 67, 72]
        .into_iter()
        .zip([51, 65, 78, 94])
        .map(|(p, v)| Note::new(p, Time::ZERO, Time::new(1, 4), v))
        .collect()
}

fn notes(rt: &Runtime<Workspace>, pattern: Id) -> &[Note] {
    &rt.state.project().pattern(pattern).unwrap().notes
}

fn rectangle(rt: &mut Runtime<Workspace>, id: Id) {
    gesture(rt, id, (0.32, 0.21), (-0.3, 0.77), false);
}

#[test]
fn phrase_editing_selects_across_octaves_and_duplicates_then_transposes_and_resizes() {
    let mut original = chord();
    original.push(c4(8, 2));
    let (mut rt, id, pattern) = keyboard(original.clone(), 3);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    for note in &original[..3] {
        assert!(rt.find(&format!("selected-{id}-{}", note.id)).is_some());
    }
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave-5");
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, id, (0.05, C4), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    assert!(!rt.state.session.can_undo());
    key(
        &mut rt,
        Key::Command('d'),
        Mods {
            shift: true,
            ..Mods::CMD
        },
    );
    assert_eq!(notes(&rt, pattern).len(), 9);
    assert_eq!(rt.state.roll(id).page, 1);
    key(&mut rt, Key::Up, Mods::NONE);
    key(&mut rt, Key::Left, Mods::SHIFT);
    let after = notes(&rt, pattern);
    assert_eq!(after[..5], original);
    for (a, b) in original.iter().zip(&after[5..]) {
        assert_ne!(a.id, b.id);
        assert_eq!(
            (b.start, b.duration, b.pitch, b.velocity),
            (Time::ONE, Time::new(3, 16), a.pitch + 1, a.velocity)
        );
    }
    for _ in 0..3 {
        cmd(&mut rt, 'z');
    }
    assert_eq!(notes(&rt, pattern), original);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_preserves_microtiming_velocity_and_undo_across_group_gestures() {
    let mut original = chord();
    original[1].start = Time::new(1, 100);
    let (mut rt, id, pattern) = keyboard(original.clone(), 3);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    let a = original[0].id;
    let before = rt.state.project().clone();
    gesture(&mut rt, id, (0.05, C4), (0.25, -1. / 12.), true);
    assert_eq!(rt.state.project(), &before);
    gesture(&mut rt, id, (0.05, C4), (0.25, -1. / 12.), false);
    let moved = notes(&rt, pattern).to_vec();
    for (a, b) in original[..3].iter().zip(&moved) {
        assert_eq!(b.start, a.start + Time::new(1, 4));
        assert_eq!(b.pitch, a.pitch + 1);
    }
    assert_eq!(moved[3], original[3]);
    gesture(&mut rt, id, (0.497, C4 - 1. / 12.), (-1. / 16., 0.), false);
    assert!(
        notes(&rt, pattern)[..3]
            .iter()
            .all(|n| n.duration == Time::new(3, 16))
    );
    let stem = format!("stem-{id}-{a}");
    let w = rt.presented(&stem).unwrap().0;
    rt.pointer_down(w[0] + w[2] * 0.5, w[1] + w[3] * 0.5);
    rt.pointer_move(w[0] + w[2] * 0.5, w[1]);
    rt.pointer_up(w[0] + w[2] * 0.5, w[1]);
    rt.frame(0.);
    let velocities = notes(&rt, pattern)
        .iter()
        .map(|n| n.velocity)
        .collect::<Vec<_>>();
    assert_eq!(velocities, [100, 114, 127, 94]);
    click(&mut rt, "undo");
    assert_eq!(notes(&rt, pattern)[0].velocity, 51);
    click(&mut rt, "undo");
    assert_eq!(notes(&rt, pattern), moved);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn phrase_editing_copy_cut_paste_and_delete_belong_to_the_focused_roll() {
    let mut original = chord();
    original.push(c4(8, 2));
    let (mut rt, id, pattern) = keyboard(original.clone(), 3);
    let clip = rt.state.project().placements[0].id;
    click(&mut rt, &format!("clip-{clip}"));
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    cmd(&mut rt, 'c');
    gesture(&mut rt, id, (0.76, 0.2), (0., 0.), false);
    cmd(&mut rt, 'v');
    assert_eq!(notes(&rt, pattern).len(), 8);
    assert_eq!(notes(&rt, pattern)[5].start, Time::new(3, 4));
    let before = rt.state.project().clone();
    click(&mut rt, "bpm");
    cmd(&mut rt, 'x');
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, &format!("next-page-{id}"));
    gesture(&mut rt, id, (0.01, 0.3), (0., 0.), false);
    cmd(&mut rt, 'v');
    assert_eq!(notes(&rt, pattern)[8].start, Time::ONE);
    cmd(&mut rt, 'x');
    assert_eq!(notes(&rt, pattern).len(), 8);
    cmd(&mut rt, 'v');
    assert_eq!(notes(&rt, pattern).len(), 11);
    key(&mut rt, Key::Backspace, Mods::NONE);
    assert_eq!(notes(&rt, pattern).len(), 8);
    assert!(rt.state.project().placement(clip).is_some());
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern).len(), 11);
}

#[test]
fn phrase_editing_rejects_pitch_and_time_overflows_or_collisions_without_partial_edits() {
    let mut original = chord();
    original.push(Note::new(127, Time::ZERO, Time::ONE, 90));
    original.push(c4(4, 2));
    let (mut rt, id, pattern) = keyboard(original.clone(), 1);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    for (k, m) in [
        (Key::Up, Mods::NONE),
        (Key::Right, Mods::NONE),
        (Key::Left, Mods::ALT),
    ] {
        key(&mut rt, k, m);
        assert_eq!(notes(&rt, pattern), original);
    }
    assert!(!rt.state.session.can_undo());
    key(&mut rt, Key::Escape, Mods::NONE);
    gesture(&mut rt, id, (0.20, 0.21), (-0.18, 0.77), false);
    key(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(notes(&rt, pattern), original);
    assert!(rt.state.notice.is_some());
    gesture(&mut rt, id, (0.30, C4), (0., 0.), false);
    key(&mut rt, Key::Right, Mods::ALT);
    assert_eq!(
        notes(&rt, pattern)[5].start,
        Time::new(1, 4) + Time::new(1, 256)
    );
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern), original);
}

#[test]
fn phrase_editing_escape_reverts_marquee_and_shift_click_toggles_one_note() {
    let (mut rt, id, pattern) = keyboard(chord(), 2);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    gesture(&mut rt, id, (0.6, 0.1), (-0.49, 0.35), true);
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, id, (0.05, C4), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert_eq!(
        notes(&rt, pattern)
            .iter()
            .map(|n| n.pitch)
            .collect::<Vec<_>>(),
        [60, 72]
    );
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern).len(), 4);
}

#[test]
fn phrase_editing_shortcuts_target_the_pattern_instead_of_the_timeline() {
    let (mut rt, id, pattern) = keyboard(chord(), 2);
    let clip = rt.state.project().placements[0].id;
    click(&mut rt, &format!("clip-{clip}"));
    rt.update(|_, tx| tx.focus(format!("roll-{id}"), true));
    rt.frame(0.);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'd');
    assert_eq!(rt.state.project().placements.len(), 1);
    let notes = notes(&rt, pattern);
    assert_eq!(notes.len(), 8);
    assert_eq!(notes[4].start, Time::new(1, 4));
    assert_ne!(notes[0].id, notes[4].id);
}

#[test]
fn phrase_editing_shortcut_across_pages_acts_only_on_the_selected_notes() {
    let mut source = chord();
    source.push(Note::new(62, Time::ONE, Time::new(1, 8), 60));
    let (mut rt, id, pattern) = keyboard(source, 2);
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, id, (0.04, C4), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    click(&mut rt, &format!("next-page-{id}"));
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, id, (0.05, C4 - 2. / 12.), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(notes(&rt, pattern).len(), 5);
    key(&mut rt, Key::Up, Mods::NONE);
    assert_eq!(
        notes(&rt, pattern)
            .iter()
            .map(|n| n.pitch)
            .collect::<Vec<_>>(),
        [61, 64, 67, 72, 63]
    );
    cmd(&mut rt, 'z');
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_menu_pastes_at_the_last_cursor_and_option_drag_clones_only_the_selection() {
    let (mut rt, id, pattern) = keyboard(chord(), 2);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    let menu = format!("note-menu-{id}");
    click(&mut rt, &menu);
    click(&mut rt, "note-action-copy");
    gesture(&mut rt, id, (0.76, 0.1), (0., 0.), false);
    click(&mut rt, &menu);
    click(&mut rt, "note-action-paste");
    assert_eq!(notes(&rt, pattern).len(), 7);
    assert_eq!(notes(&rt, pattern)[4].start, Time::new(3, 4));
    modifiers(&mut rt, Mods::ALT);
    gesture(&mut rt, id, (0.78, C4), (-0.5, 0.), false);
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(notes(&rt, pattern).len(), 10);
    key(&mut rt, Key::Up, Mods::NONE);
    let n = notes(&rt, pattern);
    for (a, b) in n[4..7].iter().zip(&n[7..]) {
        assert_eq!(b.start, Time::new(1, 4));
        assert_eq!(b.pitch, a.pitch + 1);
        assert_ne!(a.id, b.id);
    }
    for _ in 0..3 {
        cmd(&mut rt, 'z');
    }
    assert_eq!(notes(&rt, pattern).len(), 4);
}

#[test]
fn phrase_editing_affects_shared_uses_until_the_placement_is_independent() {
    let (mut rt, id, clip, shared, _) = super::super::catalog::arrangement();
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'd');
    assert_eq!(rt.state.project().uses(shared), 2);
    assert_eq!(notes(&rt, shared).len(), 2);
    click(&mut rt, &format!("pattern-{id}"));
    click(&mut rt, "independent");
    let copy = rt.state.project().placement(clip).unwrap().pattern;
    assert_ne!(shared, copy);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert_eq!(rt.state.project().placement(clip).unwrap().pattern, copy);
    assert_eq!(notes(&rt, copy).len(), 2);
    cmd(&mut rt, 'a');
    key(&mut rt, Key::Up, Mods::SHIFT);
    assert!(notes(&rt, copy).iter().all(|n| n.pitch == 76));
    assert!(notes(&rt, shared).iter().all(|n| n.pitch == 64));
    cmd(&mut rt, 'z');
    assert!(notes(&rt, copy).iter().all(|n| n.pitch == 64));
}

#[test]
fn phrase_editing_dense_roll_tracks_each_input_during_playback() {
    let mut pattern = Vec::new();
    for cell in 0..128 {
        for pitch in 60..68 {
            pattern.push(Note::new(pitch, Time::new(cell, 16), Time::new(1, 32), 80));
        }
    }
    let (mut rt, id, pid) = keyboard(pattern, 8);
    rt.update(|s, _| s.status.playing = true);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.045, 0.13), (-0.04, 0.86), false);
    let mut times = Vec::new();
    for i in 0..16 {
        let now = std::time::Instant::now();
        key(
            &mut rt,
            if i % 2 == 0 { Key::Up } else { Key::Down },
            Mods::NONE,
        );
        times.push(now.elapsed());
        let current = notes(&rt, pid);
        assert_eq!(current[0].pitch, if i % 2 == 0 { 61 } else { 60 });
        assert_eq!(current[7].pitch, current[0].pitch + 7);
        assert_eq!(current[8].pitch, 60);
        assert!(rt.state.status.playing);
    }
    times.sort();
    eprintln!(
        "1024 notes, 16 headless key events through frame median {:?}, max {:?}",
        times[8], times[15]
    );
}

#[test]
fn phrase_editing_velocity_steps_stop_at_the_quietest_selected_note() {
    let mut original = chord();
    original[1].velocity = 2;
    let (mut rt, id, pattern) = keyboard(original.clone(), 2);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    rt.update(|_, tx| tx.focus(format!("stem-{id}-{}", original[0].id), true));
    rt.frame(0.);
    key(&mut rt, Key::Down, Mods::NONE);
    key(&mut rt, Key::Down, Mods::NONE);
    let after = notes(&rt, pattern).to_vec();
    assert_eq!(
        after.iter().map(|n| n.velocity).collect::<Vec<_>>(),
        [50, 1, 77, 94]
    );
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern), original);
    assert!(!rt.state.session.can_undo());
    key(&mut rt, Key::Command('z'), Mods::CMD | Mods::SHIFT);
    assert_eq!(notes(&rt, pattern), after);
}

#[test]
fn phrase_editing_rejects_pitch_underflow_and_zero_gate_without_mutating_the_chord() {
    let original = vec![Note::new(0, Time::ZERO, Time::new(1, 16), 88), c4(0, 4)];
    let (mut rt, id, pattern) = keyboard(original.clone(), 2);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    for (pressed, mods) in [
        (Key::Down, Mods::NONE),
        (Key::Down, Mods::SHIFT),
        (Key::Left, Mods::SHIFT),
    ] {
        key(&mut rt, pressed, mods);
        assert!(rt.state.notice.is_some());
        assert_eq!(notes(&rt, pattern), original);
        assert!(!rt.state.session.can_undo());
    }
    key(&mut rt, Key::Left, Mods::SHIFT | Mods::ALT);
    let result = notes(&rt, pattern);
    for (before, after) in original.iter().zip(result) {
        assert_eq!(after.duration, before.duration - Time::new(1, 256));
    }
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern), original);
    assert!(!rt.state.session.can_undo());
}
