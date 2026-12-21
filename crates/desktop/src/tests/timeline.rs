use super::catalog::arrangement;
use super::*;
use diva_domain::{Param, Target, Time};
use rune::{Key, Mods};

mod marker;
mod mix;

#[test]
fn full_and_folded_rulers_scrub_the_grid_and_cancel_to_the_original_position() {
    let (mut rt, id, _, _, b) = arrangement();
    at(&mut rt, "ruler", (7. / 32., 0.65), (0., 0.), false);
    assert_eq!(rt.state.transport.cursor, Time::bars(7));
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    assert_eq!(rt.state.roll(id).page, 3);
    at(&mut rt, "ruler", (12. / 32., 0.65), (4. / 32., 0.), true);
    assert_eq!(rt.state.transport.cursor, Time::bars(7));
    click(&mut rt, "toggle-timeline");
    assert!(rt.find("ruler").is_none());
    at(&mut rt, "mini", (0., 0.5), (2.065 / 32., 0.), false);
    assert_eq!(rt.state.transport.cursor, Time::bars(2));
    assert!(!rt.state.session.can_undo());
}

#[test]
fn loop_follows_selection_and_the_strip_can_move_and_trim_with_snap() {
    let (mut rt, _, verse, _, _) = arrangement();
    click(&mut rt, &format!("clip-{verse}"));
    click(&mut rt, "selection-loop");
    let range = rt.state.project().loop_range;
    assert_eq!(
        (range.start, range.end, range.enabled),
        (Time::ZERO, Time::bars(2), true)
    );
    let width = rt.presented("ruler").unwrap().0[2];
    let bar = width / 32.;
    drag(&mut rt, "brace", bar * 4.08, 0., false);
    assert_eq!(rt.state.project().loop_range.start, Time::bars(4));
    assert_eq!(rt.state.project().loop_range.end, Time::bars(6));
    drag(&mut rt, "loop-left", bar * 0.52, 0., false);
    assert_eq!(rt.state.project().loop_range.start, Time::new(9, 2));
    drag(&mut rt, "loop-right", bar, 0., true);
    assert_eq!(rt.state.project().loop_range.end, Time::bars(6));
    click(&mut rt, "snap");
    click(&mut rt, "snap-8");
    drag(&mut rt, "loop-right", bar * 1.12, 0., false);
    assert_eq!(rt.state.project().loop_range.end, Time::new(57, 8));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().loop_range.end, Time::bars(6));
}

#[test]
fn lane_label_focus_and_mute_solo_edit_the_source_not_the_placement() {
    let (mut rt, id, verse, _, _) = arrangement();
    key_event_escape(&mut rt);
    let initial = rt.state.canvas.camera();
    click(&mut rt, &format!("lane-title-{id}"));
    assert!(rt.state.canvas.camera().zoom > initial.zoom);
    for param in [Param::Mute, Param::Solo] {
        click(&mut rt, &format!("lane-{param:?}-{id}"));
        assert_eq!(
            rt.state
                .project()
                .value(Target::Node(id, param), Time::ZERO),
            Some(1.)
        );
    }
    assert!(rt.state.project().placement(verse).is_some());
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    assert_eq!(
        rt.state
            .project()
            .value(Target::Node(id, Param::Mute), Time::ZERO),
        Some(0.)
    );
}

#[test]
fn selecting_one_placement_opens_its_source_and_shows_shared_uses() {
    let (mut rt, id, verse, a, b) = arrangement();
    let repeat = rt.state.project().placements[1].id;
    let bridge = rt.state.project().placements[2].id;
    click(&mut rt, &format!("clip-{bridge}"));
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    assert_eq!(rt.state.roll(id).page, 1);
    click(&mut rt, &format!("clip-{verse}"));
    assert_eq!(rt.state.selected, [verse]);
    assert_eq!(rt.state.roll(id).pattern, Some(a));
    assert!(rt.find(&format!("shared-{repeat}")).is_some());
    assert!(rt.find(&format!("shared-{bridge}")).is_none());
    click(&mut rt, "selected-pattern");
    click(&mut rt, &format!("choose-{b}"));
    assert_eq!(rt.state.project().placement(verse).unwrap().pattern, b);
    click(&mut rt, "edit-pattern");
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    key(&mut rt, Key::Escape, Mods::NONE);
}

fn bar_width(rt: &Runtime<Workspace>) -> f32 {
    rt.presented("ruler").unwrap().0[2] / rt.state.project().length.as_f64() as f32
}

#[test]
fn empty_click_places_once_inside_the_free_interval_and_delete_keeps_the_pattern() {
    let (mut rt, id, _, a, _) = arrangement();
    let lane = format!("lane-{id}");
    let count = rt.state.project().placements.len();
    at(&mut rt, &lane, (5.5 / 32., 0.5), (0., 0.), false);
    assert_eq!(rt.state.project().placements.len(), count + 1);
    let slice = rt
        .state
        .project()
        .active_placement(id, Time::bars(4))
        .unwrap();
    assert_eq!(slice.pattern, a);
    assert_eq!(slice.duration, Time::bars(2));
    assert_eq!(rt.state.selected, [slice.id]);
    key(&mut rt, Key::Backspace, Mods::NONE);
    assert_eq!(rt.state.project().placements.len(), count);
    assert!(rt.state.project().pattern(a).is_some());
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().placements.len(), count + 1);
}

#[test]
fn range_menu_clips_long_patterns_and_leaves_space_after_shorter_sources() {
    let (mut rt, id, _, a, b) = arrangement();
    let lane = format!("lane-{id}");
    at(&mut rt, &lane, (10. / 32., 0.5), (4. / 32., 0.), true);
    assert!(rt.find("menu").is_none());
    at(&mut rt, &lane, (10. / 32., 0.5), (4. / 32., 0.), false);
    click(&mut rt, &format!("choose-{b}"));
    let bridge = rt
        .state
        .project()
        .active_placement(id, Time::bars(10))
        .unwrap();
    assert_eq!((bridge.pattern, bridge.duration), (b, Time::bars(4)));
    assert_eq!(rt.state.project().pattern(b).unwrap().length, Time::bars(6));
    click(&mut rt, "dismiss-notice");
    at(&mut rt, &lane, (24. / 32., 0.5), (-8. / 32., 0.), false);
    click(&mut rt, &format!("choose-{a}"));
    let p = rt.state.project();
    let slice = p.active_placement(id, Time::bars(16)).unwrap();
    assert_eq!((slice.pattern, slice.duration), (a, Time::bars(2)));
    assert!(p.active_placement(id, Time::bars(21)).is_none());
    key(
        &mut rt,
        Key::Command('d'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    let repeated = rt
        .state
        .project()
        .active_placement(id, Time::bars(18))
        .unwrap();
    assert_eq!(repeated.pattern, a);
    assert_eq!(rt.state.selected, [repeated.id]);
    click(&mut rt, "selected-pattern");
    click(&mut rt, "independent");
    assert_ne!(
        rt.state
            .project()
            .active_placement(id, Time::bars(18))
            .unwrap()
            .pattern,
        a
    );
    assert_eq!(
        rt.state
            .project()
            .active_placement(id, Time::bars(16))
            .unwrap()
            .pattern,
        a
    );
}

#[test]
fn snapped_move_copy_and_repeat_use_new_ids_and_extend_the_song_when_needed() {
    let (mut rt, osc, id, pattern, _) = arrangement();
    let click_id = format!("clip-{id}");
    let bar = bar_width(&rt);
    drag(&mut rt, &click_id, bar * 2., 0., false);
    assert_eq!(rt.state.project().placement(id).unwrap().start, Time::ZERO);
    assert!(rt.state.notice.is_some());
    click(&mut rt, "dismiss-notice");
    drag(&mut rt, &click_id, bar * 10.51, 0., true);
    assert_eq!(rt.state.project().placement(id).unwrap().start, Time::ZERO);
    drag(&mut rt, &click_id, bar * 10.51, 0., false);
    assert_eq!(
        rt.state.project().placement(id).unwrap().start,
        Time::new(21, 2)
    );
    modifiers(
        &mut rt,
        Mods {
            alt: true,
            ..Mods::NONE
        },
    );
    drag(&mut rt, &click_id, bar * 19.5, 0., false);
    modifiers(&mut rt, Mods::NONE);
    let p = rt.state.project();
    let copy = p.active_placement(osc, Time::bars(30)).unwrap();
    assert_ne!(copy.id, id);
    assert_eq!(copy.pattern, pattern);
    assert_eq!(rt.state.selected, [copy.id]);
    assert_eq!(p.placement(id).unwrap().start, Time::new(21, 2));
    click(&mut rt, "duplicate");
    assert_eq!(rt.state.project().length, Time::bars(34));
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().length, Time::bars(32));
}

#[test]
fn both_trim_edges_and_rate_preserve_the_slice_and_escape_restores_the_original() {
    let (mut rt, _, id, _, _) = arrangement();
    let bar = bar_width(&rt);
    let clip = format!("clip-{id}");
    let w = rt.presented(&clip).unwrap().0[2];
    at(&mut rt, &clip, (0.02, 0.5), (bar / w * 0.5, 0.), false);
    let p = rt.state.project().placement(id).unwrap();
    assert_eq!(
        (p.start, p.offset, p.duration),
        (Time::new(1, 2), Time::new(1, 2), Time::new(3, 2))
    );
    let w = rt.presented(&clip).unwrap().0[2];
    at(&mut rt, &clip, (0.98, 0.5), (-bar / w * 0.5, 0.), false);
    assert_eq!(
        rt.state.project().placement(id).unwrap().duration,
        Time::ONE
    );
    click(&mut rt, "rate");
    click(&mut rt, "rate-double");
    let p = rt.state.project().placement(id).unwrap();
    assert_eq!(
        (p.rate, p.offset, p.duration),
        (Time::bars(2), Time::new(1, 2), Time::new(1, 2))
    );
    let w = rt.presented(&clip).unwrap().0[2];
    at(&mut rt, &clip, (0.02, 0.5), (-bar / w * 0.25, 0.), true);
    assert_eq!(
        rt.state.project().placement(id).unwrap().offset,
        Time::new(1, 2)
    );
    at(&mut rt, &clip, (0.02, 0.5), (-bar / w * 0.25, 0.), false);
    assert_eq!(rt.state.project().placement(id).unwrap().offset, Time::ZERO);
    click(&mut rt, "rate");
    click(&mut rt, "rate-half");
    assert_eq!(
        rt.state.project().placement(id).unwrap().rate,
        Time::bars(2)
    );
    assert!(rt.state.notice.is_some());
}

#[test]
fn shift_selection_spans_multiple_rows_preserves_gaps_and_rejects_the_whole_move() {
    use diva_domain::{Node, NodeKind, Pattern, Placement, Project};
    let mut p = Project::new("Duet");
    let a = Node::new(NodeKind::Oscillator, "Piano", 0., 0.);
    let b = Node::new(NodeKind::Oscillator, "Bass", 0., 340.);
    let pattern = Pattern::new("Duet", Time::ONE);
    let x = Placement::new(a.id, &pattern, Time::bars(2));
    let y = Placement::new(b.id, &pattern, Time::bars(6));
    let z = Placement::new(b.id, &pattern, Time::bars(9));
    let (xid, yid) = (x.id, y.id);
    p.nodes.extend([a, b]);
    p.patterns.push(pattern);
    p.placements.extend([x, y, z]);
    let mut rt = project_window(p);
    let bar = bar_width(&rt);
    let cx = format!("clip-{xid}");
    let cy = format!("clip-{yid}");
    click(&mut rt, &cx);
    modifiers(
        &mut rt,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    for _ in 0..3 {
        click(&mut rt, &cy);
    }
    modifiers(&mut rt, Mods::NONE);
    assert_eq!(rt.state.selected.len(), 2);
    assert!(rt.find("rate").is_none());
    click(&mut rt, "selection-loop");
    let current = rt.state.project().loop_range;
    assert_eq!((current.start, current.end), (Time::bars(2), Time::bars(7)));
    drag(&mut rt, &cx, bar * 3., 34., false);
    assert_eq!(
        rt.state.project().placement(xid).unwrap().start,
        Time::bars(2)
    );
    assert_eq!(
        rt.state.project().placement(yid).unwrap().start,
        Time::bars(6)
    );
    assert!(rt.state.notice.is_some());
    click(&mut rt, "dismiss-notice");
    drag(&mut rt, &cy, bar * 4., -38., false);
    assert_eq!(
        rt.state.project().placement(xid).unwrap().start,
        Time::bars(6)
    );
    assert_eq!(
        rt.state.project().placement(yid).unwrap().start,
        Time::bars(10)
    );
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().placement(xid).unwrap().start,
        Time::bars(2)
    );
    assert_eq!(
        rt.state.project().placement(yid).unwrap().start,
        Time::bars(6)
    );
    key(&mut rt, Key::Delete, Mods::NONE);
    assert_eq!(rt.state.project().placements.len(), 1);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().placements.len(), 3);
}

fn focus_timeline_control(rt: &mut Runtime<Workspace>, key: &'static str) {
    rt.update(|_, tx| {
        tx.instant();
        tx.focus(key, true);
    });
    rt.frame(0.);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(key)));
}

fn advance_ruler(rt: &mut Runtime<Workspace>) {
    let before = rt.state.transport.cursor;
    key(rt, Key::Right, Mods::NONE);
    assert_eq!(rt.state.transport.cursor, before + Time::new(1, 4));
    rt.update(|_, tx| assert_eq!(tx.focused(), Some("ruler")));
}

#[test]
fn timeline_focus_survives_deleting_a_separate_placement_selection() {
    let (mut rt, _, verse, _, _) = arrangement();
    click(&mut rt, &format!("clip-{verse}"));
    focus_timeline_control(&mut rt, "ruler");
    advance_ruler(&mut rt);
    key(&mut rt, Key::Backspace, Mods::NONE);
    assert!(rt.state.project().placement(verse).is_none());
    assert!(rt.state.selected.is_empty());
    assert!(rt.find("ruler").is_some());
    advance_ruler(&mut rt);
}

#[test]
fn timeline_focus_keeps_the_ruler_active_when_switching_to_compact_controls() {
    let (mut rt, _, verse, _, _) = arrangement();
    click(&mut rt, &format!("clip-{verse}"));
    focus_timeline_control(&mut rt, "ruler");
    advance_ruler(&mut rt);
    rt.set_viewport((960., 520.), 2.);
    rt.frame(0.);
    assert_eq!(rt.state.selected, [verse]);
    assert!(!rt.state.session.can_undo());
    advance_ruler(&mut rt);
}

#[test]
fn timeline_focus_preserves_the_rate_dropdown_across_compact_layouts() {
    let (mut rt, _, verse, _, _) = arrangement();
    click(&mut rt, &format!("clip-{verse}"));
    focus_timeline_control(&mut rt, "rate");
    rt.set_viewport((960., 520.), 2.);
    rt.frame(0.);
    assert_eq!(rt.state.selected, [verse]);
    assert!(!rt.state.session.can_undo());
    assert!(rt.find("rate").is_some());
    rt.update(|_, tx| assert_eq!(tx.focused(), Some("rate")));
}

#[test]
fn timeline_focus_changes_do_not_reassign_interactive_wrappers() {
    let (mut rt, _, verse, _, _) = arrangement();
    rt.enable_key_warnings();
    click(&mut rt, &format!("clip-{verse}"));
    rt.set_viewport((960., 520.), 2.);
    rt.frame(0.);
    for warning in rt.key_warnings().unwrap() {
        assert!(!warning.contains("under \"#0/timeline\""), "{warning}");
    }
}

#[test]
fn the_timeline_names_a_one_bar_song() {
    let mut p = Project::new("One bar");
    p.length = Time::ONE;
    p.loop_range.end = Time::ONE;
    let rt = project_window(p);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.path.contains("/timeline/") && e.text.as_deref() == Some("1 bar"))
    );
}

#[test]
fn extending_a_shared_pattern_opens_empty_bars_and_preserves_every_other_use() {
    let (mut rt, osc, verse, pattern, _) = arrangement();
    let repeated = rt.state.project().placements[1].id;
    assert!(rt.state.apply(diva_domain::Command::MovePlacements(
        vec![repeated],
        Time::bars(2)
    )));
    rt.frame(0.);
    let before = rt.state.project().clone();
    let clip = format!("clip-{verse}");
    let unit = bar_width(&rt) / rt.presented(&clip).unwrap().0[2];
    at(&mut rt, &clip, (0.98, 0.5), (unit * 2., 0.), true);
    assert_eq!(rt.state.project(), &before);
    at(&mut rt, &clip, (0.98, 0.5), (unit * 2.5, 0.), false);
    assert_eq!(
        rt.state.project(),
        &before,
        "collision must roll back both lengths"
    );
    at(&mut rt, &clip, (0.98, 0.5), (unit * 2., 0.), false);
    let p = rt.state.project();
    assert_eq!(p.pattern(pattern).unwrap().length, Time::bars(4));
    assert_eq!(p.placement(verse).unwrap().duration, Time::bars(4));
    assert_eq!(p.placements[1..], before.placements[1..]);
    assert_eq!(p.patterns[0].notes, before.patterns[0].notes);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "redo");
    for page in 1..4 {
        click(&mut rt, &format!("next-page-{osc}"));
        assert_eq!(rt.state.roll(osc).page, page);
    }
}

#[test]
fn extending_under_a_running_cursor_with_a_fractional_source_keeps_the_roll_visible() {
    use diva_domain::{Node, NodeKind, Pattern, Placement};
    let mut p = Project::new("Live offset");
    p.bpm = 120.;
    let node = Node::new(NodeKind::Oscillator, "Phrases", 0., 30.);
    let id = node.id;
    let pattern = Pattern::new("Live", Time::new(7000000002, 7000000001));
    let mut slice = Placement::new(id, &pattern, Time::ZERO);
    let clip = format!("clip-{}", slice.id);
    slice.duration = Time::ONE;
    slice.offset = Time::new(1, 7000000001);
    p.nodes.push(node);
    p.placements.push(slice);
    p.patterns.push(pattern);
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    let time = Time::new(1333333333, 1000000000);
    rt.update(|s, tx| {
        s.status.playing = true;
        s.transport.cursor = time;
        s.transport.follow = true;
        tx.instant();
    });
    rt.frame(0.);
    let unit = bar_width(&rt) / rt.presented(&clip).unwrap().0[2];
    at(&mut rt, &clip, (0.98, 0.5), (unit, 0.), true);
    assert_eq!(rt.state.project().placements[0].duration, Time::ONE);
    at(&mut rt, &clip, (0.98, 0.5), (unit, 0.), false);
    assert_eq!(rt.state.project().placements[0].duration, Time::bars(2));
    rt.update(|s, tx| {
        s.piano.reveal(s.session.project(), time);
        tx.instant();
    });
    rt.frame(0.);
    assert_eq!(rt.state.roll(id).page, 1);
    assert!(rt.find(&format!("page-cursor-{id}")).is_some());
}

#[test]
fn repeating_an_extended_fractional_source_in_another_row_uses_exact_placement_edges() {
    use diva_domain::{Node, NodeKind, Pattern, Placement};
    for bar in [4, 8, 12] {
        let mut p = Project::new("Shared");
        p.length = Time::bars(32);
        let a = Node::new(NodeKind::Oscillator, "Lead", 0., 30.);
        let b = Node::new(NodeKind::Oscillator, "Double", 520., 30.);
        let lane = format!("lane-{}", b.id);
        let pattern = Pattern::new("Shared", Time::bars(2));
        let offset = Time::new(1, 1_000_000_000_000_000_001);
        let mut source = Placement::new(a.id, &pattern, Time::ZERO);
        source.offset = offset;
        source.duration = Time::ONE;
        let clip = format!("clip-{}", source.id);
        p.placements.push(source);
        p.placements
            .push(Placement::new(b.id, &pattern, Time::ZERO));
        let neighbors: &[i64] = match bar {
            4 => &[],
            8 => &[12],
            _ => &[10, 13],
        };
        for &start in neighbors {
            p.placements
                .push(Placement::new(b.id, &pattern, Time::bars(start)));
        }
        let oscillator = b.id;
        p.patterns.push(pattern);
        p.nodes.extend([a, b]);
        let mut rt = project_window(p);
        let unit = bar_width(&rt) / rt.presented(&clip).unwrap().0[2];
        at(&mut rt, &clip, (0.98, 0.5), (unit * 2., 0.), false);
        let before = rt.state.project().clone();
        assert_eq!(before.patterns[0].length, Time::bars(3) + offset);
        at(
            &mut rt,
            &lane,
            ((bar as f32 + 0.01) / 32., 0.5),
            (0., 0.),
            false,
        );
        if bar == 12 {
            let placed = rt
                .state
                .project()
                .active_placement(oscillator, Time::bars(12))
                .unwrap();
            assert_eq!(placed.start, Time::bars(12));
            assert_eq!(placed.duration, Time::ONE);
            click(&mut rt, "undo");
        } else if bar == 4 {
            let placed = rt
                .state
                .project()
                .active_placement(oscillator, Time::bars(4))
                .unwrap();
            assert_eq!(placed.start, Time::bars(4));
            assert_eq!(placed.end(), Time::bars(7) + offset);
            let name = format!("clip-{}", placed.id);
            // The chosen range fits even when one grid step from its
            // clipped left boundary would overflow the time representation.
            for (start, width) in [(7.05, 0.95), (8., -0.95)] {
                at(&mut rt, &lane, (start / 32., 0.5), (width / 32., 0.), false);
                assert!(rt.find("menu").is_some(), "{:?}", rt.state.notice);
                key_event_escape(&mut rt);
            }
            let unit = bar_width(&rt) / rt.presented(&name).unwrap().0[2];
            let after = rt.state.project().clone();
            for x in [0.98, 0.02] {
                at(&mut rt, &name, (x, 0.5), (unit * 0.25, 0.), false);
                assert!(rt.state.notice.is_some());
                assert_eq!(rt.state.project(), &after);
                click(&mut rt, "dismiss-notice");
            }
            click(&mut rt, "undo");
        } else {
            assert!(rt.state.notice.is_some());
        }
        assert_eq!(rt.state.project(), &before);
    }
}

#[test]
fn overdragging_either_grip_clamps_before_a_large_fraction_can_overflow() {
    use diva_domain::{Node, NodeKind, Pattern, Placement};
    let duration = Time::new(6_000_000_000_000_000_001, 4_000_000_000_000_000_000);
    for left in [true, false] {
        let mut p = Project::new("Hard limits");
        let osc = Node::new(NodeKind::Oscillator, "Grid", 0., 12.);
        let pattern = Pattern::new("Shared", duration);
        let start = if left {
            Time::ZERO
        } else {
            Time::bars(2) - duration
        };
        let slice = Placement::new(osc.id, &pattern, start);
        let clip = format!("clip-{}", slice.id);
        p.placements.push(slice);
        p.patterns.push(pattern);
        p.nodes.push(osc);
        let mut rt = project_window(p);
        let unit = bar_width(&rt) / rt.presented(&clip).unwrap().0[2];
        let (x, bars) = if left { (0.02, 4.) } else { (0.98, -4.) };
        at(&mut rt, &clip, (x, 0.5), (unit * bars, 0.), false);
        let changed = &rt.state.project().placements[0];
        assert_eq!(changed.duration, Time::new(1, 4), "left {left}");
        assert_eq!(
            changed.start,
            if left {
                duration - Time::new(1, 4)
            } else {
                start
            }
        );
        assert_eq!(rt.state.project().patterns[0].length, duration);
    }
}

#[test]
fn extending_the_start_after_the_end_needs_only_the_requested_fraction() {
    use diva_domain::{Node, NodeKind, Pattern, Placement};
    let mut p = Project::new("Fine offset");
    let osc = Node::new(NodeKind::Oscillator, "Grid", 0., 12.);
    let pattern = Pattern::new("Shared", Time::bars(2));
    let fine = Time::new(1, 2_000_000_000_000_000_001);
    let mut slice = Placement::new(osc.id, &pattern, Time::new(3, 4));
    let clip = format!("clip-{}", slice.id);
    slice.duration = Time::ONE;
    slice.rate = Time::new(1, 2);
    slice.offset = Time::ONE + fine;
    p.placements.push(slice);
    p.patterns.push(pattern);
    p.nodes.push(osc);
    let mut rt = project_window(p);
    for (x, bars) in [(0.98, 1.), (0.02, -0.5)] {
        let unit = bar_width(&rt) / rt.presented(&clip).unwrap().0[2];
        at(&mut rt, &clip, (x, 0.5), (unit * bars, 0.), false);
        assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
    }
    let final_slice = &rt.state.project().placements[0];
    assert_eq!(final_slice.start, Time::new(1, 4));
    assert_eq!(final_slice.duration, Time::new(5, 2));
    assert_eq!(final_slice.offset, Time::new(3, 4) + fine);
    assert_eq!(rt.state.project().patterns[0].length, Time::bars(2) + fine);
}

// A restored recording in a saved project may already have the exact
// binary-tempo fraction of a ten-millisecond offset at 123.45 BPM.
fn saved_fractional_loop(bar: i64) -> Runtime<Workspace> {
    let mut project = Project::new("Restored audio");
    project.bpm = 123.45;
    let offset = Time::new(8_687_021_468_732_621, 1_688_849_860_263_936_000);
    project.loop_range = diva_domain::LoopRange {
        enabled: true,
        start: Time::bars(bar) - offset,
        end: Time::bars(bar + 1),
    };
    project.validate().unwrap();
    project_window(project)
}

#[test]
fn saved_fractional_loop_can_display_and_restore_the_exact_start() {
    let mut rt = saved_fractional_loop(5);
    let initial = rt.state.session.snapshot();
    click(&mut rt, "loop-start");
    assert_eq!(rt.state.input.text, "5.994856");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.session.snapshot(), initial);
    let bar = bar_width(&rt);
    drag(&mut rt, "loop-right", bar, 0., false);
    assert_eq!(rt.state.project().loop_range.end, Time::bars(7));
    assert_eq!(
        rt.state.project().loop_range.start,
        initial.loop_range.start
    );
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), initial);
}

#[test]
fn saved_fractional_loop_does_not_compute_an_unused_far_limit() {
    let mut rt = saved_fractional_loop(1);
    let bar = bar_width(&rt);
    let initial = rt.state.session.snapshot();
    drag(&mut rt, "brace", bar, 0., false);
    let moved = rt.state.project().loop_range;
    assert_eq!(moved.start - initial.loop_range.start, Time::ONE);
    assert_eq!(moved.end, Time::bars(3));
    click(&mut rt, "undo");
    drag(&mut rt, "brace", -4. * bar, 0., false);
    let first = rt.state.project().loop_range;
    assert_eq!(first.start, Time::ZERO);
    assert_eq!(first.end, initial.loop_range.end - initial.loop_range.start);
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), initial);
}

#[test]
fn saved_fractional_loop_clamps_the_left_grip_before_adding_the_drag() {
    let mut rt = saved_fractional_loop(1);
    let bar = bar_width(&rt);
    drag(&mut rt, "loop-left", 5. * bar, 0., false);
    let range = rt.state.project().loop_range;
    assert_eq!((range.start, range.end), (Time::new(7, 4), Time::bars(2)));
}

#[test]
fn saved_fractional_loop_impossible_moves_leave_history_and_preview_unchanged() {
    let mut rt = saved_fractional_loop(1);
    let bar = bar_width(&rt);
    let initial = rt.state.session.snapshot();
    let revision = rt.state.session.revision();
    drag(&mut rt, "brace", 6. * bar, 0., true);
    assert!(rt.state.notice.is_none());
    assert_eq!(rt.state.project(), initial.as_ref());
    drag(&mut rt, "brace", 6. * bar, 0., false);
    assert!(rt.state.notice.is_some());
    assert_eq!(rt.state.project(), initial.as_ref());
    assert_eq!(rt.state.session.revision(), revision);
}
