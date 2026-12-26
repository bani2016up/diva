use super::*;

fn select_all(rt: &mut Runtime<Workspace>, osc: Id) {
    click(rt, &format!("note-menu-{osc}"));
    click(rt, "note-action-all");
}

fn open(rt: &mut Runtime<Workspace>, osc: Id) {
    click(rt, &format!("note-menu-{osc}"));
    click(rt, "note-action-quantize");
    assert!(rt.find("note-preview").is_some());
}

fn strength(rt: &mut Runtime<Workspace>, percent: u8) {
    let [x, y, w, h] = rt.presented("quantize-strength").unwrap().0;
    let left = x + w * f32::from(percent) / 100.;
    rt.pointer_down(x + w * 0.5, y + h * 0.5);
    rt.pointer_move(left, y + h * 0.5);
    rt.pointer_up(left, y + h * 0.5);
    rt.frame(0.);
}

fn notes(rt: &Runtime<Workspace>, pid: Id) -> &[Note] {
    &rt.state.project().pattern(pid).unwrap().notes
}

#[test]
fn quantize_previews_the_selected_chord_across_bars_from_the_original_each_time() {
    let source = vec![
        Note::new(60, Time::new(3, 32), Time::new(5, 64), 74),
        Note::new(64, Time::new(3, 32), Time::new(1, 8), 108),
        Note::new(68, Time::new(43, 100), Time::new(1, 8), 61),
        Note::new(60, Time::new(65, 64), Time::new(1, 16), 94),
    ];
    let (mut rt, osc, pid) = keyboard(source.clone(), 2);
    let before = rt.state.project().clone();
    click(&mut rt, &format!("note-select-{osc}"));
    gesture(&mut rt, osc, (0.25, 0.55), (-0.2, 0.44), false);
    click(&mut rt, &format!("next-page-{osc}"));
    modifiers(&mut rt, Mods::SHIFT);
    gesture(&mut rt, osc, (0.035, C4), (0., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    open(&mut rt, osc);
    for (amount, chord, last) in [
        (100, Time::new(1, 8), Time::ONE),
        (50, Time::new(7, 64), Time::new(129, 128)),
        (0, source[0].start, source[3].start),
        (50, Time::new(7, 64), Time::new(129, 128)),
    ] {
        strength(&mut rt, amount);
        let mut expected = source.clone();
        expected[0].start = chord;
        expected[1].start = chord;
        expected[3].start = last;
        assert_eq!(notes(&rt, pid), expected);
        assert_eq!(rt.state.session.project(), &before);
        assert!(!rt.state.session.is_dirty());
    }
    let accepted = rt.state.project().clone();
    click(&mut rt, "note-preview-apply");
    assert!(rt.state.preview.is_none());
    assert_eq!(rt.state.session.project(), &accepted);
    assert!(
        rt.find(&format!("selected-{osc}-{}", source[3].id))
            .is_some()
    );
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
    key(&mut rt, Key::Command('z'), Mods::CMD | Mods::SHIFT);
    assert_eq!(rt.state.project(), &accepted);
}

#[test]
fn quantize_can_move_either_boundary_or_both_on_a_triplet_grid() {
    let original = Note::new(60, Time::new(1, 10), Time::new(1, 5), 92);
    let (mut rt, osc, pid) = keyboard(vec![original.clone()], 1);
    select_all(&mut rt, osc);
    open(&mut rt, osc);
    click(&mut rt, "quantize-grid-12");
    for (mode, start, end) in [
        ("ends", original.start, Time::new(1, 3)),
        ("both", Time::new(1, 12), Time::new(1, 3)),
        ("starts", Time::new(1, 12), Time::new(17, 60)),
    ] {
        click(&mut rt, &format!("quantize-{mode}"));
        let n = &notes(&rt, pid)[0];
        assert_eq!((n.start, n.end()), (start, end));
    }
    click(&mut rt, "note-preview-cancel");
    assert_eq!(notes(&rt, pid), [original]);
    assert!(!rt.state.session.can_undo());
    // Changing the correction grid must not change the roll's editing grid.
    key(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(notes(&rt, pid)[0].start, Time::new(13, 80));
}

#[test]
fn quantize_zero_and_escape_do_not_edit_or_steal_transport_shortcuts() {
    let (mut rt, osc, _) = keyboard(
        vec![Note::new(60, Time::new(1, 100), Time::new(1, 4), 92)],
        2,
    );
    rt.state.seek(Time::new(1, 4));
    let before = rt.state.project().clone();
    select_all(&mut rt, osc);
    open(&mut rt, osc);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(rt.state.status.playing);
    key(&mut rt, Key::Text("l".into()), Mods::NONE);
    key(&mut rt, Key::Delete, Mods::NONE);
    key(&mut rt, Key::Command('e'), Mods::CMD);
    assert!(rt.find("note-preview").is_some());
    assert!(!rt.state.files.active_modal());
    click(&mut rt, "note-preview-original");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "note-preview-result");
    assert_ne!(rt.state.project(), &before);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("note-preview").is_none());
    assert_eq!(rt.state.project(), &before);
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.transport.start_marker, Time::new(1, 4));
    assert_eq!(rt.state.transport.cursor, Time::new(1, 4));
    open(&mut rt, osc);
    strength(&mut rt, 0);
    click(&mut rt, "note-preview-apply");
    assert_eq!(rt.state.project(), &before);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn quantize_rejects_the_whole_selection_and_discards_an_earlier_valid_preview() {
    let original = vec![
        Note::new(60, Time::new(3, 32), Time::new(1, 16), 80),
        Note::new(64, Time::new(1, 64), Time::new(1, 8), 90),
        Note::new(60, Time::new(11, 64), Time::new(1, 8), 60),
    ];
    let (mut rt, osc, pid) = keyboard(original.clone(), 1);
    click(&mut rt, &format!("note-select-{osc}"));
    gesture(&mut rt, osc, (0.14, 0.5), (-0.13, 0.49), false);
    open(&mut rt, osc);
    strength(&mut rt, 50);
    assert_eq!(notes(&rt, pid)[0].end(), original[2].start);
    assert_eq!(notes(&rt, pid)[2], original[2]);
    strength(&mut rt, 100);
    assert!(rt.find("note-preview-error").is_some());
    assert!(rt.state.preview.is_none());
    click(&mut rt, "note-preview-apply");
    assert_eq!(notes(&rt, pid), original);
    assert!(!rt.state.session.can_undo());
    strength(&mut rt, 50);
    click(&mut rt, "note-preview-apply");
    assert_eq!(notes(&rt, pid)[0].end(), original[2].start);
}

#[test]
fn quantize_rejects_end_overrun_collapsed_gates_and_colliding_selected_notes() {
    let short = |start| Note::new(60, Time::new(start, 128), Time::new(1, 128), 90);
    for (source, mode) in [
        (vec![short(126)], "starts"),
        (vec![short(1)], "both"),
        (vec![short(1)], "ends"),
        (vec![short(1), short(3)], "starts"),
    ] {
        let (mut rt, osc, pid) = keyboard(source.clone(), 1);
        select_all(&mut rt, osc);
        open(&mut rt, osc);
        click(&mut rt, &format!("quantize-{mode}"));
        assert!(rt.find("note-preview-error").is_some());
        assert_eq!(notes(&rt, pid), source);
        assert!(!rt.state.session.can_undo());
    }
}

#[test]
fn quantize_rejects_an_overloaded_preview_and_keeps_the_current_score_playing() {
    use diva_domain::{Connection, Port};
    let mut p = Project::new("One-frame loop");
    p.bpm = 120.;
    p.loop_range.enabled = true;
    p.loop_range.end = Time::new(1, 96_000);
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let id = osc.id;
    let inst = Node::new(NodeKind::Instrument, "Instrument", 750., 0.);
    let mut pattern = Pattern::new("Voices", Time::ONE);
    pattern.notes = (60..69)
        .map(|pitch| Note::new(pitch, Time::new(1, 100), Time::new(1, 4), 80))
        .collect();
    p.placements.push(Placement::new(id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&osc, Port::Out, &inst, 0),
        Connection::new(&inst, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([osc, inst]);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, "play");
    select_all(&mut rt, id);
    open(&mut rt, id);
    assert!(rt.find("note-preview-error").is_some());
    assert!(rt.state.preview.is_none());
    assert!(rt.state.status.playing);
    strength(&mut rt, 50);
    assert!(rt.find("note-preview-error").is_none());
    assert_eq!(
        rt.state.project().patterns[0].notes[0].start,
        Time::new(1, 200)
    );
    assert!(rt.state.status.playing);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn quantize_stays_bound_to_the_original_pattern_under_follow() {
    let (mut rt, id, _, verse, bridge) = super::super::catalog::arrangement();
    select_all(&mut rt, id);
    key(&mut rt, Key::Right, Mods::ALT);
    let before = rt.state.project().clone();
    open(&mut rt, id);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    rt.update(|s, _| s.seek(Time::bars(7)));
    rt.frame(0.);
    strength(&mut rt, 50);
    click(&mut rt, "note-preview-apply");
    assert_eq!(notes(&rt, verse)[0].start, Time::new(1, 512));
    assert_eq!(rt.state.project().pattern(bridge), before.pattern(bridge));
    assert_eq!(rt.state.roll(id).pattern, Some(bridge));
    assert!(rt.state.status.playing);
}

#[test]
fn quantize_requires_a_selection_and_keeps_the_roll_visible_at_minimum_size() {
    let (rt, id, pid) = keyboard(
        vec![Note::new(60, Time::new(1, 10), Time::new(1, 8), 89)],
        1,
    );
    let mut rt = application_for(Workspace::for_project(rt.state.project().clone()))
        .headless_runtime(
            (960., 520.),
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
    rt.frame(0.);
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("note-menu-{id}"));
    assert!(rt.find("note-action-quantize").is_none());
    click(&mut rt, "note-action-all");
    open(&mut rt, id);
    let [_, grid_y, _, grid_h] = grid(&rt, id);
    let [x, y, w, h] = rt.presented("note-preview").unwrap().0;
    assert!(x > 0. && x + w < 960. && y + h < 520.);
    assert!(y > grid_y + grid_h);
    for division in [8, 12, 16, 24, 32, 48] {
        click(&mut rt, &format!("quantize-grid-{division}"));
    }
    assert_eq!(notes(&rt, pid)[0].start, Time::new(5, 48));
    let (x, y) = rt.find(&format!("roll-{id}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert!(rt.find("note-preview").is_none());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn quantize_keeps_a_preview_that_crosses_the_downbeat_in_view() {
    let n = Note::new(60, Time::new(63, 64), Time::new(1, 128), 72);
    let note = n.id;
    let (mut rt, osc, _) = keyboard(vec![n], 2);
    select_all(&mut rt, osc);
    open(&mut rt, osc);
    let visible = |rt: &Runtime<Workspace>, page| {
        assert_eq!(rt.state.roll(osc).page, page);
        assert!(rt.find(&format!("selected-{osc}-{note}")).is_some());
    };
    visible(&rt, 1);
    click(&mut rt, "note-preview-original");
    visible(&rt, 0);
    click(&mut rt, "note-preview-result");
    visible(&rt, 1);
    click(&mut rt, "note-preview-cancel");
    visible(&rt, 0);
    open(&mut rt, osc);
    click(&mut rt, "note-preview-apply");
    visible(&rt, 1);
}

#[test]
fn quantize_strength_keyboard_edit_respects_the_slider_and_preserves_timeline_snap() {
    let n = Note::new(60, Time::new(1, 100), Time::new(1, 8), 90);
    let (mut rt, osc, pid) = keyboard(vec![n], 1);
    click(&mut rt, "snap");
    click(&mut rt, "snap-2");
    select_all(&mut rt, osc);
    open(&mut rt, osc);
    click(&mut rt, "quantize-strength");
    key(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(notes(&rt, pid)[0].start, Time::new(51, 10_000));
    key(&mut rt, Key::Home, Mods::NONE);
    assert_eq!(notes(&rt, pid)[0].start, Time::new(1, 100));
    key(&mut rt, Key::End, Mods::NONE);
    assert_eq!(notes(&rt, pid)[0].start, Time::ZERO);
    click(&mut rt, "note-preview-apply");
    at(&mut rt, "ruler", (6.37 / 32., 0.7), (0., 0.), false);
    assert_eq!(rt.state.playback_start(), Time::new(13, 2));
}
