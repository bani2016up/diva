use super::*;

fn dense_phrase(root: &std::path::Path) -> (Project, Id, Id, PatchPaths) {
    let (mut p, osc, inst) = reference();
    let patches = PatchPaths::from([(inst, collected(&mut p, inst, root))]);
    let pattern = &mut p.patterns[0];
    pattern.length = Time::bars(8);
    p.length = pattern.length;
    p.loop_range.end = p.length;
    p.placements.truncate(1);
    p.placements[0].duration = pattern.length;
    pattern.notes.truncate(1);
    for i in 1..128 {
        for pitch in 64..72 {
            pattern
                .notes
                .push(Note::new(pitch, Time::new(i, 16), Time::new(1, 32), 60));
        }
    }
    (p, osc, inst, patches)
}

#[test]
fn phrase_editing_during_native_playback_keeps_the_held_note_and_releases_audition() {
    let root = tempdir().unwrap();
    let (p, osc, inst, patches) = dense_phrase(root.path());
    let pid = p.patterns[0].id;
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    let mut session = Session::new(p).unwrap();
    ui.update(session.project(), &patches).unwrap();
    ui.action(Action::Analysis(Analysis::All));
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 128];
    no_heap(|| audio.render(&mut out));
    let mut times = Vec::new();
    for i in 1..=16 {
        let now = std::time::Instant::now();
        let mut chord = session.project().patterns[0].notes[1..9].to_vec();
        for n in &mut chord {
            n.velocity = 60 + i;
        }
        session.execute(Command::EditNotes(pid, chord)).unwrap();
        assert_eq!(ui.update(session.project(), &patches).unwrap(), Edit::Score);
        times.push(now.elapsed());
        if i == 4 {
            ui.action(Action::Audition(osc, 50, 80));
        }
        if i == 9 {
            ui.action(Action::Release);
        }
        no_heap(|| audio.render(&mut out));
        ui.poll(&mut status);
        assert!(status.playing);
        assert!(out.iter().any(|frame| frame[0].abs() > 0.01));
        assert!(status.midi[&osc].iter().any(|g| g.pitch == 60));
        assert_eq!(status.position, f64::from(i + 1) * 128. / 96000.);
        if matches!(i, 1 | 6) {
            assert_eq!(status.voices[&inst], if i == 6 { 2 } else { 1 }, "edit {i}");
        }
    }
    times.sort();
    eprintln!(
        "1017 notes, 16 chord edits, command through live update median {:?}, max {:?}",
        times[8], times[15]
    );
    // Give the native release envelope time to finish before the first chord arrives.
    for _ in 0..27 {
        no_heap(|| audio.render(&mut out));
    }
    ui.poll(&mut status);
    assert_eq!(status.voices[&inst], 1);
    for _ in 0..5 {
        no_heap(|| audio.render(&mut out));
    }
    ui.poll(&mut status);
    assert_eq!(status.midi[&osc].len(), 9);
    assert!(!status.midi[&osc].iter().any(|g| g.pitch == 50));
    assert!(
        status.midi[&osc]
            .iter()
            .filter(|g| g.pitch >= 64)
            .all(|g| g.velocity == 76)
    );
    assert_eq!(status.voices[&inst], 9);
    ui.action(Action::Seek(Time::new(127, 16)));
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(status.midi[&osc].len(), 8);
    ui.action(Action::Stop);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.midi[&osc].is_empty());
    assert_eq!(out, [[0.; 2]; 128]);
}

#[test]
fn phrase_editing_concurrent_render_matches_the_final_score_sample_by_sample() {
    use std::{sync::mpsc::sync_channel, time::Instant};

    const BLOCK: usize = 128;
    const EDITS: usize = 16;
    const STEP: usize = 6_000; // One sixteenth at 120 BPM and 48 kHz.
    const FRAMES: usize = EDITS * STEP + 2_048;
    let root = tempdir().unwrap();
    let (mut project, osc, _, paths) = dense_phrase(root.path());
    project.patterns[0].notes[0].duration = Time::bars(2);
    let mut session = Session::new(project).unwrap();
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(session.project(), &paths).unwrap();
    ui.action(Action::Play);
    let live = std::thread::scope(|scope| {
        let (start, ready) = sync_channel(0);
        let (published, wait) = sync_channel(0);
        let renderer = scope.spawn(move || {
            let mut out = vec![[[0.; 2]; BLOCK]; FRAMES / BLOCK];
            let mut times = Vec::with_capacity(FRAMES / BLOCK);
            let mut render = |blocks: &mut [[[f32; 2]; BLOCK]]| {
                for block in blocks {
                    let before = Instant::now();
                    no_heap(|| audio.render(block));
                    times.push(before.elapsed().as_nanos());
                }
            };
            render(&mut out[..1]);
            let mut cursor = 1;
            for step in 1..=EDITS {
                // Render alongside the controller. Only the block containing the next
                // attack must wait for publication, regardless of thread scheduling.
                start.send(()).unwrap();
                let boundary = step * STEP / BLOCK;
                render(&mut out[cursor..boundary]);
                wait.recv().unwrap();
                cursor = boundary + 1;
                render(&mut out[boundary..cursor]);
            }
            render(&mut out[cursor..]);
            times.sort_unstable();
            let over = times.iter().filter(|ns| **ns * 48_000 > BLOCK as u128 * 1_000_000_000).count();
            eprintln!("Concurrent phrase editing, {} callbacks of {BLOCK} frames, median {} ns, max {} ns, over block duration {over}", times.len(), times[times.len()/2], times.last().unwrap());
            out
        });
        for i in 0..EDITS {
            ready.recv().unwrap();
            let pattern = &session.project().patterns[0];
            let begin = 1 + i * 8;
            let mut chord = pattern.notes[begin..begin + 8].to_vec();
            for note in &mut chord {
                note.velocity = 80 + i as u8;
            }
            session
                .execute(Command::EditNotes(pattern.id, chord))
                .unwrap();
            assert_eq!(ui.update(session.project(), &paths).unwrap(), Edit::Score);
            published.send(()).unwrap();
        }
        renderer.join().unwrap()
    });

    let mut offline = crate::Offline::new(
        session.project(),
        &paths,
        48_000,
        Time::ZERO,
        Time::new(FRAMES as i64, 96_000),
        0.,
    )
    .unwrap();
    let mut expected = [[0.; 2]; BLOCK];
    for (i, block) in live.iter().enumerate() {
        assert_eq!(offline.read(&mut expected).unwrap(), BLOCK);
        assert!(block.iter().any(|frame| frame[0].abs() > 0.01));
        for (j, (actual, reference)) in block.iter().zip(expected).enumerate() {
            assert_eq!(*actual, reference, "stereo frame {}", i * BLOCK + j);
        }
    }
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    assert!(status.playing && status.error.is_none());
    assert_eq!(status.position, FRAMES as f64 / 96_000.);
    assert_eq!(status.midi[&osc].len(), 9);
}
