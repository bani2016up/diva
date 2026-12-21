use super::*;
use diva_domain::{Command, Time};
use diva_engine::AudioStatus;
use rune::{Key, Mods};

#[test]
fn play_pause_stop_and_space_keep_the_selection_and_project_clean() {
    let mut rt = run_workspace();
    rt.state.seek(Time::new(17, 2));
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
    assert!(rt.find("pause").is_some());
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(!rt.state.status.playing);
    assert_eq!(rt.state.transport.cursor, Time::new(17, 2));
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(rt.state.status.playing);
    click(&mut rt, "stop");
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    assert!(!rt.state.status.playing);
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn space_inside_a_focused_field_never_starts_playback() {
    let mut rt = run_workspace();
    click(&mut rt, "bpm");
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(!rt.state.status.playing);
    key(&mut rt, Key::Escape, Mods::NONE);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(rt.state.status.playing);
}

#[test]
fn metronome_marks_first_pulse_and_highlights_subdivisions() {
    let mut rt = run_workspace();
    if !rt.state.project().metronome.enabled {
        click(&mut rt, "metronome");
    }
    assert!(rt.find("pulse-lit-0").is_none());
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(rt.find("pulse-lit-0").is_some());
    rt.update(|s, tx| {
        s.seek(Time::new(3, 4));
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.find("pulse-lit-3").is_some());
    click(&mut rt, "rhythm");
    click(&mut rt, "rhythm-Eighths");
    assert!(rt.find("pulse-lit-6").is_some());
    click(&mut rt, "metronome");
    assert!(rt.find("pulse-lit-6").is_none());
}

#[test]
fn play_corrects_song_end_and_out_of_loop_positions() {
    let mut rt = run_workspace();
    rt.state.seek(rt.state.project().length);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    let loop_range = diva_domain::LoopRange {
        enabled: true,
        start: Time::ONE,
        end: Time::bars(3),
    };
    assert!(rt.state.apply(Command::SetLoop(loop_range)));
    rt.state.seek(loop_range.end);
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert_eq!(rt.state.transport.cursor, loop_range.start);
    assert!(rt.state.status.playing);
}

#[test]
fn seek_immediately_clears_sounding_gates_but_keeps_clip() {
    let mut s = Workspace::default();
    s.status = AudioStatus {
        playing: true,
        ..Default::default()
    };
    s.status.master.clip = [true, false];
    s.status.voices.insert(Id::new(), 1);
    s.status.midi.insert(Id::new(), vec![]);
    s.seek(Time::ONE);
    assert!(s.status.midi.is_empty() && s.status.voices.is_empty());
    assert_eq!(s.status.master.clip, [true, false]);
    assert!(s.status.playing);
}
