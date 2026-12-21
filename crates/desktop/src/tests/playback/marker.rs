use super::*;
use crate::tests::{catalog::arrangement, transport::set_field};
use diva_domain::LoopRange;

fn space(rt: &mut Runtime<Workspace>) {
    key(rt, Key::Text(" ".into()), Mods::NONE);
}

// The audio clock advances independently of explicit navigation.
fn advance(rt: &mut Runtime<Workspace>, cursor: Time) {
    assert!(rt.state.status.playing);
    rt.update(|s, tx| {
        s.transport.cursor = cursor;
        s.status.playing = cursor < s.project().length;
        tx.instant();
    });
    rt.frame(0.);
}

#[test]
fn play_and_space_restart_at_the_last_explicit_position_after_each_pause() {
    let mut rt = run_workspace();
    set_field(&mut rt, "position", "9.3.1", Key::Enter);
    let start = Time::new(17, 2);
    let revision = rt.state.session.revision();
    click(&mut rt, "play");
    for next_bar in 10..14 {
        let paused = Time::bars(next_bar);
        advance(&mut rt, paused);
        if next_bar % 2 == 0 {
            click(&mut rt, "pause");
        } else {
            space(&mut rt);
        }
        assert_eq!(rt.state.transport.cursor, paused);
        assert!(!rt.state.status.playing);
        if next_bar % 2 == 0 {
            space(&mut rt);
        } else {
            click(&mut rt, "play");
        }
        assert_eq!(rt.state.transport.cursor, start);
        assert!(rt.state.status.playing);
    }
    assert_eq!(rt.state.session.revision(), revision);
    assert!(!rt.state.session.is_dirty());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn a_seek_during_playback_survives_the_song_end_until_stop_or_home() {
    let mut rt = run_workspace();
    space(&mut rt);
    set_field(&mut rt, "position", "4.2.3", Key::Enter);
    let start = Time::new(27, 8);
    assert_eq!(rt.state.transport.cursor, start);
    let end = rt.state.project().length;
    advance(&mut rt, end);
    assert!(!rt.state.status.playing);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, start);
    click(&mut rt, "stop");
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    rt.state.seek(start);
    key(&mut rt, Key::Home, Mods::NONE);
    advance(&mut rt, Time::ONE);
    space(&mut rt);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
}

#[test]
fn enabling_moving_and_undoing_a_loop_never_replaces_the_chosen_start() {
    let mut rt = run_workspace();
    let start = Time::new(5, 2);
    let range = LoopRange {
        enabled: true,
        start: Time::bars(5),
        end: Time::bars(8),
    };
    rt.state.seek(start);
    assert!(rt.state.apply(Command::SetLoop(range)));
    assert_eq!(rt.state.transport.cursor, range.start);
    space(&mut rt);
    advance(&mut rt, Time::bars(7));
    space(&mut rt);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, range.start);
    space(&mut rt);
    assert!(rt.state.apply(Command::SetLoop(LoopRange {
        start: Time::ONE,
        end: Time::bars(4),
        ..range
    })));
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, start);
    space(&mut rt);
    rt.state.history(false);
    rt.state.history(false);
    assert!(!rt.state.project().loop_range.enabled);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, start);
    assert!(rt.state.session.can_redo());
}

#[test]
fn restarting_follows_the_marker_only_when_follow_is_enabled() {
    let (mut rt, id, _, verse, bridge) = arrangement();
    rt.state.seek(Time::bars(7));
    space(&mut rt);
    advance(&mut rt, Time::new(15, 2));
    space(&mut rt);
    click(&mut rt, "follow");
    rt.state.piano.reveal(rt.state.session.project(), Time::ONE);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::bars(7));
    assert_eq!(rt.state.roll(id).pattern, Some(verse));
    space(&mut rt);
    click(&mut rt, "follow");
    space(&mut rt);
    assert_eq!(rt.state.roll(id).pattern, Some(bridge));
    assert_eq!(rt.state.roll(id).page, 3);
}

#[test]
fn switching_projects_replaces_the_marker_without_dirtying_the_song() {
    let mut rt = run_workspace();
    rt.state.seek(Time::bars(5));
    for start in [Time::new(17, 2), Time::ZERO] {
        rt.state.replace_project(Project::new("New song"), start);
        space(&mut rt);
        advance(&mut rt, Time::bars(10));
        space(&mut rt);
        space(&mut rt);
        assert_eq!(rt.state.transport.cursor, start);
        assert!(!rt.state.session.is_dirty());
    }
}

#[test]
fn cancelling_navigation_restores_the_original_cursor_and_start_independently() {
    let mut rt = run_workspace();
    rt.state.seek(Time::ONE);
    space(&mut rt);
    advance(&mut rt, Time::bars(5));
    space(&mut rt);
    let origin = rt.state.transport.position();
    rt.state.seek(Time::bars(9));
    rt.state.restore_position(origin);
    assert_eq!(rt.state.transport.cursor, Time::bars(5));
    assert_eq!(rt.state.playback_start(), Time::ONE);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::ONE);
}

#[test]
fn shift_space_continues_from_pause_without_overwriting_the_next_restart() {
    let mut rt = run_workspace();
    rt.state.seek(Time::ONE);
    space(&mut rt);
    let paused = Time::new(97, 32);
    advance(&mut rt, paused);
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert!(!rt.state.status.playing);
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.transport.cursor, paused);
    advance(&mut rt, Time::bars(5));
    space(&mut rt);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::ONE);
}

#[test]
fn resume_after_song_end_wraps_but_play_still_uses_the_marker() {
    let mut rt = run_workspace();
    rt.state.seek(Time::bars(2));
    space(&mut rt);
    let end = rt.state.project().length;
    advance(&mut rt, end);
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    space(&mut rt);
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::bars(2));
}

#[test]
fn a_held_space_key_does_not_toggle_playback_repeatedly() {
    let mut rt = run_workspace();
    for mods in [Mods::NONE, Mods::SHIFT] {
        key(&mut rt, Key::Text(" ".into()), mods);
        assert!(rt.state.status.playing);
        rt.physical_key_input(
            rune::PhysicalInput::Key {
                key: rune::PhysicalKeyCode::Space,
                mods,
                pressed: true,
                repeat: true,
                text: Some(" ".into()),
                consumed_mods: Default::default(),
            },
            rune::KeyEvent {
                key: Key::Text(" ".into()),
                mods,
            },
            Some(' '),
        );
        rt.frame(0.);
        assert!(rt.state.status.playing);
        space(&mut rt);
    }
}

#[test]
fn spaces_in_text_and_operating_system_shortcuts_are_left_alone() {
    let mut rt = run_workspace();
    click(&mut rt, "position");
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert!(!rt.state.status.playing);
    key(&mut rt, Key::Escape, Mods::NONE);
    for mods in [Mods::CMD, Mods::CTRL, Mods::ALT, Mods::SHIFT | Mods::CMD] {
        key(&mut rt, Key::Text(" ".into()), mods);
        assert!(!rt.state.status.playing);
    }
}

#[test]
fn blurring_an_untouched_position_during_playback_does_not_create_a_marker() {
    let mut rt = run_workspace();
    rt.state.seek(Time::ONE);
    space(&mut rt);
    advance(&mut rt, Time::bars(2));
    click(&mut rt, "position");
    advance(&mut rt, Time::bars(3));
    click(&mut rt, "pause");
    assert!(!rt.state.status.playing);
    assert_eq!(rt.state.transport.cursor, Time::bars(3));
    assert_eq!(rt.state.playback_start(), Time::ONE);
}

#[test]
fn entering_the_paused_position_explicitly_moves_the_marker_but_escape_does_not() {
    let mut rt = run_workspace();
    rt.state.seek(Time::ONE);
    space(&mut rt);
    advance(&mut rt, Time::bars(3));
    space(&mut rt);
    set_field(&mut rt, "position", "004.01.01", Key::Escape);
    assert_eq!(rt.state.playback_start(), Time::ONE);
    set_field(&mut rt, "position", "004.01.01", Key::Enter);
    assert_eq!(rt.state.playback_start(), Time::bars(3));
    space(&mut rt);
    assert_eq!(rt.state.transport.cursor, Time::bars(3));
}
