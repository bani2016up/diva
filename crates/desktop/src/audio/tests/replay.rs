use super::*;
use crate::tests::key;
use rune::{Key, Mods, Runtime};

fn marked_workspace() -> (Runtime<Workspace>, Time) {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    let [x, y, w, h] = rt.presented("ruler").unwrap().0;
    let start = Time::new(17, 2);
    let x = x + w * (start.as_f64() / rt.state.project().length.as_f64()) as f32;
    rt.pointer_down(x, y + h * 0.75);
    rt.pointer_up(x, y + h * 0.75);
    rt.frame(0.);
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Seek(t)] if *t == start));
    (rt, start)
}

fn publish(rt: &mut Runtime<Workspace>, position: f64, playing: bool) {
    let mail = &rt.state.audio.as_ref().unwrap().mail;
    let mut mail = mail.lock().unwrap();
    let generation = mail.generation;
    mail.publish(
        generation,
        AudioStatus {
            position,
            playing,
            ..Default::default()
        },
    );
    drop(mail);
    rt.update(|s, tx| {
        assert!(s.read_audio());
        tx.instant()
    });
    rt.frame(0.);
}

#[test]
fn restarting_fits_one_free_mailbox_slot_when_no_progress_frame_has_arrived() {
    let (mut rt, start) = marked_workspace();
    click(&mut rt, "play");
    click(&mut rt, "pause");
    pending(&rt.state);
    // The device can already have played audio while the UI still shows the marker.
    for _ in 0..63 {
        rt.state.send_audio(Request::Release);
    }
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(rt.state.status.playing);
    assert_eq!(rt.state.transport.cursor, start);
    let commands = pending(&rt.state);
    assert_eq!(commands.len(), 64);
    assert!(matches!(commands.last(), Some(Request::PlayFrom(t)) if *t == start));
}

#[test]
fn replay_after_device_progress_or_natural_end_reuses_the_clicked_start() {
    let (mut rt, start) = marked_workspace();
    click(&mut rt, "play");
    pending(&rt.state);
    let length = rt.state.project().length.as_f64();
    for at in [8.625, 9.75, length] {
        let playing = at < length;
        publish(&mut rt, at, playing);
        assert_eq!(rt.state.transport.cursor.as_f64(), at);
        if playing {
            key(&mut rt, Key::Text(" ".into()), Mods::NONE);
            assert!(matches!(pending(&rt.state).as_slice(), [Request::Pause]));
        }
        let mail = rt.state.audio.as_ref().unwrap().mail.clone();
        let old = mail.lock().unwrap().generation;
        click(&mut rt, "play");
        assert!(matches!(pending(&rt.state).as_slice(), [Request::PlayFrom(t)] if *t == start));
        mail.lock().unwrap().publish(old, AudioStatus::default());
        assert!(!rt.state.read_audio());
        assert!(rt.state.status.playing);
        assert_eq!(rt.state.transport.cursor, start);
    }
    assert!(!rt.state.session.is_dirty());
    assert!(!rt.state.session.can_undo());
}

#[test]
fn shift_space_resumes_the_exact_device_position_without_replacing_the_start() {
    let (mut rt, start) = marked_workspace();
    click(&mut rt, "play");
    publish(&mut rt, 9.75, true);
    click(&mut rt, "pause");
    pending(&rt.state);
    key(&mut rt, Key::Text(" ".into()), Mods::SHIFT);
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Play]));
    assert_eq!(rt.state.transport.cursor, Time::new(39, 4));
    click(&mut rt, "pause");
    click(&mut rt, "play");
    assert_eq!(rt.state.transport.cursor, start);
}
