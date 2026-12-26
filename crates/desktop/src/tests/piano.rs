use super::*;
use diva_domain::{Node, NodeKind, Note, Pattern, Placement, Time};
use rune::{Key, Mods};

pub(crate) fn keyboard(notes: Vec<Note>, length: i64) -> (Runtime<Workspace>, Id, Id) {
    let mut p = Project::new("Étude");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let id = osc.id;
    let mut pattern = Pattern::new("Verse", Time::bars(length));
    pattern.notes = notes;
    let shared = pattern.id;
    p.placements.push(Placement::new(id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.nodes.push(osc);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    (rt, id, shared)
}

fn c4(start: i64, duration: i64) -> Note {
    Note::new(60, Time::new(start, 16), Time::new(duration, 16), 100)
}

fn grid(rt: &Runtime<Workspace>, id: Id) -> [f32; 4] {
    rt.presented(&format!("roll-{id}"))
        .expect("mounted piano roll")
        .0
}

fn gesture(rt: &mut Runtime<Workspace>, id: Id, from: (f32, f32), delta: (f32, f32), cancel: bool) {
    let [x, y, w, h] = grid(rt, id);
    let left = x + from.0 * w;
    let top = y + from.1 * h;
    rt.pointer_down(left, top);
    rt.pointer_move(left + w * delta.0, top + h * delta.1);
    rt.frame(0.);
    if cancel {
        key_event_escape(rt);
    }
    rt.pointer_up(left + w * delta.0, top + h * delta.1);
    rt.frame(0.);
}

const C4: f32 = 11.5 / 12.;

#[test]
fn click_and_drag_draw_notes_and_preserve_the_gesture_as_a_single_edit() {
    let (mut rt, id, pattern) = keyboard(vec![], 1);
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    let p = rt.state.project().pattern(pattern).unwrap();
    assert_eq!(p.notes.len(), 1);
    let n = &p.notes[0];
    assert_eq!(
        (n.pitch, n.velocity, n.start, n.duration),
        (60, 100, Time::ZERO, Time::new(1, 16))
    );
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .notes
            .is_empty()
    );
    gesture(&mut rt, id, (0.26, C4), (3. / 16., 0.), true);
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .notes
            .is_empty()
    );
    gesture(&mut rt, id, (0.26, C4), (3. / 16., 0.), false);
    let n = &rt.state.project().pattern(pattern).unwrap().notes[0];
    assert_eq!((n.start, n.duration), (Time::new(1, 4), Time::new(1, 4)));
    click(&mut rt, "undo");
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .notes
            .is_empty()
    );
}

#[test]
fn body_and_edge_edits_move_and_resize_but_a_collision_is_atomic() {
    let (mut rt, id, pid) = keyboard(vec![c4(0, 2), c4(5, 2)], 1);
    let original = rt.state.project().pattern(pid).unwrap().clone();
    gesture(&mut rt, id, (0.03, C4), (4. / 16., 0.), false);
    assert_eq!(rt.state.project().pattern(pid).unwrap(), &original);
    assert!(rt.state.notice.is_some());
    click(&mut rt, "dismiss-notice");
    gesture(&mut rt, id, (0.03, C4), (4. / 16., -3. / 12.), false);
    let n = &rt.state.project().pattern(pid).unwrap().notes[0];
    assert_eq!(
        (n.pitch, n.start, n.duration),
        (63, Time::new(1, 4), Time::new(1, 8))
    );
    gesture(
        &mut rt,
        id,
        (6. / 16. - 0.004, C4 - 3. / 12.),
        (2. / 16., 0.),
        false,
    );
    assert_eq!(
        rt.state.project().pattern(pid).unwrap().notes[0].duration,
        Time::new(1, 4)
    );
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().pattern(pid).unwrap(), &original);
}

#[test]
fn keyboard_cursor_toggles_onsets_and_shift_resizes_by_one_step() {
    let (mut rt, id, pid) = keyboard(vec![], 1);
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    for arrow in [Key::Right, Key::Up, Key::Enter] {
        key(&mut rt, arrow, Mods::NONE);
    }
    let notes = &rt.state.project().pattern(pid).unwrap().notes;
    assert_eq!(notes.len(), 2);
    assert_eq!((notes[1].pitch, notes[1].start), (61, Time::new(1, 16)));
    key(
        &mut rt,
        Key::Right,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    assert_eq!(
        rt.state.project().pattern(pid).unwrap().notes[1].duration,
        Time::new(1, 8)
    );
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project().pattern(pid).unwrap().notes.len(), 1);
}

#[test]
fn each_octave_and_grid_keep_absolute_pitch_and_existing_notes() {
    let (mut rt, id, pid) = keyboard(vec![c4(1, 1)], 2);
    let original = rt.state.project().pattern(pid).unwrap().notes[0].clone();
    click(&mut rt, &format!("next-page-{id}"));
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave-9");
    click(&mut rt, &format!("division-{id}"));
    click(&mut rt, "division-32");
    gesture(&mut rt, id, (0.01, 0.02), (0., 0.), false);
    assert_eq!(rt.state.project().pattern(pid).unwrap().notes.len(), 1);
    gesture(&mut rt, id, (0.01, 4.5 / 12.), (0., 0.), false);
    let notes = &rt.state.project().pattern(pid).unwrap().notes;
    assert_eq!(notes[0], original);
    assert_eq!(
        (notes[1].pitch, notes[1].start, notes[1].duration),
        (127, Time::ONE, Time::new(1, 32))
    );
    click(&mut rt, &format!("previous-page-{id}"));
    click(&mut rt, &format!("octave-{id}"));
    click(&mut rt, "octave--1");
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    assert_eq!(rt.state.project().pattern(pid).unwrap().notes[2].pitch, 0);
}

#[test]
fn meter_changes_note_grid_spacing_without_retiming_existing_music() {
    let (mut rt, id, pid) = keyboard(vec![c4(0, 1)], 1);
    click(&mut rt, "meter");
    click(&mut rt, "meter-7-8");
    gesture(&mut rt, id, (0.51, C4), (0., 0.), false);
    click(&mut rt, &format!("division-{id}"));
    click(&mut rt, "division-8");
    gesture(&mut rt, id, (0.78, C4), (0., 0.), false);
    let notes = &rt.state.project().pattern(pid).unwrap().notes;
    assert_eq!(notes[0].duration, Time::new(1, 16));
    assert_eq!(
        (notes[1].start, notes[1].duration),
        (Time::new(1, 2), Time::new(1, 14))
    );
    assert_eq!(
        (notes[2].start, notes[2].duration),
        (Time::new(5, 7), Time::new(1, 7))
    );
}

#[test]
fn a_distant_click_centers_the_node_and_leaves_the_grid_untouched() {
    let (mut rt, id, pid) = keyboard(vec![], 1);
    key_event_escape(&mut rt);
    let initial = rt.state.canvas.camera();
    gesture(&mut rt, id, (0.01, C4), (0., 0.), false);
    assert!(rt.state.canvas.camera().zoom > initial.zoom);
    assert!(rt.state.project().pattern(pid).unwrap().notes.is_empty());
}

#[test]
fn loaded_low_notes_open_on_a_useful_octave_and_a_key_does_not_insert() {
    let (mut rt, id, pid) = keyboard(vec![Note::new(36, Time::ZERO, Time::ONE, 100)], 1);
    click(&mut rt, &format!("key-{id}-36"));
    assert_eq!(rt.state.project().pattern(pid).unwrap().notes.len(), 1);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn chord_stems_never_overlap_and_keyboard_adjustments_target_the_focused_stem() {
    let first = c4(0, 2);
    let next = Note::new(67, Time::ZERO, Time::new(1, 8), 85);
    let (a, b) = (first.id, next.id);
    let (mut rt, id, pid) = keyboard(vec![first, next], 1);
    let first = format!("stem-{id}-{a}");
    let second = format!("stem-{id}-{b}");
    let [x, _, w, _] = rt.presented(&first).expect("first velocity stem").0;
    let [u, _, _, h] = rt.presented(&second).expect("second velocity stem").0;
    assert!(x + w <= u + 0.01);
    drag(&mut rt, &first, 0., h, true);
    assert_eq!(
        rt.state.project().pattern(pid).unwrap().notes[0].velocity,
        100
    );
    drag(&mut rt, &first, 0., h, false);
    assert_eq!(
        rt.state.project().pattern(pid).unwrap().notes[0].velocity,
        1
    );
    key(&mut rt, Key::Up, Mods::NONE);
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Down, Mods::NONE);
    let notes = &rt.state.project().pattern(pid).unwrap().notes;
    assert_eq!((notes[0].velocity, notes[1].velocity), (2, 84));
    drag(&mut rt, &second, 0., -h, false);
    assert_eq!(
        rt.state.project().pattern(pid).unwrap().notes[1].velocity,
        127
    );
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().pattern(pid).unwrap().notes[1].velocity,
        84
    );
}

#[test]
fn collapsing_velocity_keeps_notes_and_expands_the_playable_area() {
    let (mut rt, id, _) = keyboard(vec![c4(0, 2)], 1);
    let h = grid(&rt, id)[3];
    let toggle = format!("velocity-{id}");
    let lane = format!("velocity-lane-{id}");
    assert!(rt.find(&lane).is_some());
    click(&mut rt, &toggle);
    assert!(rt.find(&lane).is_none());
    assert!(grid(&rt, id)[3] > h);
    click(&mut rt, &toggle);
    assert_eq!(grid(&rt, id)[3], h);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn audition_mode_stays_local_to_the_oscillator() {
    let (mut rt, id, _) = keyboard(vec![], 1);
    let speaker = format!("audition-{id}");
    assert!(rt.find(&speaker).is_some());
    click(&mut rt, &speaker);
    click(&mut rt, &format!("key-{id}-62"));
    assert!(rt.state.project().patterns[0].notes.is_empty());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn the_stopped_roll_names_zero_one_and_multiple_notes() {
    for (count, label) in [(0, "0 notes"), (2, "2 notes"), (1, "1 note")] {
        let (rt, _, _) = keyboard((0..count).map(|step| c4(step, 1)).collect(), 1);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some(label)),
            "missing {label}"
        );
    }
}

#[test]
fn keyboard_fills_only_the_remaining_time_at_a_fractional_pattern_extension() {
    use diva_domain::Command;
    let (mut rt, osc, pattern) = keyboard(vec![], 2);
    let slice = rt.state.project().placements[0].id;
    rt.update(|s, _| {
        assert!(s.apply(Command::SetRate(slice, Time::new(1, 2))));
        assert!(s.apply(Command::Trim(slice, Time::ZERO, Time::new(33, 8))));
    });
    rt.frame(0.);
    assert_eq!(
        rt.state.project().pattern(pattern).unwrap().length,
        Time::new(33, 16)
    );
    click(&mut rt, &format!("division-{osc}"));
    click(&mut rt, "division-8");
    for _ in 0..2 {
        click(&mut rt, &format!("next-page-{osc}"));
    }
    rt.update(|_, tx| tx.focus(format!("roll-{osc}"), true));
    rt.frame(0.);
    key(&mut rt, Key::Enter, Mods::NONE);
    let notes = &rt.state.project().pattern(pattern).unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(
        (notes[0].start, notes[0].duration),
        (Time::bars(2), Time::new(1, 16))
    );
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.project().pattern(pattern).unwrap().notes.len(), 1);
    assert!(rt.state.notice.is_none());
    click(&mut rt, "undo");
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .notes
            .is_empty()
    );
}

fn long_pattern_window() -> (Runtime<Workspace>, Id) {
    let mut p = Project::new("Long source");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let id = osc.id;
    let mut pattern = Pattern::new("Verse", Time::ONE);
    p.placements.push(Placement::new(id, &pattern, Time::ZERO));
    pattern.length = Time::bars(i64::MAX);
    p.patterns.push(pattern);
    p.nodes.push(osc);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    (rt, id)
}

#[test]
fn drawing_fills_a_cell_with_a_long_source_and_short_placement() {
    let (mut rt, id) = long_pattern_window();
    gesture(&mut rt, id, (0.07, C4), (0., 0.), false);
    let note = &rt.state.project().patterns[0].notes[0];
    assert_eq!(note.start, Time::new(1, 16));
    assert_eq!(note.duration, Time::new(1, 16));
}

#[test]
fn keyboard_fills_a_step_when_the_whole_unplayed_source_would_overflow() {
    let (mut rt, id) = long_pattern_window();
    rt.update(|_, tx| tx.focus(format!("roll-{id}"), true));
    rt.frame(0.);
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    let note = &rt.state.project().patterns[0].notes[0];
    assert_eq!(note.start, Time::new(1, 16));
    assert_eq!(note.duration, Time::new(1, 16));
}

#[test]
fn moving_a_note_after_extension_does_not_require_a_representable_last_onset() {
    let duration = Time::new(4_000_000_000_000_000_000, 4_000_000_000_000_000_001);
    let (mut rt, osc, pid) = keyboard(vec![Note::new(60, Time::ZERO, duration, 100)], 2);
    let id = rt.state.project().placements[0].id;
    rt.update(|s, _| assert!(s.apply(diva_domain::Command::Trim(id, Time::ZERO, Time::bars(4)))));
    rt.frame(0.);
    gesture(&mut rt, osc, (0.25, C4), (0., -1. / 12.), false);
    let n = &rt.state.project().pattern(pid).unwrap().notes[0];
    assert_eq!((n.pitch, n.start, n.duration), (61, Time::ZERO, duration));
    assert!(rt.state.notice.is_none());
}

fn move_extreme_duration(delta: (f32, f32)) -> Note {
    let duration = Time::new(3_000_000_000_000_000_000, 4_000_000_000_000_000_001);
    let (mut rt, osc, pid) = keyboard(vec![Note::new(60, Time::ZERO, duration, 100)], 1);
    gesture(&mut rt, osc, (0.25, C4), delta, false);
    rt.state.project().pattern(pid).unwrap().notes[0].clone()
}

#[test]
fn dragging_beyond_the_end_of_an_unusual_gate_still_clamps_to_the_last_onset() {
    let n = move_extreme_duration((5. / 16., 0.));
    assert_eq!(n.end(), Time::ONE);
}

#[test]
fn an_unrepresentable_drag_is_rejected_as_one_edit() {
    let n = move_extreme_duration((1. / 16., -1. / 12.));
    assert_eq!((n.pitch, n.start), (60, Time::ZERO));
}

fn large_extended_roll() -> (Runtime<Workspace>, Id) {
    let mut p = Project::new("Long source");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 40.);
    let id = osc.id;
    let pattern = Pattern::new("Verse", Time::bars(1 << 59));
    let mut clip = Placement::new(id, &pattern, Time::ZERO);
    let slice = clip.id;
    clip.duration = Time::ONE;
    clip.offset = Time::bars((1 << 59) - 1);
    p.placements.push(clip);
    p.patterns.push(pattern);
    p.nodes.push(osc);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    rt.update(|s, _| {
        assert!(s.apply(diva_domain::Command::Trim(slice, Time::ZERO, Time::bars(2))))
    });
    rt.frame(0.);
    click(&mut rt, &format!("next-page-{id}"));
    assert_eq!(rt.state.roll(id).page, 1 << 59);
    (rt, id)
}

#[test]
fn unrepresentable_extension_cells_never_change_the_song_by_pointer() {
    let (mut rt, id) = large_extended_roll();
    let before = rt.state.project().clone();
    gesture(&mut rt, id, (0.07, C4), (0., 0.), false);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn unrepresentable_extension_cells_still_allow_keyboard_navigation() {
    let (mut rt, id) = large_extended_roll();
    let before = rt.state.project().clone();
    rt.update(|_, tx| tx.focus(format!("roll-{id}"), true));
    rt.frame(0.);
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Enter, Mods::NONE);
    key(&mut rt, Key::Right, Mods::NONE);
    key(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(rt.state.project(), &before);
    key(&mut rt, Key::Left, Mods::NONE);
    click(&mut rt, &format!("previous-page-{id}"));
    assert_eq!(rt.state.roll(id).page, (1 << 59) - 1);
}

#[test]
fn the_placement_extension_handles_a_whole_note_on_a_very_late_page() {
    let (mut rt, id) = large_extended_roll();
    let pattern = rt.state.project().patterns[0].id;
    let onset = Time::bars(1 << 59);
    let note = Note::new(60, onset, Time::ONE, 100);
    rt.update(|s, _| assert!(s.apply(diva_domain::Command::AddNote(pattern, note))));
    rt.frame(0.);
    gesture(&mut rt, id, (0.2, C4), (0., -1. / 12.), false);
    let note = &rt.state.project().patterns[0].notes[0];
    assert_eq!((note.start, note.pitch), (onset, 61));
}

#[test]
fn extension_drawing_validates_the_complete_drag_before_committing_any_gate() {
    let (mut rt, id) = large_extended_roll();
    click(&mut rt, &format!("previous-page-{id}"));
    let before = rt.state.project().clone();
    gesture(&mut rt, id, (0.94, C4), (0.05, 0.), false);
    assert_eq!(rt.state.project(), &before);
}

#[test]
fn an_unrepresentable_first_cell_can_grow_into_an_exact_two_cell_gate() {
    let (mut rt, id) = large_extended_roll();
    gesture(&mut rt, id, (0.01, C4), (1. / 16., 0.), false);
    let notes = &rt.state.project().patterns[0].notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(
        (notes[0].start, notes[0].duration),
        (Time::bars(1 << 59), Time::new(1, 8))
    );
    click(&mut rt, "undo");
    assert!(rt.state.project().patterns[0].notes.is_empty());
}

#[test]
fn dragging_at_half_a_grid_step_rounds_forward_in_an_imported_eleven_eight_phrase() {
    let note = Note::new(60, Time::new(59, 44), Time::new(1, 44), 90);
    let id = note.id;
    let neighbor = Note::new(61, Time::new(58, 44), Time::new(1, 44), 100);
    let (mut rt, osc, pid) = keyboard(vec![note, neighbor], 2);
    rt.update(|s, _| {
        assert!(s.apply(diva_domain::Command::SetMeter(diva_domain::Meter {
            beats: 11,
            denominator: 8
        })))
    });
    rt.frame(0.);
    click(&mut rt, &format!("next-page-{osc}"));
    gesture(&mut rt, osc, (15.15 / 44., C4), (0., -1. / 12.), false);
    let changed = rt
        .state
        .project()
        .pattern(pid)
        .unwrap()
        .notes
        .iter()
        .find(|n| n.id == id)
        .unwrap();
    assert_eq!((changed.pitch, changed.start), (61, Time::new(15, 11)));
}

#[test]
fn shortening_a_clipped_note_after_another_extension_never_lengthens_it() {
    use diva_domain::Command;
    for mouse in [false, true] {
        let (mut rt, osc, id) = keyboard(vec![], 2);
        let placement = rt.state.project().placements[0].id;
        rt.update(|s, _| {
            assert!(s.apply(Command::SetRate(placement, Time::new(1, 2))));
            assert!(s.apply(Command::Trim(placement, Time::ZERO, Time::new(33, 8))));
        });
        rt.frame(0.);
        click(&mut rt, &format!("division-{osc}"));
        click(&mut rt, "division-8");
        for _ in 0..2 {
            click(&mut rt, &format!("next-page-{osc}"));
        }
        rt.update(|_, tx| tx.focus(format!("roll-{osc}"), true));
        rt.frame(0.);
        key(&mut rt, Key::Enter, Mods::NONE);
        rt.update(|s, _| assert!(s.apply(Command::Trim(placement, Time::ZERO, Time::new(35, 8)))));
        rt.frame(0.);
        let original = rt.state.project().pattern(id).unwrap().notes[0].clone();
        assert_eq!(original.duration, Time::new(1, 16));
        let shift = Mods {
            shift: true,
            ..Mods::NONE
        };
        let revision = rt.state.session.revision();
        if mouse {
            gesture(
                &mut rt,
                osc,
                (1. / 16. - 0.002, 0.5 / 12.),
                (-1. / 8., 0.),
                false,
            );
        } else {
            key(&mut rt, Key::Left, shift);
        }
        assert_eq!(
            rt.state.project().pattern(id).unwrap().notes,
            vec![original],
            "mouse={mouse}"
        );
        assert_eq!(rt.state.session.revision(), revision);
        key(&mut rt, Key::Right, shift);
        assert_eq!(
            rt.state.project().pattern(id).unwrap().notes[0].duration,
            Time::new(3, 16)
        );
    }
}

#[test]
fn seeking_to_a_page_boundary_after_extension_keeps_the_exact_whole_bar() {
    let d = 5_000_000_000_000_000_025;
    let mut p = Project::new("Exact edge");
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let id = osc.id;
    let pattern = Pattern::new("Verse", Time::ONE);
    let mut placement = Placement::new(id, &pattern, Time::new(8, d));
    placement.offset = Time::new(4, d);
    placement.duration = Time::new(d / 3 - 1, d / 3);
    placement.rate = Time::new(1, 2);
    let expand = diva_domain::Command::Trim(
        placement.id,
        placement.start,
        placement.end() + Time::bars(2),
    );
    p.patterns.push(pattern);
    p.nodes.push(osc);
    p.placements.push(placement);
    let mut rt = project_window(p);
    rt.update(|s, _| assert!(s.apply(expand)));
    let narrow = Time::new(1, 2_000_000_000_000_000_001);
    for (delta, page) in [(Time::ZERO - narrow, 0), (Time::ZERO, 1), (narrow, 1)] {
        rt.update(|s, _| s.seek(Time::bars(2) + delta));
        rt.frame(0.);
        assert_eq!(
            rt.state.roll(id).page,
            page,
            "time relative to edge {delta:?}"
        );
    }
}

mod selection;

mod quantize;

mod humanize;

#[test]
fn midi_expression_lane_edits_preserve_notes_and_support_history() {
    use diva_domain::ExpressionLane as Lane;
    let (mut rt, id, pattern) = keyboard(vec![c4(0, 2)], 1);
    let selector = format!("performance-lane-{id}");
    let cell = |step| format!("expression-cell-{id}-{step}");
    click(&mut rt, &selector);
    click(&mut rt, "lane-sustain");
    let h = rt.presented(&cell(0)).unwrap().0[3];
    drag(&mut rt, &cell(0), 0., -h / 3., false);
    drag(&mut rt, &cell(4), 0., h / 3., false);
    let phrase = rt.state.project().pattern(pattern).unwrap();
    assert_eq!(phrase.notes.len(), 1);
    assert_eq!(
        phrase
            .expression
            .iter()
            .map(|p| (p.lane, p.time, p.value))
            .collect::<Vec<_>>(),
        [
            (Lane::Sustain, Time::ZERO, 127),
            (Lane::Sustain, Time::new(1, 4), 0)
        ]
    );
    click(&mut rt, "undo");
    assert_eq!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .expression
            .len(),
        1
    );
    click(&mut rt, "redo");
    click(&mut rt, &selector);
    click(&mut rt, "lane-bend");
    drag(&mut rt, &cell(1), 0., -h / 3., false);
    drag(&mut rt, &cell(6), 0., -h / 6., false);
    key(&mut rt, Key::Home, Mods::NONE);
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .expression
            .iter()
            .any(|point| {
                point.lane == Lane::PitchBend
                    && point.time == Time::new(3, 8)
                    && point.value == Lane::BEND_CENTER
            })
    );
    key(&mut rt, Key::Delete, Mods::NONE);
    assert_eq!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .expression
            .len(),
        3
    );
    click(&mut rt, &selector);
    click(&mut rt, "lane-note-pressure");
    click(&mut rt, "pressure-pitch-60");
    drag(&mut rt, &cell(2), 0., -h / 4., false);
    assert!(
        rt.state
            .project()
            .pattern(pattern)
            .unwrap()
            .expression
            .iter()
            .any(|point| {
                point.lane == Lane::NotePressure(60)
                    && point.time == Time::new(1, 8)
                    && point.value > 64
            })
    );
}
