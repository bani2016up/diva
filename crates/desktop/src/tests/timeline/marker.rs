use super::*;
use crate::tests::transport::set_field;
use diva_domain::Meter;

// Model an audio progress notification, not a user seek.
fn advance(rt: &mut Runtime<Workspace>, time: Time) {
    rt.update(move |s, tx| {
        s.transport.cursor = time;
        tx.instant();
    });
    rt.frame(0.);
}

fn assert_position(rt: &Runtime<Workspace>, ruler: &str, marker: &str, bars: f32) {
    let [x, y, w, h] = rt.presented(ruler).unwrap().0;
    let [left, top, width, height] = rt.presented(marker).expect(marker).0;
    let expected = x + w * bars / rt.state.project().length.as_f64() as f32;
    assert!(
        (left - expected).abs() <= 1.,
        "{marker} at {left}, expected {expected}"
    );
    assert!(left >= x && left + width <= x + w);
    assert_eq!(top, y);
    assert!(height >= h);
}

#[test]
fn a_click_near_bar_fifteen_restarts_at_the_nearest_quarter_bar() {
    let mut rt = run_workspace();
    at(&mut rt, "ruler", (14.4375 / 32., 0.7), (0., 0.), false);
    let start = Time::new(29, 2);
    assert_eq!(rt.state.playback_start(), start);
    assert_position(&rt, "ruler", "start-marker", 14.5);
    click(&mut rt, "play");
    let paused = Time::new(487, 32);
    advance(&mut rt, paused);
    click(&mut rt, "pause");
    assert_eq!(rt.state.transport.cursor, paused);
    click(&mut rt, "play");
    assert_eq!(rt.state.transport.cursor, start);
    assert!(!rt.state.session.is_dirty() && !rt.state.session.can_undo());
}

#[test]
fn both_rulers_snap_clicks_and_drag_previews_to_the_selected_fraction_of_a_bar() {
    for (beats, denominator) in [(4, 4), (7, 8)] {
        let mut project = Project::new("Marker snap");
        project.meter = Meter { beats, denominator };
        let mut rt = project_window(project);
        for ruler in ["ruler", "mini"] {
            if ruler == "mini" {
                click(&mut rt, "toggle-timeline");
            }
            // 0.37 of a bar has a different nearest point on every grid.
            for (division, eighths) in [(1, 0), (2, 4), (4, 2), (8, 3)] {
                click(&mut rt, "snap");
                click(&mut rt, &format!("snap-{division}"));
                let offset = Time::new(eighths, 8);
                at(&mut rt, ruler, (6.37 / 32., 0.7), (0., 0.), false);
                let original = Time::bars(6) + offset;
                assert_eq!(rt.state.playback_start(), original);
                let [x, y, w, h] = rt.presented(ruler).unwrap().0;
                let y = y + h * 0.7;
                rt.pointer_down(x + w * 0.25, y);
                rt.pointer_move(x + w * 14.37 / 32., y);
                rt.frame(0.);
                let target = Time::bars(14) + offset;
                assert_eq!(rt.state.transport.cursor, target);
                assert_position(&rt, ruler, "start-marker", target.as_f64() as f32);
                key_event_escape(&mut rt);
                rt.pointer_up(x + w * 14.37 / 32., y);
                rt.frame(0.);
                assert_eq!(rt.state.playback_start(), original);
                assert_eq!(rt.state.transport.cursor, original);
                at(&mut rt, ruler, (0.25, 0.7), (6.37 / 32., 0.), false);
                assert_eq!(rt.state.playback_start(), target);
            }
        }
        assert!(!rt.state.session.is_dirty() && !rt.state.session.can_undo());
    }
}

#[test]
fn grid_changes_leave_exact_entries_and_the_clock_alone_until_an_arrow_moves_the_marker() {
    for (arrow, expected) in [(Key::Left, Time::bars(8)), (Key::Right, Time::new(17, 2))] {
        let mut rt = run_workspace();
        set_field(&mut rt, "position", "9.2.3", Key::Enter);
        let exact = Time::new(67, 8);
        assert_eq!(rt.state.playback_start(), exact);
        click(&mut rt, "play");
        advance(&mut rt, Time::new(301, 32));
        click(&mut rt, "snap");
        click(&mut rt, "snap-2");
        assert_eq!(rt.state.playback_start(), exact);
        assert_eq!(rt.state.transport.cursor, Time::new(301, 32));
        focus_timeline_control(&mut rt, "ruler");
        key(&mut rt, arrow, Mods::NONE);
        assert_eq!(rt.state.playback_start(), expected);
        assert_eq!(rt.state.transport.cursor, expected);
        assert!(rt.state.status.playing);
    }
}

#[test]
fn arrows_beyond_the_grid_leave_the_exact_start_and_paused_cursor_alone() {
    for (field, outward, inward, expected) in [
        ("32.4.4", Key::Right, Key::Left, Time::new(127, 4)),
        ("1.1.1", Key::Left, Key::Right, Time::new(1, 4)),
    ] {
        let mut rt = run_workspace();
        set_field(&mut rt, "position", field, Key::Enter);
        click(&mut rt, "play");
        let start = rt.state.playback_start();
        let paused = start + Time::new(1, 32);
        advance(&mut rt, paused);
        click(&mut rt, "pause");
        focus_timeline_control(&mut rt, "ruler");
        key(&mut rt, outward, Mods::NONE);
        assert_eq!(rt.state.playback_start(), start);
        assert_eq!(rt.state.transport.cursor, paused);
        key(&mut rt, inward, Mods::NONE);
        assert_eq!(rt.state.playback_start(), expected);
        assert_eq!(rt.state.transport.cursor, expected);
    }
}

#[test]
fn blurring_the_position_field_keeps_a_grid_point_between_sixteenths_in_seven_eight() {
    let mut project = Project::new("Odd meter");
    project.meter = Meter {
        beats: 7,
        denominator: 8,
    };
    let mut rt = project_window(project);
    at(&mut rt, "ruler", (14.25 / 32., 0.7), (0., 0.), false);
    let start = Time::new(57, 4);
    assert_eq!(rt.state.playback_start(), start);
    click(&mut rt, "position");
    click(&mut rt, "play");
    assert_eq!(rt.state.transport.cursor, start);
    assert_eq!(rt.state.playback_start(), start);
}

#[test]
fn a_one_bar_grid_has_only_one_start_position_in_a_one_bar_song() {
    let mut project = Project::new("One bar");
    project.length = Time::ONE;
    project.loop_range.end = Time::ONE;
    let mut rt = project_window(project);
    click(&mut rt, "snap");
    click(&mut rt, "snap-1");
    at(&mut rt, "ruler", (0.25, 0.7), (1., 0.), false);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    for arrow in [Key::Left, Key::Right] {
        key(&mut rt, arrow, Mods::NONE);
        assert_eq!(rt.state.transport.cursor, Time::ZERO);
    }
}

#[test]
fn full_and_folded_markers_remain_at_the_chosen_start_during_playback_and_pause() {
    let (mut rt, _, _, _, _) = arrangement();
    at(&mut rt, "ruler", (8.5 / 32., 0.7), (0., 0.), false);
    click(&mut rt, "play");
    advance(&mut rt, Time::bars(11));
    for ruler in ["ruler", "mini"] {
        if ruler == "mini" {
            click(&mut rt, "toggle-timeline");
        }
        assert_position(&rt, ruler, "start-marker", 8.5);
        assert_position(&rt, ruler, "playhead", 11.);
    }
    click(&mut rt, "pause");
    assert_position(&rt, "mini", "start-marker", 8.5);
    assert_position(&rt, "mini", "playhead", 11.);
    click(&mut rt, "play");
    assert_eq!(rt.state.transport.cursor, Time::new(17, 2));
    assert_position(&rt, "mini", "start-marker", 8.5);
    assert!(!rt.state.session.is_dirty() && !rt.state.session.can_undo());
}

#[test]
fn cancel_scrubbing_restores_the_paused_position_and_the_independent_restart_point() {
    for ruler in ["ruler", "mini"] {
        let mut rt = run_workspace();
        if ruler == "mini" {
            click(&mut rt, "toggle-timeline");
        }
        at(&mut rt, ruler, (0.25, 0.7), (0., 0.), false);
        click(&mut rt, "play");
        advance(&mut rt, Time::bars(11));
        click(&mut rt, "pause");
        at(&mut rt, ruler, (0.5, 0.6), (0.2, 0.), true);
        assert_eq!(rt.state.transport.cursor, Time::bars(11));
        click(&mut rt, "play");
        assert_eq!(rt.state.transport.cursor, Time::bars(8));
    }
}

#[test]
fn arrows_nudge_the_start_not_the_playhead_and_stop_on_the_last_grid_point() {
    for ruler in ["ruler", "mini"] {
        let mut rt = run_workspace();
        if ruler == "mini" {
            click(&mut rt, "toggle-timeline");
        }
        at(&mut rt, ruler, (0.25, 0.65), (0., 0.), false);
        advance(&mut rt, Time::bars(12));
        focus_timeline_control(&mut rt, ruler);
        key(&mut rt, Key::Right, Mods::NONE);
        assert_eq!(rt.state.transport.cursor, Time::new(33, 4));
        at(&mut rt, ruler, (0.99, 0.65), (0.1, 0.), false);
        key(&mut rt, Key::Right, Mods::NONE);
        assert_eq!(rt.state.transport.cursor, Time::new(127, 4));
        key(&mut rt, Key::Left, Mods::NONE);
        assert_eq!(rt.state.transport.cursor, Time::new(63, 2));
    }
}

#[test]
fn long_song_seeks_remain_near_the_pointer_when_grid_counts_exceed_i64() {
    let mut project = Project::new("Long song");
    project.length = Time::bars(i64::MAX);
    let mut rt = project_window(project);
    for ruler in ["ruler", "mini"] {
        if ruler == "mini" {
            click(&mut rt, "toggle-timeline");
        }
        at(&mut rt, ruler, (0.99, 0.7), (0.05, 0.), false);
        assert_eq!(rt.state.playback_start(), Time::bars(i64::MAX - 1));
        key(&mut rt, Key::Left, Mods::NONE);
        assert_eq!(rt.state.playback_start(), Time::bars(i64::MAX - 2));
        key(&mut rt, Key::Right, Mods::NONE);
        assert_eq!(rt.state.playback_start(), Time::bars(i64::MAX - 1));
        at(&mut rt, ruler, (0.5, 0.7), (0., 0.), false);
        assert_position(&rt, ruler, "start-marker", i64::MAX as f32 * 0.5);
    }
}

#[test]
fn marker_does_not_consume_clip_selection_loop_drag_or_ruler_clicks() {
    let (mut rt, _, verse, _, _) = arrangement();
    at(&mut rt, "ruler", (1. / 32., 0.6), (0., 0.), false);
    click(&mut rt, &format!("clip-{verse}"));
    assert_eq!(rt.state.selected, [verse]);
    click(&mut rt, "selection-loop");
    let bar = bar_width(&rt);
    drag(&mut rt, "brace", 4. * bar, 0., false);
    assert_eq!(rt.state.project().loop_range.start, Time::bars(4));
    assert_position(&rt, "ruler", "start-marker", 4.);
    at(&mut rt, "ruler", (5. / 32., 0.8), (0., 0.), false);
    assert_eq!(rt.state.transport.cursor, Time::bars(5));
    assert_position(&rt, "ruler", "start-marker", 5.);
    click(&mut rt, &format!("clip-{verse}"));
    assert_position(&rt, "ruler", "start-marker", 5.);
}

#[test]
fn bar_number_clicks_set_the_marker_with_and_without_a_loop_and_focus_the_ruler() {
    let mut rt = run_workspace();
    for ruler in ["ruler", "mini"] {
        if ruler == "mini" {
            click(&mut rt, "toggle-timeline");
        }
        for enabled in [false, true] {
            let range = diva_domain::LoopRange {
                enabled,
                start: Time::bars(4),
                end: Time::bars(12),
            };
            rt.state.apply(diva_domain::Command::SetLoop(range));
            rt.frame(0.);
            let [x, y, w, h] = rt.presented(ruler).unwrap().0;
            // The center of the printed 9 is seven points to the right of its tick.
            let (x, y) = (x + w * 0.25 + 7., y + h * 0.55);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.);
            assert_eq!(rt.state.project().loop_range, range);
            assert_eq!(rt.state.transport.cursor, Time::new(33, 4));
            rt.update(|_, tx| assert_eq!(tx.focused(), Some(ruler)));
            assert_position(&rt, ruler, "start-marker", 8.25);
            key(&mut rt, Key::Left, Mods::NONE);
            assert_eq!(rt.state.transport.cursor, Time::bars(8));
        }
    }
}

#[test]
fn a_light_flag_and_stem_distinguish_the_playback_start_from_the_orange_playhead() {
    for scale in [1., 2.] {
        let mut rt = run_workspace();
        rt.set_viewport((960., 520.), scale);
        rt.frame(0.);
        at(&mut rt, "ruler", (0.25, 0.6), (0., 0.), false);
        click(&mut rt, "play");
        advance(&mut rt, Time::bars(16));
        for ruler in ["ruler", "mini"] {
            if ruler == "mini" {
                click(&mut rt, "toggle-timeline");
            }
            let [x, y, w, _] = rt.presented(ruler).unwrap().0;
            let [left, top, _, _] = rt.presented("timeline").unwrap().0;
            let image = rt.capture_subtree_pixels("timeline").unwrap();
            let (width, height) = image.size();
            let pixels = image.rgba();
            let color = |x: f32, y: u32| {
                let i = (4 * (y * width + (x * scale) as u32)) as usize;
                let [r, g, b, _] = pixels[i..i + 4].try_into().unwrap();
                rune::Color::srgb_u8(r, g, b).hex()
            };
            let start = x - left + w * 0.25;
            let live = x - left + w * 0.5;
            let cap = ((y - top + 3.) * scale) as u32;
            let bottom = height - (12. * scale) as u32;
            assert_eq!(
                color(start + 2., cap),
                ui::rgb(ui::TEXT).hex(),
                "{ruler} flag"
            );
            assert_eq!(
                color(start, bottom),
                ui::rgb(ui::TEXT).hex(),
                "{ruler} stem"
            );
            assert_eq!(
                color(live, bottom),
                ui::rgb(ui::ACCENT).hex(),
                "{ruler} cursor"
            );
        }
    }
}
