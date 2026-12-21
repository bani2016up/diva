use super::*;
use crate::transport::{TapTempo, parse_position, position, pulses};
use diva_domain::{Meter, Rhythm, Time};
use rune::{Key, Mods};

const COMMON: Meter = Meter {
    beats: 4,
    denominator: 4,
};
const ODD: Meter = Meter {
    beats: 7,
    denominator: 8,
};

#[test]
fn the_counter_maps_one_based_sixteenths_in_each_meter() {
    for (meter, label, time) in [
        (COMMON, "009.03.01", Time::new(17, 2)),
        (COMMON, "009.01.02", Time::new(129, 16)),
        (ODD, "003.07.02", Time::new(41, 14)),
        (ODD, "001.01.01", Time::ZERO),
    ] {
        assert_eq!(parse_position(label, meter, Time::bars(32)), Some(time));
        assert_eq!(position(time, meter), label);
    }
    assert_eq!(
        parse_position("105", COMMON, Time::bars(145)),
        Some(Time::bars(104))
    );
    for invalid in [
        "",
        "0",
        "0.1.1",
        "1.5",
        "9.2.5",
        "1.-2",
        "4.1.2.1",
        "3..2",
        "33",
        "99999999999999999999999",
    ] {
        assert_eq!(
            parse_position(invalid, COMMON, Time::bars(32)),
            None,
            "{invalid}"
        );
    }
    assert_eq!(parse_position("7.7.3", ODD, Time::bars(32)), None);
    assert_eq!(pulses(COMMON, Rhythm::Auto), 4);
    assert_eq!(pulses(COMMON, Rhythm::Eighths), 8);
    assert_eq!(pulses(ODD, Rhythm::Auto), 7);
    assert_eq!(pulses(ODD, Rhythm::Sixteenths), 14);
}

#[test]
fn tap_uses_only_the_latest_eight_quarters_and_resets_after_a_pause() {
    let mut taps = TapTempo::default();
    assert_eq!(taps.push(10.), None);
    assert_eq!(taps.push(11.), Some(60.));
    for n in 1..=6 {
        taps.push(11. + n as f64 / 2.);
    }
    assert_eq!(taps.push(14.5), Some(120.));
    assert_eq!(taps.push(16.5), None);
    assert_eq!(taps.push(16.6), Some(240.));
    assert_eq!(taps.push(19.), None);
    assert_eq!(taps.push(20.8), Some(40.));
}

pub(super) fn set_field(rt: &mut Runtime<Workspace>, id: &str, text: &str, finish: Key) {
    click(rt, id);
    key(rt, Key::Text(text.into()), Mods::NONE);
    key(rt, finish, Mods::NONE);
}

#[test]
fn seek_follow_and_home_stay_out_of_project_history() {
    let mut rt = run_workspace();
    assert!(rt.state.transport.follow);
    set_field(&mut rt, "position", "9.3.1", Key::Enter);
    assert_eq!(rt.state.transport.cursor, Time::new(17, 2));
    set_field(&mut rt, "position", "2", Key::Escape);
    assert_eq!(rt.state.transport.cursor, Time::new(17, 2));
    set_field(&mut rt, "position", "abc", Key::Enter);
    assert_eq!(rt.state.transport.cursor, Time::new(17, 2));
    assert!(rt.find("notice").is_some());
    click(&mut rt, "dismiss-notice");
    click(&mut rt, "follow");
    assert!(!rt.state.transport.follow);
    key(&mut rt, Key::Home, Mods::NONE);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    click(&mut rt, "toggle-timeline");
    assert!(rt.find("position").is_some());
    assert!(rt.find("follow").is_some());
}

fn undo(rt: &mut Runtime<Workspace>, redo: bool) {
    key(
        rt,
        Key::Command('z'),
        Mods {
            cmd: true,
            shift: redo,
            ..Mods::NONE
        },
    );
}

#[test]
fn tempo_meter_scale_and_metronome_share_one_undo_history() {
    let mut rt = run_workspace();
    set_field(&mut rt, "bpm", "132.5", Key::Enter);
    assert_eq!(rt.state.project().bpm, 132.5);
    assert!(rt.find("dirty").is_some());
    click(&mut rt, "meter");
    click(&mut rt, "meter-7-8");
    assert_eq!(rt.state.project().meter, ODD);
    click(&mut rt, "metronome");
    click(&mut rt, "rhythm");
    click(&mut rt, "rhythm-Sixteenths");
    assert_eq!(rt.state.project().metronome.rhythm, Rhythm::Sixteenths);
    assert!(rt.state.project().metronome.enabled);
    click(&mut rt, "scale");
    click(&mut rt, "root-note");
    click(&mut rt, "root-1");
    click(&mut rt, "mode");
    click(&mut rt, "mode-Dorian");
    assert!(rt.state.project().scale.enabled);
    assert_eq!(rt.state.project().scale.root, 1);
    assert_eq!(rt.state.project().scale.mode, diva_domain::Mode::Dorian);
    click(&mut rt, "undo");
    assert_eq!(rt.state.project().scale.mode, diva_domain::Mode::Minor);
    click(&mut rt, "redo");
    for _ in 0..7 {
        undo(&mut rt, false);
    }
    assert_eq!(rt.state.project().meter, COMMON);
    assert_eq!(rt.state.project().bpm, 124.);
    assert!(rt.find("dirty").is_none());
    undo(&mut rt, true);
    assert_eq!(rt.state.project().bpm, 132.5);
}

#[test]
fn text_undo_and_invalid_edits_leave_history_alone() {
    let mut rt = run_workspace();
    set_field(&mut rt, "bpm", "143", Key::Enter);
    click(&mut rt, "bpm");
    key(&mut rt, Key::Text("140".into()), Mods::NONE);
    undo(&mut rt, false);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.state.project().bpm, 143.);
    undo(&mut rt, false);
    set_field(&mut rt, "bpm", "4e50", Key::Enter);
    assert!(rt.find("notice").is_some());
    undo(&mut rt, true);
    assert_eq!(rt.state.project().bpm, 143.);
}

#[test]
fn loop_fields_accept_fractions_and_enabling_the_range_seeks_into_it() {
    let mut rt = run_workspace();
    set_field(&mut rt, "loop-start", "9.5", Key::Enter);
    set_field(&mut rt, "loop-length", "4", Key::Enter);
    key(&mut rt, Key::Text("l".into()), Mods::NONE);
    assert_eq!(
        rt.state.project().loop_range,
        diva_domain::LoopRange {
            enabled: true,
            start: Time::new(17, 2),
            end: Time::new(25, 2)
        }
    );
    assert_eq!(rt.state.transport.cursor, Time::new(17, 2));
    click(&mut rt, "loop");
    assert!(!rt.state.project().loop_range.enabled);
    key(
        &mut rt,
        Key::Command('l'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert_eq!(rt.state.project().loop_range.end, Time::bars(32));
    assert_eq!(rt.state.project().loop_range.start, Time::ZERO);
    assert!(rt.state.project().loop_range.enabled);
    undo(&mut rt, false);
    assert!(!rt.state.project().loop_range.enabled);
    assert_eq!(rt.state.project().loop_range.start, Time::new(17, 2));
}

#[test]
fn repeated_taps_commit_the_measured_bpm() {
    let mut rt = run_workspace();
    click(&mut rt, "tap");
    rt.frame(0.5);
    click(&mut rt, "tap");
    assert_eq!(rt.state.project().bpm, 120.);
}

#[test]
fn compact_transport_keeps_every_control_reachable() {
    let mut rt = application().headless_runtime(
        (960., 520.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    let mut right = 0.;
    for id in [
        "tap",
        "bpm",
        "meter",
        "metronome",
        "rhythm",
        "scale",
        "scale-options",
        "home",
        "position",
        "follow",
        "loop",
        "loop-start",
        "loop-length",
        "selection-loop",
    ] {
        let [x, _, w, _] = rt.presented(id).unwrap_or_else(|| panic!("missing {id}")).0;
        assert!(
            x >= right && x + w <= 960.,
            "{id} overlaps near {x} after {right} or ends at {}",
            x + w
        );
        right = x + w;
    }
}

#[test]
fn an_explicit_seek_outside_the_loop_survives_tempo_edits_and_undo() {
    let mut rt = run_workspace();
    set_field(&mut rt, "loop-start", "9", Key::Enter);
    click(&mut rt, "loop");
    key(&mut rt, Key::Home, Mods::NONE);
    set_field(&mut rt, "bpm", "131", Key::Enter);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    undo(&mut rt, false);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
}

#[test]
fn a_long_song_does_not_overflow_when_typing_a_loop_start() {
    let mut project = Project::new("Long song");
    project.length = Time::bars(i64::MAX);
    let mut rt = project_window(project);
    set_field(&mut rt, "loop-start", "4", Key::Enter);
    assert_eq!(rt.state.project().loop_range.start, Time::bars(3));
}

#[test]
fn compact_scale_uses_submenus_for_root_and_mode() {
    let mut rt = application().headless_runtime(
        (960., 520.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    click(&mut rt, "scale-options");
    click(&mut rt, "root-note");
    click(&mut rt, "root-1");
    assert_eq!(rt.state.project().scale.root, 1);
}

#[test]
fn disabled_subframe_loop_is_editable_but_enabling_does_not_commit_a_zero_frame_interval() {
    let mut rt = run_workspace();
    click(&mut rt, "play");
    set_field(&mut rt, "loop-length", "0.000001", Key::Enter);
    let bounds = rt.state.project().loop_range;
    assert!(!bounds.enabled);
    assert_eq!(bounds.end, Time::new(1, 1_000_000));
    let revision = rt.state.session.revision();
    click(&mut rt, "loop");
    assert_eq!(rt.state.project().loop_range, bounds);
    assert_eq!(rt.state.session.revision(), revision);
    assert!(rt.state.status.playing);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|text| text.contains("sample frames"))
    );
}

#[test]
fn rounded_absolute_loop_boundaries_govern_active_tempo_meter_and_length_edits() {
    let mut rt = run_workspace();
    set_field(&mut rt, "loop-length", "0.000006", Key::Enter);
    click(&mut rt, "loop");
    assert!(rt.state.project().loop_range.enabled);
    let before = rt.state.project().clone();
    set_field(&mut rt, "bpm", "240", Key::Enter);
    assert_eq!(rt.state.project(), &before);
    click(&mut rt, "meter");
    click(&mut rt, "meter-3-4");
    assert_eq!(rt.state.project(), &before);
    set_field(&mut rt, "loop-start", "1.000006", Key::Enter);
    assert_eq!(rt.state.project(), &before);
    set_field(&mut rt, "loop-start", "1.000003", Key::Enter);
    set_field(&mut rt, "loop-length", "0.000003", Key::Enter);
    let range = rt.state.project().loop_range;
    assert_eq!(range.start, Time::new(3, 1_000_000));
    assert_eq!(range.end, Time::new(6, 1_000_000));
}

#[test]
fn a_loaded_loop_can_be_repaired_and_history_never_plays_an_invalid_revision() {
    let mut p = Project::new("Incompatible clock");
    p.loop_range.enabled = true;
    p.loop_range.end = Time::new(1, 1_000_000);
    let mut rt = project_window(p);
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|text| text.contains("sample frames"))
    );
    click(&mut rt, "loop");
    assert!(!rt.state.project().loop_range.enabled);
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
    click(&mut rt, "undo");
    assert!(rt.state.project().loop_range.enabled);
    assert!(!rt.state.status.playing);
    click(&mut rt, "redo");
    click(&mut rt, "loop");
    assert!(!rt.state.project().loop_range.enabled);
    set_field(&mut rt, "loop-length", "1", Key::Enter);
    click(&mut rt, "loop");
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
}

mod preflight;
