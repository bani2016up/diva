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

fn delay_loop() -> (Runtime<Workspace>, diva_domain::Target) {
    use crate::tests::project_window;
    use diva_domain::{Effect, LoopRange, Node, NodeKind, Param, Target};
    let mut p = Project::new("Loop boundary");
    p.bpm = 124.;
    let delay = Node::new(NodeKind::Effect(Effect::Delay), "Delay", 840., 201.);
    let id = delay.id;
    let target = Target::Node(id, Param::Time);
    p.nodes.push(delay);
    p.loop_range = LoopRange {
        start: Time::ONE,
        end: Time::new(100_551, 100_000),
        enabled: true,
    };
    let mut rt = project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    rt.state.audio = Some(Bridge::default());
    (rt, target)
}

fn open_at_loop_report(rt: &mut Runtime<Workspace>, scope: &str, target: diva_domain::Target) {
    rt.frame(0.);
    click(rt, "play");
    click(rt, &format!("{scope}-timing-{}-Time", target.owner()));
    // Every 512-frame callback lands back on frame 92,903 at 48 kHz.
    publish(rt, 0.9999975694444444, true);
}

#[test]
fn tempo_sync_loop_report_selects_the_rendered_step_in_each_timing_control() {
    use crate::ui;
    use diva_domain::Division;

    for scope in ["node", "curve"] {
        let (mut rt, target) = delay_loop();
        let id = target.owner();
        rt.update(|s, tx| {
            assert!(s.apply(Command::Compound(vec![
                Command::SetDivision(target, Division::try_from([1, 4]).unwrap()),
                Command::AddCurve(target),
                Command::SetPoint(target, Time::ONE, 0.5),
            ])));
            tx.instant();
        });
        open_at_loop_report(&mut rt, scope, target);
        let cursor = rt.state.transport.cursor;
        assert!(cursor < Time::ONE);
        let elements = rt.elements();
        let checked = elements
            .iter()
            .filter(|e| e.role == "menuitem" && e.fill == ui::rgb(ui::RAISED))
            .filter_map(|e| e.key.as_deref())
            .collect::<Vec<_>>();
        assert_eq!(checked, ["division-1-2"]);
        for key in ["node", "node-timing", "curve", "curve-timing"] {
            let item = format!("{key}-{id}-Time");
            let label = elements
                .iter()
                .find(|e| e.key.as_ref() == Some(&item))
                .unwrap()
                .label
                .as_deref()
                .unwrap();
            assert!(label.contains("Sync 1/2 · 967.7419 ms"), "{label}");
        }
        click(&mut rt, "timing-free");
        let held = 120_000. / 124.;
        assert_eq!(
            rt.state.project().curve(target).unwrap().override_value,
            Some(held)
        );
        assert_eq!(rt.state.value(target), held);
        click(&mut rt, "undo");
        assert_eq!(rt.state.value(target), held);
        click(&mut rt, "pause");
        rt.update(|s, tx| {
            s.seek(cursor);
            tx.instant();
        });
        rt.frame(0.);
        assert_eq!(rt.state.value(target), 60_000. / 124.);
        click(&mut rt, &format!("{scope}-timing-{id}-Time"));
        click(&mut rt, "timing-free");
        assert_eq!(
            rt.state.project().curve(target).unwrap().override_value,
            Some(60_000. / 124.)
        );
        assert_eq!(rt.state.transport.cursor, cursor);
    }
}

fn hold_free_at_loop(jump: bool, prompt: bool) {
    let (mut rt, target) = delay_loop();
    let before = if jump {
        Time::ONE
    } else {
        Time::new(99_999, 100_000)
    };
    rt.update(|s, tx| {
        assert!(s.apply(Command::Compound(vec![
            Command::SetValue(target, 2.),
            Command::AddCurve(target),
            Command::SetPoint(target, before, 2.),
            Command::InsertPoint(target, Time::ONE, 8.),
        ])));
        tx.instant();
    });
    let original = rt.state.project().clone();
    open_at_loop_report(&mut rt, if prompt { "curve" } else { "node" }, target);
    let cursor = rt.state.transport.cursor;
    let paused = original.value(target, cursor).unwrap();
    assert!(paused < 8.);
    let labels = rt.elements();
    if prompt {
        click(&mut rt, "timing-entry");
        assert_eq!(rt.state.input.text, "8");
        click(&mut rt, "prompt-ok");
    } else {
        click(&mut rt, "timing-free");
    }
    assert_eq!(
        rt.state.project().curve(target).unwrap().override_value,
        Some(8.)
    );
    for key in ["node", "node-timing", "curve", "curve-timing"] {
        let item = format!("{key}-{}-Time", target.owner());
        let label = labels
            .iter()
            .find(|e| e.key.as_ref() == Some(&item))
            .unwrap()
            .label
            .as_deref()
            .unwrap();
        assert!(label.contains("Free · 8 ms"), "{label}");
    }
    click(&mut rt, "undo");
    assert_eq!(rt.state.project(), &original);
    assert_eq!(rt.state.value(target), 8.);
    click(&mut rt, "pause");
    assert_eq!(rt.state.transport.cursor, cursor);
    assert_eq!(rt.state.value(target), paused);
}

#[test]
fn tempo_sync_free_hold_and_prompt_follow_the_outgoing_jump_frame() {
    hold_free_at_loop(true, false);
    hold_free_at_loop(true, true);
}

#[test]
fn tempo_sync_free_hold_and_prompt_follow_the_final_ramp_frame() {
    hold_free_at_loop(false, true);
    hold_free_at_loop(false, false);
}
