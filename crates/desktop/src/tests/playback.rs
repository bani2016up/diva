use super::*;
use diva_domain::{Command, Time};
use rune::{Key, Mods};

mod marker;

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
    s.status.playing = true;
    s.status.master.clip = [true, false];
    s.status.voices.insert(Id::new(), 1);
    s.status.midi.insert(Id::new(), vec![]);
    s.seek(Time::ONE);
    assert!(s.status.midi.is_empty() && s.status.voices.is_empty());
    assert_eq!(s.status.master.clip, [true, false]);
    assert!(s.status.playing);
}

#[test]
fn selection_during_playback_never_steals_the_edit_source_and_edit_pauses_on_another_slice() {
    let (mut rt, id, verse, a, b) = super::catalog::arrangement();
    rt.update(|s, tx| {
        s.seek(Time::bars(7));
        tx.instant()
    });
    rt.frame(0.);
    let bridge = rt.state.roll(id).placement.unwrap();
    click(&mut rt, "play");
    click(&mut rt, &format!("clip-{verse}"));
    assert_eq!(rt.state.selected, [verse]);
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    assert_eq!(rt.state.roll(id).page, 3);
    assert!(rt.find(&format!("current-{bridge}")).is_some());
    click(&mut rt, "edit-pattern");
    assert!(!rt.state.status.playing);
    assert_eq!(rt.state.roll(id).pattern, Some(a));
    assert_eq!(rt.state.transport.cursor, Time::bars(7));
}

#[test]
fn follow_switch_resynchronizes_an_edit_page_only_during_playback() {
    let (mut rt, id, _, a, b) = super::catalog::arrangement();
    click(&mut rt, "play");
    click(&mut rt, "follow");
    rt.update(|s, tx| {
        s.seek(Time::bars(7));
        tx.instant()
    });
    rt.frame(0.);
    assert_eq!(rt.state.roll(id).pattern, Some(a));
    assert!(rt.find(&format!("page-cursor-{id}")).is_none());
    click(&mut rt, "follow");
    assert_eq!(rt.state.roll(id).pattern, Some(b));
    assert_eq!(rt.state.roll(id).page, 3);
    assert!(rt.find(&format!("page-cursor-{id}")).is_some());
}

#[test]
fn full_chord_gates_light_keys_and_notes_then_clear_on_rest_gap_or_mute() {
    use diva_domain::{Note, Param};
    use diva_engine::MidiGate;
    let chord = [60, 64, 67].map(|p| Note::new(p, Time::ZERO, Time::new(1, 2), 100));
    let (mut rt, id, _) = super::piano::keyboard(chord.to_vec(), 1);
    click(&mut rt, "play");
    rt.update(move |s, tx| {
        s.seek(Time::new(1, 4));
        s.status.midi.insert(
            id,
            [60, 64, 67]
                .map(|pitch| MidiGate {
                    pitch,
                    velocity: 100,
                    start: 0.,
                    end: 0.5,
                })
                .into(),
        );
        tx.instant()
    });
    rt.frame(0.);
    for note in &chord {
        assert!(rt.find(&format!("held-{id}-{}", note.pitch)).is_some());
        assert!(rt.find(&format!("sounding-{id}-{}", note.id)).is_some());
    }
    rt.update(move |s, tx| {
        s.toggle(diva_domain::Target::Node(id, Param::Mute));
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.find(&format!("muted-{id}")).is_some());
    assert!(rt.find(&format!("held-{id}-60")).is_none());
    click(&mut rt, "undo");
    rt.update(|s, tx| {
        s.seek(Time::new(3, 4));
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.find(&format!("rest-{id}")).is_some());
    rt.update(|s, tx| {
        s.seek(Time::bars(2));
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.find(&format!("gap-{id}")).is_some());
    assert!(rt.find(&format!("page-cursor-{id}")).is_none());
}
