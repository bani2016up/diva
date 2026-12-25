use super::*;

#[test]
fn phrase_editing_navigation_keeps_delete_inside_the_piano_roll() {
    for control in ["next-page", "octave", "division", "velocity", "audition"] {
        let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 3);
        let placement = rt.state.project().placements[0].id;
        click(&mut rt, &format!("clip-{placement}"));
        select_mode(&mut rt, id);
        cmd(&mut rt, 'a');
        click(&mut rt, &format!("{control}-{id}"));
        match control {
            "octave" => click(&mut rt, "octave-5"),
            "division" => click(&mut rt, "division-8"),
            _ => {}
        }
        key(&mut rt, Key::Backspace, Mods::NONE);
        assert_eq!(rt.state.project().placements.len(), 1, "{control}");
        assert!(notes(&rt, pattern).is_empty(), "{control}");
    }
}

fn selected_note_and_placement() -> (Runtime<Workspace>, Id, Id, Id) {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 3);
    let clip = rt.state.project().placements[0].id;
    click(&mut rt, &format!("clip-{clip}"));
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    (rt, id, pattern, clip)
}

#[test]
fn phrase_editing_dismissing_a_roll_menu_returns_delete_to_the_notes() {
    for control in ["note-menu", "octave", "division", "pattern"] {
        let (mut rt, id, pattern, clip) = selected_note_and_placement();
        click(&mut rt, &format!("{control}-{id}"));
        key_event_escape(&mut rt);
        key(&mut rt, Key::Delete, Mods::NONE);
        assert!(rt.state.project().placement(clip).is_some(), "{control}");
        assert!(notes(&rt, pattern).is_empty(), "{control}");
    }
}

#[test]
fn phrase_editing_audition_keeps_the_roll_selection_active() {
    let (mut rt, id, pattern, clip) = selected_note_and_placement();
    click(&mut rt, &format!("key-{id}-62"));
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placement(clip).is_some());
    assert!(notes(&rt, pattern).is_empty());
}

#[test]
fn phrase_editing_pattern_dialog_returns_keys_to_its_own_editor() {
    for from_roll in [true, false] {
        for cancel in [false, true] {
            let (mut rt, id, pattern, clip) = selected_note_and_placement();
            let trigger = if from_roll {
                format!("pattern-{id}")
            } else {
                "selected-pattern".into()
            };
            click(&mut rt, &trigger);
            click(&mut rt, "rename-pattern");
            if cancel {
                key_event_escape(&mut rt);
            } else {
                enter(&mut rt, "Chorus");
                assert_eq!(rt.state.project().pattern(pattern).unwrap().name, "Chorus");
            }
            key(&mut rt, Key::Backspace, Mods::NONE);
            assert_eq!(
                rt.state.project().placement(clip).is_some(),
                from_roll,
                "cancel={cancel}"
            );
            assert_eq!(notes(&rt, pattern).is_empty(), from_roll);
        }
    }
}

#[test]
fn phrase_editing_timeline_catalog_keeps_placement_shortcuts() {
    let (mut rt, _, pattern, clip) = selected_note_and_placement();
    click(&mut rt, "selected-pattern");
    click(&mut rt, "independent");
    let copy = rt.state.project().placement(clip).unwrap().pattern;
    assert_ne!(copy, pattern);
    cmd(&mut rt, 'd');
    assert_eq!(rt.state.project().uses(copy), 2);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert_eq!(rt.state.project().uses(copy), 1);
    assert_eq!(notes(&rt, copy).len(), 1);
}

#[test]
fn phrase_editing_cut_or_delete_from_the_last_stem_keeps_the_clipboard_target() {
    for cut in [true, false] {
        let (mut rt, id, pattern, clip) = selected_note_and_placement();
        let note = notes(&rt, pattern)[0].id;
        click(&mut rt, &format!("stem-{id}-{note}"));
        let original = notes(&rt, pattern)[0].clone();
        if cut {
            cmd(&mut rt, 'x');
        } else {
            cmd(&mut rt, 'c');
            key(&mut rt, Key::Delete, Mods::NONE);
        }
        assert!(notes(&rt, pattern).is_empty());
        key(&mut rt, Key::Delete, Mods::NONE);
        assert!(rt.state.project().placement(clip).is_some(), "cut={cut}");
        cmd(&mut rt, 'v');
        let pasted = notes(&rt, pattern);
        assert_eq!(pasted.len(), 1);
        assert_ne!(pasted[0].id, note);
        assert_eq!(
            pasted[0],
            Note {
                id: pasted[0].id,
                ..original
            }
        );
    }
}

#[test]
fn phrase_editing_follow_moving_a_stem_offscreen_keeps_the_roll_active() {
    let (mut rt, id, pattern, clip) = selected_note_and_placement();
    let note = notes(&rt, pattern)[0].id;
    click(&mut rt, &format!("stem-{id}-{note}"));
    rt.update(|s, _| s.seek(Time::ONE));
    rt.frame(0.);
    assert_eq!(rt.state.roll(id).page, 1);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placement(clip).is_some());
    assert!(notes(&rt, pattern).is_empty());
}

#[test]
fn phrase_editing_grid_keys_cannot_edit_an_unselected_onset_after_copy() {
    for (pressed, mods) in [
        (Key::Enter, Mods::NONE),
        (Key::Right, Mods::SHIFT | Mods::CMD | Mods::LOGO),
        (Key::Left, Mods::SHIFT | Mods::CTRL),
    ] {
        let mut source = chord();
        source.push(Note::new(71, Time::ONE, Time::new(1, 4), 80));
        let (mut rt, id, pattern) = keyboard(source, 2);
        select_mode(&mut rt, id);
        rectangle(&mut rt, id);
        key(&mut rt, Key::Command('d'), Mods::CMD | Mods::SHIFT);
        let copied = notes(&rt, pattern).to_vec();
        assert_eq!(copied.len(), 8);
        let revision = rt.state.session.revision();
        key(&mut rt, pressed, mods);
        assert_eq!(rt.state.session.revision(), revision, "{mods:?}");
        assert_eq!(notes(&rt, pattern), copied);
        key(&mut rt, Key::Right, Mods::SHIFT);
        let after = notes(&rt, pattern);
        assert_eq!(after[..5], copied[..5]);
        assert!(after[5..].iter().all(|n| n.duration == Time::new(5, 16)));
    }
}

#[test]
fn phrase_editing_tabbing_to_a_roll_control_does_not_target_the_timeline() {
    let (mut rt, id, pattern, clip) = selected_note_and_placement();
    key(&mut rt, Key::Tab, Mods::SHIFT);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(format!("key-{id}-60").as_str())));
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placement(clip).is_some());
    assert!(notes(&rt, pattern).is_empty());
}

#[test]
fn phrase_editing_draw_navigation_keeps_the_placement_untouched() {
    let (mut rt, id, pattern, clip) = selected_note_and_placement();
    select_mode(&mut rt, id);
    click(&mut rt, &format!("next-page-{id}"));
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placement(clip).is_some());
    cmd(&mut rt, 'a');
    key(&mut rt, Key::Up, Mods::NONE);
    assert_eq!(notes(&rt, pattern)[0].pitch, 61);
}

#[test]
fn phrase_editing_an_empty_roll_does_not_repeat_or_remove_a_different_placement() {
    let (rt, _, _) = keyboard(vec![c4(0, 2)], 3);
    let mut project = rt.state.project().clone();
    let clip = project.placements[0].id;
    let empty = Node::new(NodeKind::Oscillator, "Empty", 720., 40.);
    let id = empty.id;
    project.nodes.push(empty);
    let mut rt = project_window(project);
    click(&mut rt, &format!("clip-{clip}"));
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("pattern-{id}"));
    key_event_escape(&mut rt);
    assert_eq!(rt.state.roll(id).pattern, None);
    assert_eq!(rt.state.selected, [clip]);
    cmd(&mut rt, 'd');
    assert_eq!(rt.state.project().placements.len(), 1);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placement(clip).is_some());
    click(&mut rt, &format!("clip-{clip}"));
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().placements.is_empty());
}

#[test]
fn phrase_editing_undo_during_a_drag_discards_selection_of_the_undone_copy() {
    for marquee in [false, true] {
        let (mut rt, id, pattern, _) = selected_note_and_placement();
        cmd(&mut rt, 'd');
        assert_eq!(notes(&rt, pattern).len(), 2);
        let [x, y, w, h] = grid(&rt, id);
        rt.pointer_down(x + w * if marquee { 0.6 } else { 0.15 }, y + h * C4);
        rt.pointer_move(x + w * 0.4, y + h * C4);
        rt.frame(0.);
        cmd(&mut rt, 'z');
        rt.pointer_up(x + w * 0.4, y + h * C4);
        rt.frame(0.);
        assert_eq!(notes(&rt, pattern).len(), 1);
        assert!(!rt.state.session.can_undo());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.path.contains(&format!("/note-menu-{id}/"))
                    && e.text.as_deref() == Some("Notes")
                    && !e.exiting),
            "marquee={marquee}"
        );
    }
}

fn copy_to_last_cell(length: i64) -> (Runtime<Workspace>, Id, Id) {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 1)], length);
    select_mode(&mut rt, id);
    cmd(&mut rt, 'a');
    cmd(&mut rt, 'c');
    gesture(&mut rt, id, (0.97, C4), (0., 0.), false);
    (rt, id, pattern)
}

#[test]
fn phrase_editing_shorter_meter_pastes_on_the_last_visible_cell() {
    for bars in [1, 2] {
        let (mut rt, id, pattern) = copy_to_last_cell(bars);
        click(&mut rt, "meter");
        click(&mut rt, "meter-3-4");
        click(&mut rt, &format!("note-menu-{id}"));
        click(&mut rt, "note-action-paste");
        let result = notes(&rt, pattern);
        assert_eq!(result.len(), 2, "bars={bars}");
        assert_eq!(result[1].start, Time::new(11, 12));
        assert_eq!(rt.state.roll(id).page, 0);
        cmd(&mut rt, 'z');
        assert_eq!(notes(&rt, pattern).len(), 1);
    }
}

#[test]
fn phrase_editing_cursor_tracks_meter_changes_and_history_without_losing_its_column() {
    let (mut rt, id, pattern) = copy_to_last_cell(2);
    let at_end = |rt: &Runtime<Workspace>, cells: f32| {
        let [x, _, w, _] = grid(rt, id);
        let path = format!("/roll-{id}/");
        assert!(
            rt.elements().iter().any(|e| {
                let [left, _, width, _] = e.visible;
                e.path.contains(&path)
                    && !e.exiting
                    && e.border_color.is_some()
                    && (width - w / cells).abs() < 1.
                    && (left + width - x - w).abs() < 1.
            }),
            "missing cursor at end of {cells}-cell grid"
        );
    };
    at_end(&rt, 16.);
    click(&mut rt, "meter");
    click(&mut rt, "meter-3-4");
    at_end(&rt, 12.);
    cmd(&mut rt, 'z');
    at_end(&rt, 16.);
    key(&mut rt, Key::Command('z'), Mods::CMD | Mods::SHIFT);
    at_end(&rt, 12.);
    click(&mut rt, &format!("note-menu-{id}"));
    click(&mut rt, "note-action-paste");
    assert_eq!(notes(&rt, pattern)[1].start, Time::new(11, 12));
}

#[test]
fn phrase_editing_draw_menu_and_shortcut_paste_at_the_same_keyboard_column() {
    for route in ["shortcut", "menu", "dismiss"] {
        let (mut rt, id, pattern) = keyboard(vec![c4(0, 1)], 2);
        select_mode(&mut rt, id);
        cmd(&mut rt, 'a');
        cmd(&mut rt, 'c');
        key(&mut rt, Key::Text("b".into()), Mods::NONE);
        key(&mut rt, Key::Right, Mods::NONE);
        if route != "shortcut" {
            click(&mut rt, &format!("note-menu-{id}"));
        }
        if route == "menu" {
            click(&mut rt, "note-action-paste");
        } else {
            if route == "dismiss" {
                key_event_escape(&mut rt);
            }
            cmd(&mut rt, 'v');
        }
        let after = notes(&rt, pattern);
        assert_eq!(after.len(), 2, "{route}");
        assert_eq!(after[1].start, Time::new(1, 16));
        assert!(rt.state.notice.is_none());
        cmd(&mut rt, 'z');
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn phrase_editing_leaving_draw_after_a_menu_dismissal_clears_the_cell_cursor() {
    let (mut rt, id, _) = keyboard(vec![], 1);
    select_mode(&mut rt, id);
    key(&mut rt, Key::Text("b".into()), Mods::NONE);
    key(&mut rt, Key::Right, Mods::NONE);
    let cursor = |rt: &Runtime<Workspace>| {
        let path = format!("/roll-{id}/");
        rt.elements()
            .iter()
            .any(|e| e.path.contains(&path) && !e.exiting && e.border_color.is_some())
    };
    assert!(cursor(&rt));
    click(&mut rt, &format!("note-menu-{id}"));
    key_event_escape(&mut rt);
    assert!(cursor(&rt));
    click(&mut rt, "select-tool");
    assert!(!cursor(&rt));
}

#[test]
fn phrase_editing_accepts_the_native_mac_command_modifier_pair() {
    let (mut rt, id, pattern) = keyboard(chord(), 2);
    select_mode(&mut rt, id);
    let mac = Mods::CMD | Mods::LOGO;
    key(&mut rt, Key::Command('a'), mac);
    key(&mut rt, Key::Command('d'), mac | Mods::SHIFT);
    assert_eq!(notes(&rt, pattern).len(), 8);
    assert_eq!(notes(&rt, pattern)[4].start, Time::ONE);
    key(&mut rt, Key::Command('x'), mac | Mods::ALT);
    assert_eq!(notes(&rt, pattern).len(), 8);
    key(&mut rt, Key::Command('x'), mac);
    assert_eq!(notes(&rt, pattern).len(), 4);
}

#[test]
fn phrase_editing_modified_delete_never_reaches_a_selected_placement() {
    for stem in [false, true] {
        let c = c4(0, 4);
        let note = c.id;
        let (mut rt, id, _) = keyboard(vec![c], 2);
        let clip = rt.state.project().placements[0].id;
        click(&mut rt, &format!("clip-{clip}"));
        modifiers(&mut rt, Mods::SHIFT);
        gesture(&mut rt, id, (0.03, C4), (0., 0.), false);
        modifiers(&mut rt, Mods::NONE);
        assert!(rt.find(&format!("selected-{id}-{note}")).is_some());
        if stem {
            rt.update(|_, tx| tx.focus(format!("stem-{id}-{note}"), true));
            rt.frame(0.);
        }
        let original = rt.state.project().clone();
        for mods in [Mods::SHIFT, Mods::ALT, Mods::CMD] {
            for pressed in [Key::Backspace, Key::Delete] {
                key(&mut rt, pressed, mods);
                assert_eq!(rt.state.project(), &original, "stem={stem}, mods={mods:?}");
            }
        }
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn phrase_editing_copy_next_bar_rejects_an_unrepresentable_numerator_atomically() {
    let d = i64::MAX;
    let n = Note::new(60, Time::new(d / 2, d), Time::new(d / 2 + 1, d), 100);
    let (mut rt, id, _) = keyboard(vec![n], 2);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.6, C4), (0., 0.), false);
    let before = rt.state.project().clone();
    key(&mut rt, Key::Command('d'), Mods::CMD | Mods::SHIFT);
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
    assert!(rt.state.notice.is_some());
}

#[test]
fn phrase_editing_paste_into_an_unrepresentable_late_cell_rejects_the_whole_phrase() {
    let (mut rt, id) = large_extended_roll();
    let pattern = rt.state.project().patterns[0].id;
    let note = Note::new(60, Time::bars(1 << 59), Time::ONE, 100);
    rt.update(|s, _| assert!(s.apply(diva_domain::Command::AddNote(pattern, note))));
    rt.frame(0.);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    cmd(&mut rt, 'c');
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Right, Mods::NONE);
    let revision = rt.state.session.revision();
    cmd(&mut rt, 'v');
    assert_eq!(rt.state.session.revision(), revision);
    assert!(rt.state.notice.is_some());
}

#[test]
fn phrase_editing_drag_is_one_transaction_even_with_navigation_keys_held() {
    let (mut rt, id, _) = keyboard(chord(), 2);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    let before = rt.state.project().clone();
    let [x, y, w, h] = grid(&rt, id);
    rt.pointer_down(x + 0.05 * w, y + C4 * h);
    rt.pointer_move(x + 0.30 * w, y + C4 * h);
    rt.frame(0.);
    let revision = rt.state.session.revision();
    key(&mut rt, Key::Up, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.session.revision(), revision);
    rt.pointer_up(x + 0.30 * w, y + C4 * h);
    rt.frame(0.);
    assert_eq!(
        rt.state.project().patterns[0].notes[0].start,
        Time::new(1, 4)
    );
    cmd(&mut rt, 'z');
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_keyboard_cursor_follows_octave_changes_after_transpose() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 4)], 2);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    key(&mut rt, Key::Up, Mods::SHIFT);
    assert_eq!(rt.state.roll(id).octave, 5);
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Up, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    let notes = notes(&rt, pattern);
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[1].pitch, 73);
}

#[test]
fn phrase_editing_velocity_drag_does_not_commit_a_keyboard_step() {
    let source = chord();
    let note = source[0].id;
    let (mut rt, id, pattern) = keyboard(source.clone(), 2);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    let [x, y, w, h] = rt.presented(&format!("stem-{id}-{note}")).unwrap().0;
    rt.pointer_down(x + w * 0.5, y + h * 0.5);
    rt.pointer_move(x + w * 0.5, y + h * 0.1);
    rt.frame(0.);
    let revision = rt.state.session.revision();
    key(&mut rt, Key::Up, Mods::NONE);
    assert_eq!(rt.state.session.revision(), revision);
    rt.pointer_up(x + w * 0.5, y + h * 0.1);
    rt.frame(0.);
    assert_ne!(notes(&rt, pattern), source);
    cmd(&mut rt, 'z');
    assert_eq!(notes(&rt, pattern), source);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn phrase_editing_selects_a_long_rational_note_on_its_last_page() {
    let n = Note::new(
        60,
        Time::new(1, 3_200_000_000_000_000_002),
        Time::new(5_600_000_000_000_000_003, 1_600_000_000_000_000_001),
        100,
    );
    assert_eq!(n.end(), Time::new(7, 2));
    let (mut rt, id, pattern) = keyboard(vec![n], 4);
    for _ in 0..3 {
        click(&mut rt, &format!("next-page-{id}"));
    }
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.8, 0.5), (-0.5, 0.48), false);
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(notes(&rt, pattern).is_empty());
}

#[test]
fn phrase_editing_duplicate_from_stem_moves_focus_to_the_new_phrase() {
    let original = chord();
    let note = original[0].id;
    let (mut rt, id, pattern) = keyboard(original.clone(), 2);
    select_mode(&mut rt, id);
    rectangle(&mut rt, id);
    rt.update(|_, tx| tx.focus(format!("stem-{id}-{note}"), true));
    rt.frame(0.);
    cmd(&mut rt, 'd');
    key(&mut rt, Key::Up, Mods::NONE);
    let result = notes(&rt, pattern);
    assert_eq!(result.len(), 7);
    assert_eq!(result[..4], original);
    assert_eq!(
        result[4..].iter().map(|n| n.pitch).collect::<Vec<_>>(),
        [61, 65, 68]
    );
}

#[test]
fn phrase_editing_cancelling_a_selection_preserves_the_paste_cursor() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 2);
    select_mode(&mut rt, id);
    gesture(&mut rt, id, (0.04, C4), (0., 0.), false);
    cmd(&mut rt, 'c');
    gesture(&mut rt, id, (0.51, 0.12), (0., 0.), false);
    gesture(&mut rt, id, (0.76, 0.25), (-0.4, 0.4), true);
    cmd(&mut rt, 'v');
    assert_eq!(notes(&rt, pattern)[1].start, Time::new(1, 2));
}

#[test]
fn phrase_editing_cancelling_a_shift_rectangle_keeps_the_draw_tool() {
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 2);
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, id, (0.76, 0.25), (-0.4, 0.4), true);
    modifiers(&mut rt, Mods::NONE);
    gesture(&mut rt, id, (0.51, C4), (0., 0.), false);
    assert_eq!(notes(&rt, pattern).len(), 2);
}
