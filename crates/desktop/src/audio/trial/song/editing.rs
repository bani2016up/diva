//! Exercise the real editor, worker and virtual stereo output together.
//! The existing trial harness requires BlackHole 2ch and never uses a fallback device.

use super::*;

fn dense_roll() -> (Window, Id) {
    let (workspace, id) = phrase();
    let mut window = with_virtual_output(workspace);
    window.update(|s, tx| {
        let p = s.project();
        let pattern = &p.patterns[0];
        let mut edits = vec![
            Command::DeleteNotes(pattern.id, pattern.notes.iter().map(|n| n.id).collect()),
            Command::DeletePlacements(vec![p.placements[1].id]),
            Command::Trim(p.placements[0].id, Time::ZERO, Time::bars(8)),
        ];
        for cell in 0..128 {
            for pitch in 60..68 {
                let note = Note::new(pitch, Time::new(cell, 16), Time::new(1, 32), 75);
                edits.push(Command::AddNote(pattern.id, note));
            }
        }
        assert!(s.apply(Command::Compound(edits)));
        s.transport.follow = false;
        s.focus_node(id);
        tx.instant();
    });
    window.step_frame().unwrap();
    press(window.runtime_mut(), &format!("note-select-{id}"));
    window.step_frame().unwrap();
    let rt = window.runtime_mut();
    let [x, y, w, h] = rt.presented(&format!("roll-{id}")).unwrap().0;
    rt.pointer_down(x + w * 0.045, y + h * 0.13);
    rt.pointer_move(x + w * 0.005, y + h * 0.99);
    rt.pointer_up(x + w * 0.005, y + h * 0.99);
    window.step_frame().unwrap();
    let notes = &window.state().project().patterns[0].notes;
    assert_eq!(notes.len(), 1024);
    for note in &notes[..8] {
        assert!(
            window
                .runtime()
                .find(&format!("selected-{id}-{}", note.id))
                .is_some()
        );
    }
    (window, id)
}

#[test]
#[ignore = "uses BlackHole 2ch and Metal to measure dense phrase editing"]
fn phrase_editing_virtual_output_tracks_every_chord_drag() {
    let (mut window, id) = dense_roll();
    press(window.runtime_mut(), "play");
    await_status(&mut window, 8., |s| {
        s.status.playing && s.status.position > 0.
    });
    let start_position = window.state().status.position;
    let xruns = window.state().status.xruns;
    let device = window.state().status.device.clone().unwrap();
    callbacks(window.state());
    let mut dispatch = Vec::new();
    let mut preview = Vec::new();
    let mut release = Vec::new();
    let mut peak = f32::NEG_INFINITY;
    let [x, y, w, h] = window.runtime().presented(&format!("roll-{id}")).unwrap().0;
    for i in 0..16 {
        let from = if i % 2 == 0 { 11.5 } else { 10.5 };
        let to = 22. - from;
        let x = x + w * 0.01;
        let revision = window.state().session.revision();
        let now = Instant::now();
        window.runtime_mut().pointer_down(x, y + from * h / 12.);
        window.runtime_mut().pointer_move(x, y + to * h / 12.);
        dispatch.push(now.elapsed().as_secs_f64() * 1000.);
        window.step_frame().unwrap();
        preview.push(now.elapsed().as_secs_f64() * 1000.);
        assert!(window.state().preview.is_some());
        assert_eq!(window.state().session.revision(), revision);

        let now = Instant::now();
        window.runtime_mut().pointer_up(x, y + to * h / 12.);
        window.step_frame().unwrap();
        release.push(now.elapsed().as_secs_f64() * 1000.);
        let s = window.state();
        assert_eq!(s.session.revision(), revision + 1);
        let notes = &s.project().patterns[0].notes;
        let first = if i % 2 == 0 { 61 } else { 60 };
        assert_eq!(
            (notes[0].pitch, notes[7].pitch, notes[8].pitch),
            (first, first + 7, 60)
        );
        assert!(s.status.playing && s.status.error.is_none());
        peak = peak.max(s.status.master.peak_db[0]);
        if i == 7 {
            press(window.runtime_mut(), &format!("key-{id}-71"));
            window.step_frame().unwrap();
        }
    }
    let status = &window.state().status;
    assert!(status.position > start_position && peak.is_finite());
    let xruns = status.xruns - xruns;
    let timing = callbacks(window.state());
    let misses = timing
        .iter()
        .filter(|t| t.nanos * u64::from(device.rate) > u64::from(t.frames) * 1_000_000_000)
        .count();
    eprintln!(
        "1,024 notes, 16 drags. p50/p95/max ms. Dispatch {}, preview {}, release {}, {} callbacks {}, {misses} misses, {xruns} xruns, peak {peak:.2} dBFS",
        distribution(dispatch),
        distribution(preview),
        distribution(release),
        timing.len(),
        distribution(timing.iter().map(|t| t.nanos as f64 / 1e6).collect())
    );
    assert!(!timing.is_empty());
    press(window.runtime_mut(), "stop");
    await_status(&mut window, 3., |s| {
        !s.status.playing
            && s.status.position == 0.
            && s.status.midi.values().all(Vec::is_empty)
            && s.status.voices.values().all(|v| *v == 0)
    });
    window.finish().unwrap();
    assert_eq!((misses, xruns), (0, 0));
}
