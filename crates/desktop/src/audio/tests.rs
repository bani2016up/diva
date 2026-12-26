use super::*;
use crate::{
    Workspace,
    tests::{click, run_workspace},
};
use diva_domain::{Command, Project, Time};
use diva_engine::AudioStatus;

fn attached() -> Workspace {
    Workspace {
        audio: Some(Bridge::default()),
        ..Workspace::default()
    }
}

fn pending(s: &Workspace) -> Vec<Request> {
    s.audio
        .as_ref()
        .unwrap()
        .mail
        .lock()
        .unwrap()
        .take()
        .1
        .into_iter()
        .collect()
}

#[test]
fn command_commit_undo_and_redo_publish_new_project_snapshots() {
    let mut s = attached();
    let bpm = s.project().bpm;
    assert!(s.apply(Command::SetTempo(212.)));
    for expected in [212., bpm, 212.] {
        let changes = pending(&s);
        assert!(
            matches!(changes.as_slice(), [Request::Update(project, _)] if project.bpm==expected),
            "{expected}"
        );
        s.history(expected == bpm);
    }
}

#[test]
fn reference_validity_controls_audio_even_when_the_ui_is_editable() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    rt.state
        .files
        .dependencies
        .issues
        .push(diva_storage::DependencyIssue {
            asset: None,
            expected: "Lost".into(),
            version: "1".into(),
            nodes: vec![],
            reason: "Missing".into(),
        });
    rt.state.refresh_audio();
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(rt.state.notice.is_some());
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Clear]));
}

#[test]
fn opening_a_project_keeps_the_device_and_sends_a_fresh_plan_then_position() {
    let mut s = attached();
    let p = Project::new("Another");
    let id = p.id;
    s.replace_project(p, Time::ONE);
    assert!(
        matches!(pending(&s).as_slice(),[Request::Clear,Request::Update(p,_),Request::Seek(t)] if p.id==id && *t==Time::ONE)
    );
}

#[test]
fn transport_orders_reach_the_worker_and_old_playback_frames_cannot_cancel_seeks() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    click(&mut rt, "play");
    click(&mut rt, "pause");
    rt.state.seek(Time::ONE);
    rt.state.seek(Time::bars(3));
    rt.state.clear_clip();
    assert!(matches!(
        pending(&rt.state).as_slice(),
        [Request::PlayFrom(start), Request::Pause, Request::Seek(t), Request::ResetClip]
            if *start == Time::ZERO && *t == Time::bars(3)
    ));
    let audio = rt.state.audio.as_ref().unwrap();
    let frame = AudioStatus {
        playing: true,
        position: 1.75,
        ..Default::default()
    };
    let shared = audio.mail.clone();
    let generation = shared.lock().unwrap().generation;
    shared
        .lock()
        .unwrap()
        .publish(generation - 1, frame.clone());
    assert!(!rt.state.read_audio());
    assert_eq!(rt.state.transport.cursor, Time::bars(3));
    shared.lock().unwrap().publish(generation, frame);
    assert!(rt.state.read_audio());
    assert_eq!(rt.state.transport.cursor, Time::new(7, 4));
    assert!(rt.state.status.playing);
    click(&mut rt, "stop");
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Stop]));
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    assert_eq!(rt.state.transport.start_marker, Time::ZERO);
}

#[test]
fn the_mailbox_coalesces_controls_and_shuts_down_safely_on_overflow() {
    let mut s = attached();
    for tempo in 100..200 {
        s.apply(Command::SetTempo(tempo as f64));
    }
    assert!(matches!(pending(&s).as_slice(),[Request::Update(project,_)] if project.bpm==199.));
    for _ in 0..100 {
        s.send_audio(Request::Play);
    }
    let requests = pending(&s);
    assert!(requests.len() <= 64);
    assert!(matches!(requests.last(), Some(Request::Pause)));
    assert!(s.notice.is_some());
}

#[test]
fn audio_idle_repaint_suppression_and_lost_output_recovery() {
    let mut s = attached();
    let mail = s.audio.as_ref().unwrap().mail.clone();
    mail.lock().unwrap().publish(0, AudioStatus::default());
    assert!(!s.read_audio());
    mail.lock().unwrap().publish(
        0,
        AudioStatus {
            error: Some("Output unplugged".into()),
            ..Default::default()
        },
    );
    assert!(s.read_audio());
    assert_eq!(s.notice.as_deref(), Some("Output unplugged"));
    mail.lock().unwrap().publish(0, AudioStatus::default());
    assert!(s.read_audio());
    assert!(s.notice.is_none());
}

#[test]
fn live_parameter_preview_reaches_the_device_and_cancel_restores_the_original_mix() {
    use diva_domain::{Node, NodeKind, Param, Target};
    let mut p = Project::new("Live mix");
    let instrument = Node::new(NodeKind::Instrument, "Live", 370., 20.);
    let id = instrument.id;
    p.nodes.push(instrument);
    let mut rt = crate::tests::project_window(p);
    click(&mut rt, &format!("fit-node-{id}"));
    rt.state.audio = Some(Bridge::default());
    let target = Target::Node(id, Param::Pan);
    let [x, y, w, h] = rt.presented(&format!("node-{id}-Pan")).unwrap().0;
    rt.pointer_down(x + 0.5 * w, y + 0.5 * h);
    rt.pointer_move(x + w, y + 0.5 * h);
    rt.frame(0.);
    assert!(
        matches!(pending(&rt.state).as_slice(),[Request::Update(p,_)] if p.value(target,Time::ZERO)==Some(100.))
    );
    assert_eq!(
        rt.state.session.project().value(target, Time::ZERO),
        Some(0.)
    );
    rt.cancel_pointer();
    rt.frame(0.);
    assert!(
        matches!(pending(&rt.state).as_slice(),[Request::Update(p,_)] if p.value(target,Time::ZERO)==Some(0.))
    );
    assert!(!rt.state.session.can_undo());
}

#[test]
fn transport_refresh_shows_the_latest_status_without_starving_status_on_motion() {
    let mut s = attached();
    let mail = s.audio.as_ref().unwrap().mail.clone();
    s.apply(Command::SetTempo(142.));
    let before = mail.lock().unwrap().generation;
    s.apply(Command::SetTempo(143.));
    mail.lock().unwrap().publish(
        before,
        AudioStatus {
            playing: true,
            position: 1.75,
            ..Default::default()
        },
    );
    assert!(s.read_audio());
    assert_eq!(s.transport.cursor, Time::new(7, 4));
}

#[test]
fn the_keyboard_auditions_without_recording_and_always_releases_on_up_or_cancel() {
    let (mut rt, id, _) = crate::tests::piano::keyboard(vec![], 1);
    rt.state.audio = Some(Bridge::default());
    let (x, y) = rt.find(&format!("key-{id}-60")).unwrap();
    for cancelled in [false, true] {
        rt.pointer_down(x, y);
        rt.pointer_move(x + 50., y + 40.);
        rt.frame(0.);
        assert!(
            matches!(pending(&rt.state).as_slice(),[Request::Audition(source,60,100)] if *source==id)
        );
        if cancelled {
            rt.cancel_pointer()
        } else {
            rt.pointer_up(x + 50., y + 40.)
        }
        rt.frame(0.);
        assert!(matches!(pending(&rt.state).as_slice(), [Request::Release]));
        assert!(!rt.state.session.is_dirty());
    }
}

#[test]
fn valid_new_entries_audition_when_enabled_and_deletions_are_silent() {
    let (mut rt, id, _) = crate::tests::piano::keyboard(vec![], 1);
    rt.state.audio = Some(Bridge::default());
    let roll = format!("roll-{id}");
    click(&mut rt, &roll);
    assert!(
        pending(&rt.state)
            .iter()
            .any(|r| matches!(r,Request::Audition(source,_,100) if *source==id))
    );
    click(&mut rt, &roll);
    assert!(
        !pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::Audition(..)))
    );
    click(&mut rt, &format!("audition-{id}"));
    click(&mut rt, &roll);
    assert!(
        !pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::Audition(..)))
    );
    click(&mut rt, &format!("audition-{id}"));
    click(&mut rt, &roll);
    pending(&rt.state);
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    assert!(
        pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::Audition(..)))
    );
}

mod output;
mod replay;

#[test]
fn a_device_rate_change_blocks_an_invalid_loop_and_reinstalls_a_valid_plan() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    let mail = rt.state.audio.as_ref().unwrap().mail.clone();
    let rate = |s: &mut Workspace, rate| {
        let device = diva_engine::DeviceInfo {
            rate,
            ..Default::default()
        };
        let mut m = mail.lock().unwrap();
        let generation = m.generation;
        m.publish(
            generation,
            AudioStatus {
                device: Some(device),
                ..Default::default()
            },
        );
        drop(m);
        s.read_audio();
    };
    rate(&mut rt.state, 96_000);
    assert!(rt.state.apply(Command::SetLoop(diva_domain::LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(3, 1_000_000)
    })));
    assert!(
        pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::Update(..)))
    );
    rate(&mut rt.state, 48_000);
    assert!(
        pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::Clear))
    );
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(pending(&rt.state).is_empty());
    rate(&mut rt.state, 96_000);
    assert!(
        pending(&rt.state)
            .iter()
            .any(|r| matches!(r, Request::Update(..)))
    );
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
}

fn saturated() -> rune::Runtime<Workspace> {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    rt.state.refresh_audio();
    assert!(matches!(pending(&rt.state).as_slice(),[Request::Update(p,_)] if p.bpm==124.));
    for _ in 0..32 {
        rt.state.send_audio(Request::Play);
        rt.state.send_audio(Request::Pause);
    }
    rt
}

#[test]
fn the_next_explicit_play_republishes_the_latest_revision_and_manual_seek_after_overflow() {
    let mut rt = saturated();
    assert!(rt.state.apply(Command::SetTempo(200.)));
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Pause]));
    assert!(!rt.state.status.playing);
    rt.state.seek(Time::bars(5));
    assert!(!rt.state.status.playing);
    click(&mut rt, "play");
    let requests = pending(&rt.state);
    assert!(matches!(
        requests.as_slice(),
        [Request::Update(p, _), Request::Seek(t), Request::PlayFrom(start)]
            if p.bpm == 200. && *t == Time::bars(5) && t == start
    ));
    assert!(rt.state.status.playing);
}

#[test]
fn an_audition_after_overflow_never_uses_an_abandoned_document() {
    let mut rt = saturated();
    let mut project = Project::new("New document");
    let osc = diva_domain::Node::new(diva_domain::NodeKind::Oscillator, "Input", 0., 0.);
    let source = osc.id;
    project.nodes.push(osc);
    let id = project.id;
    rt.state.replace_project(project, Time::ONE);
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Pause]));
    rt.state.audition(source, 60, 90);
    let requests = pending(&rt.state);
    assert!(
        matches!(requests.as_slice(),[Request::Update(p,_),Request::Seek(t),Request::Audition(s,60,90)] if p.id==id && *t==Time::ONE && *s==source)
    );
    assert!(!rt.state.status.playing);
}

#[test]
fn a_play_dropped_at_the_capacity_boundary_never_lights_pause_or_restarts_automatically() {
    let mut rt = saturated();
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(rt.find("pause").is_none());
    assert!(matches!(pending(&rt.state).as_slice(), [Request::Pause]));
    rt.frame(0.1);
    assert!(pending(&rt.state).is_empty());
    assert!(!rt.state.status.playing);
}

#[test]
fn one_schedule_check_per_score_or_rate_and_none_for_gain_or_visual_edits() {
    use diva_domain::{Param, Target};
    let mut s = attached();
    s.refresh_audio();
    let master = s.project().master().id;
    assert!(s.apply(Command::RenameProject("Visual edit".into())));
    assert!(s.apply(Command::MoveNode(master, 20., 38.)));
    assert!(s.apply(Command::SetValue(Target::Node(master, Param::Volume), -6.)));
    assert_eq!(s.preflight.runs, 1);
    assert!(s.apply(Command::SetTempo(145.)));
    s.refresh_audio();
    assert_eq!(s.preflight.runs, 2);
    s.status.device = Some(diva_engine::DeviceInfo {
        rate: 96_000,
        ..Default::default()
    });
    s.refresh_audio();
    assert_eq!(s.preflight.runs, 3);
}

mod preparation;

#[test]
fn vertical_jump_drag_back_to_origin_restores_the_published_audio_snapshot() {
    use diva_domain::{Curve, Effect, Node, NodeKind, Param, Target};
    let mut p = Project::new("Live preview");
    let fx = Node::new(NodeKind::Effect(Effect::Saturator), "Mix", 120., 0.);
    let target = Target::Node(fx.id, Param::SaturatorMix);
    p.nodes.push(fx);
    let curve = Curve::new(target, Param::SaturatorMix.spec().default);
    let id = curve.points[0].id;
    p.curves.push(curve);
    let mut rt = crate::tests::project_window(p);
    let original = rt.state.session.snapshot();
    rt.state.audio = Some(Bridge::default());
    crate::tests::modifiers(&mut rt, rune::Mods::ALT);
    let (x, y) = rt.find(&format!("point-{id}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x, y + 20.);
    rt.frame(0.);
    assert!(
        matches!(pending(&rt.state).as_slice(),[Request::Update(p,_)] if p.curves[0].points.len()==2)
    );
    rt.pointer_move(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert!(!rt.state.session.can_undo());
    assert_eq!(rt.state.project(), &*original);
    assert!(matches!(pending(&rt.state).as_slice(),[Request::Update(p,_)] if p==&original));
}

#[test]
fn master_meter_shows_live_loudness_phase_and_distinct_peaks_without_editing_the_song() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    let revision = rt.state.session.revision();
    let mut m = diva_engine::MasterMeter::new(48000);
    let wave: Vec<_> = (0..144000)
        .map(|i| {
            let v = (0.1 * (997. * std::f64::consts::TAU * i as f64 / 48000.).sin()) as f32;
            [v, -v]
        })
        .collect();
    m.push(&wave);
    rt.update(|s, tx| {
        s.status.device = Some(diva_engine::DeviceInfo {
            rate: 48000,
            ..Default::default()
        });
        s.status.programme = m.finish();
        tx.instant();
    });
    rt.frame(0.);
    click(&mut rt, "signals");
    click(&mut rt, "signals-master-meter");
    let text = rt.a11y_json();
    for name in [
        "Live Master",
        "Momentary",
        "Short-term",
        "Integrated",
        "LUFS",
        "-20.0",
        "True peak",
        "dBTP",
        "Sample peak",
        "dBFS",
        "Correlation",
        "-1.00",
        "Balance",
        "Stereo image",
    ] {
        assert!(text.contains(name), "missing {name}");
    }
    assert!(rt.find("master-scope").is_some());
    click(&mut rt, "meter-close");
    assert!(rt.find("master-meter").is_none());
    assert_eq!(rt.state.status.programme, m.finish());
    assert!(pending(&rt.state).is_empty());
    click(&mut rt, "open-master-meter");
    assert!(rt.find("master-meter").is_some());
    rt.update(|s, tx| {
        s.status.programme_held = true;
        tx.instant();
    });
    rt.frame(0.);
    assert!(rt.a11y_json().contains("Preview"));
    click(&mut rt, "meter-reset");
    assert!(matches!(
        pending(&rt.state).as_slice(),
        [Request::ResetMeter]
    ));
    assert_eq!(rt.state.status.programme.frames, 0);
    assert_eq!(rt.state.session.revision(), revision);
    crate::tests::key(&mut rt, rune::Key::Escape, rune::Mods::NONE);
    assert!(rt.find("master-meter").is_none());
}

#[test]
fn effect_listen_is_a_temporary_command_without_history_or_project_data() {
    use diva_domain::{Effect, Node, NodeKind};
    let mut s = attached();
    let node = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
    let target = diva_engine::EffectListen {
        node: node.id,
        effect: Effect::Eq,
        band: None,
    };
    assert!(s.apply(Command::AddNode(node)));
    let snapshot = s.project().clone();
    pending(&s);
    s.listen_effect(Some(target));
    s.listen_effect(Some(target));
    assert_eq!(s.effect_listen, Some(target));
    assert_eq!(s.project(), &snapshot);
    assert!(matches!(pending(&s).as_slice(), [Request::ListenEffect(Some(t))] if *t == target));
    s.listen_effect(None);
    assert!(matches!(
        pending(&s).as_slice(),
        [Request::ListenEffect(None)]
    ));
    s.listen_effect(Some(target));
    s.history(false);
    assert!(s.project().node(target.node).is_none());
    assert_eq!(s.effect_listen, None);
    assert!(
        pending(&s)
            .iter()
            .any(|r| matches!(r, Request::ListenEffect(None)))
    );
}

#[test]
fn quantize_publishes_the_audible_preview_and_restores_the_original_on_cancel() {
    let n = diva_domain::Note::new(60, Time::new(1, 10), Time::new(1, 4), 112);
    let (mut rt, id, _) = crate::tests::piano::keyboard(vec![n], 1);
    let before = rt.state.session.snapshot();
    rt.state.audio = Some(Bridge::default());
    click(&mut rt, "play");
    pending(&rt.state);
    click(&mut rt, &format!("note-menu-{id}"));
    click(&mut rt, "note-action-all");
    click(&mut rt, &format!("note-menu-{id}"));
    click(&mut rt, "note-action-quantize");
    let expected = rt.state.project().clone();
    assert_ne!(&expected, before.as_ref());
    assert!(
        matches!(pending(&rt.state).as_slice(), [Request::Update(project, _)] if **project == expected)
    );
    for (key, snapshot) in [
        ("note-preview-original", before.as_ref()),
        ("note-preview-result", &expected),
        ("note-preview-cancel", before.as_ref()),
    ] {
        click(&mut rt, key);
        assert!(
            matches!(pending(&rt.state).as_slice(), [Request::Update(project, _)] if project.as_ref() == snapshot)
        );
        assert_eq!(rt.state.session.snapshot(), before);
        assert!(rt.state.status.playing);
    }
}

#[test]
fn revision_transfers_local_plugin_resolution_outside_project_data() {
    let mut s = attached();
    let id = diva_domain::Id::new();
    let installed = diva_vst3::Installed {
        module: "/Library/Audio/Plug-Ins/VST3/Private.vst3".into(),
        class: diva_vst3::Class {
            id: "44495641565354335445535400000001".into(),
            name: "Pulse".into(),
            vendor: "Diva".into(),
            version: "1".into(),
            sample32: true,
            subcategories: vec![],
            buses: vec![],
        },
    };
    s.files
        .dependencies
        .instruments
        .insert(id, installed.clone());
    s.refresh_audio();
    let pending = pending(&s);
    let [Request::Update(project, resources)] = pending.as_slice() else {
        panic!("expected one revision");
    };
    assert_eq!(resources.instruments[&id], installed);
    assert!(
        !serde_json::to_string(project.as_ref())
            .unwrap()
            .contains("Private.vst3")
    );
}
