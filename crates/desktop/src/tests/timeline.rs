use super::catalog::arrangement;
use super::*;
use diva_domain::{Param, Target, Time};
use rune::{Key, Mods};

#[test]
fn full_and_folded_rulers_scrub_sixteenths_and_cancel_to_the_original_position() {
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
    assert_eq!(rt.state.transport.cursor, Time::new(33, 16));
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
