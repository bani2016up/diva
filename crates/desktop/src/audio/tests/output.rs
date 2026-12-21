use super::*;
use crate::tests::key;
use diva_domain::SignalDisplay;
use diva_engine::{DeviceInfo, DeviceSettings};
use rune::{Key, Mods};

fn endpoint() -> DeviceInfo {
    DeviceInfo {
        id: "test-device".into(),
        name: "Studio 4".into(),
        channels: 4,
        rate: 48000,
        buffer: 512,
        first_channel: 0,
        rates: vec![44_100, 48_000],
        format: "F32".into(),
    }
}

#[test]
fn the_toolbar_exposes_a_master_metric_and_device_settings_even_when_the_master_is_offscreen() {
    let mut rt = run_workspace();
    click(&mut rt, "zoom-in");
    assert!(rt.find("output-status").is_some());
    rt.update(|s, tx| {
        s.status.device = Some(endpoint());
        s.status.master.peak_db = [-4.25, -2.];
        tx.instant()
    });
    rt.frame(0.);
    assert_eq!(rt.state.master_summary(), "-2.0 dB · OK");
    rt.state.status.master.clip = [false, true];
    assert_eq!(rt.state.master_summary(), "-2.0 dB · CLIP");
    click(&mut rt, "output-status");
    for id in [
        "audio-settings",
        "output-device",
        "output-pair",
        "output-rate",
        "output-buffer",
        "output-actual",
    ] {
        assert!(rt.find(id).is_some(), "{id}");
    }
    key(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(!rt.state.status.playing);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("audio-settings").is_none());
    key(
        &mut rt,
        Key::Command(','),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert!(rt.find("audio-settings").is_some());
    click(&mut rt, "audio-cancel");
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn output_selection_is_staged_until_applied_and_confirmed_by_the_worker() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    click(&mut rt, "output-status");
    assert!(matches!(
        pending(&rt.state).as_slice(),
        [Request::ListDevices]
    ));
    let mail = rt.state.audio.as_ref().unwrap().mail.clone();
    mail.lock().unwrap().devices = Some(Ok(vec![endpoint()]));
    rt.update(|s, tx| {
        assert!(s.read_audio());
        tx.instant()
    });
    rt.frame(0.);
    for id in [
        "output-device",
        "device-test-device",
        "output-pair",
        "pair-2",
        "output-rate",
        "rate-44100",
        "output-buffer",
        "buffer-128",
    ] {
        click(&mut rt, id);
    }
    assert_eq!(rt.state.output.selected, DeviceSettings::default());
    assert!(pending(&rt.state).is_empty());
    let expected = DeviceSettings {
        id: Some("test-device".into()),
        first_channel: 2,
        rate: 44_100,
        buffer: 128,
    };
    click(&mut rt, "audio-apply");
    assert!(
        matches!(pending(&rt.state).as_slice(),[Request::SelectDevice(settings)] if settings==&expected)
    );
    assert_ne!(rt.state.output.selected, expected);
    mail.lock().unwrap().configured = Some(Err("Buffer not supported".into()));
    rt.update(|s, tx| {
        assert!(s.read_audio());
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.find("output-error").is_some());
    assert_eq!(rt.state.output.selected, DeviceSettings::default());
    click(&mut rt, "audio-apply");
    mail.lock().unwrap().configured = Some(Ok(expected.clone()));
    rt.update(|s, tx| {
        assert!(s.read_audio());
        tx.instant()
    });
    rt.frame(0.);
    assert_eq!(rt.state.output.selected, expected);
    assert!(rt.find("audio-settings").is_none());
    rt.state
        .replace_project(Project::new("Another"), Time::ZERO);
    assert_eq!(rt.state.output.selected, expected);
    assert!(!rt.state.session.can_undo());
}

#[test]
fn device_id_channel_and_signal_defaults_are_machine_local_and_survive_relaunch() {
    let sandbox = tempfile::tempdir().unwrap();
    let target = sandbox.path().join("Diva/settings.json");
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    rt.state.output.path = Some(target.clone());
    rt.state.output.selected = DeviceSettings {
        id: Some("my-device".into()),
        first_channel: 2,
        rate: 0,
        buffer: 0,
    };
    click(&mut rt, "signals");
    click(&mut rt, "signals-Wire");
    let pending = pending(&rt.state);
    let [Request::Persist(path, saved)] = pending.as_slice() else {
        panic!("no preferences request")
    };
    saved.store(path).unwrap();
    let mut next = Workspace::default();
    next.restore_preferences(target);
    assert_eq!(next.default_display, SignalDisplay::Wire);
    assert_eq!(next.output.selected, rt.state.output.selected);
    assert!(!rt.state.session.is_dirty());
    assert!(!next.session.is_dirty());
}

#[test]
fn snap_to_nodes_is_checked_by_default_and_persisted_outside_the_song() {
    let sandbox = tempfile::tempdir().unwrap();
    let target = sandbox.path().join("settings.json");
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    rt.state.output.path = Some(target.clone());
    let toggle = |s: &Workspace| {
        crate::native_items(s.snap_to_nodes)
            .find(|item| item.item_id() == "snap-to-nodes")
            .unwrap()
    };
    let item = toggle(&rt.state);
    assert_eq!(item.checked_state(), Some(true));
    // A standalone Runtime has no running native menu bar.
    let handle = rt.state.menu_handle.take();
    rt.update(move |s, tx| assert!(item.invoke(s, tx)));
    rt.state.menu_handle = handle;
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
    assert_eq!(toggle(&rt.state).checked_state(), Some(false));
    assert!(!rt.state.session.is_dirty());
    assert!(!rt.state.session.can_undo());
    let requests = pending(&rt.state);
    let [Request::Persist(path, saved)] = requests.as_slice() else {
        panic!("no preferences request")
    };
    saved.store(path).unwrap();
    rt.state
        .replace_project(Project::new("Another"), Time::ZERO);
    assert!(!rt.state.snap_to_nodes);
    assert!(rt.state.menu_handle.is_some());
    let mut next = Workspace::default();
    assert!(next.restore_preferences(target.clone()));
    assert!(!next.snap_to_nodes);

    let mut legacy = serde_json::to_value(saved).unwrap();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("snapToNodes")
        .unwrap();
    std::fs::write(&target, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert!(next.restore_preferences(target));
    assert!(next.snap_to_nodes);
}

#[test]
fn library_pins_and_history_survive_project_switches_and_legacy_settings() {
    let sandbox = tempfile::tempdir().unwrap();
    let target = sandbox.path().join("settings.json");
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    rt.state.output.path = Some(target.clone());
    key(&mut rt, Key::Text("A".into()), Mods::SHIFT);
    click(&mut rt, "pin-add-eq");
    click(&mut rt, "section-4");
    click(&mut rt, "sounds-Distortion");
    click(&mut rt, "pin-category");
    assert!(!rt.state.session.is_dirty());
    assert!(!rt.state.session.can_undo());
    click(&mut rt, "add-saturator");
    let requests = pending(&rt.state);
    let saved = requests
        .iter()
        .rev()
        .find_map(|r| match r {
            Request::Persist(_, saved) => Some(saved),
            _ => None,
        })
        .unwrap();
    saved.store(&target).unwrap();
    let mut next = run_workspace();
    assert!(next.state.restore_preferences(target.clone()));
    next.state
        .replace_project(Project::new("Another"), Time::ZERO);
    next.frame(0.);
    key(&mut next, Key::Text("A".into()), Mods::SHIFT);
    for id in [
        "pinned-add-eq",
        "pinned-AudioFx-Distortion",
        "recent-add-saturator",
    ] {
        assert!(next.find(id).is_some(), "{id}");
    }
    key(&mut next, Key::Escape, Mods::NONE);
    let mut legacy = serde_json::to_value(saved).unwrap();
    legacy.as_object_mut().unwrap().remove("library").unwrap();
    std::fs::write(&target, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert!(next.state.restore_preferences(target));
    key(&mut next, Key::Text("A".into()), Mods::SHIFT);
    assert!(next.find("pinned-add-eq").is_none());
    assert!(next.find("recent-add-saturator").is_none());
    assert!(!next.state.session.is_dirty());
}

#[test]
fn corrupt_device_settings_show_an_error_without_choosing_another_output() {
    let sandbox = tempfile::tempdir().unwrap();
    let target = sandbox.path().join("settings.json");
    std::fs::write(&target, b"{oops").unwrap();
    let mut s = Workspace::default();
    assert!(!s.restore_preferences(target));
    assert!(s.notice.is_some());
    assert!(s.audio.is_none());
}

#[test]
fn command_comma_cannot_stack_device_settings_above_a_file_dialog() {
    let mut rt = run_workspace();
    click(&mut rt, "project");
    click(&mut rt, "project-dependencies");
    assert!(rt.find("file-dependencies").is_some());
    key(
        &mut rt,
        Key::Command(','),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert!(rt.find("audio-settings").is_none());
    rt.update(|s, tx| s.open_output(tx));
    rt.frame(0.);
    assert!(rt.find("audio-settings").is_none());
    click(&mut rt, "file-close");
    click(&mut rt, "output-status");
    key(
        &mut rt,
        Key::Command('e'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert!(rt.find("file-export").is_none());
    assert!(rt.find("audio-settings").is_some());
}

#[test]
fn a_drop_down_escape_closes_only_the_inner_menu_and_cancel_discards_all_choices() {
    let mut rt = run_workspace();
    click(&mut rt, "output-status");
    click(&mut rt, "output-buffer");
    click(&mut rt, "buffer-128");
    click(&mut rt, "output-rate");
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("menu").is_none());
    assert!(rt.find("audio-settings").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("audio-settings").is_none());
    assert_eq!(rt.state.output.selected, DeviceSettings::default());
}

#[test]
fn unavailable_settings_keep_play_blocked_after_the_startup_project_arrives() {
    let sandbox = tempfile::tempdir().unwrap();
    let target = sandbox.path().join("settings.json");
    std::fs::write(&target, b"not valid").unwrap();
    let mut rt = run_workspace();
    assert!(!rt.state.restore_preferences(target));
    rt.update(|s, tx| {
        s.replace_project(Project::new("Song"), Time::ZERO);
        tx.instant()
    });
    rt.frame(0.);
    assert!(rt.find("notice").is_some());
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
}

#[test]
fn a_saturated_mailbox_does_not_leave_audio_settings_permanently_locked() {
    let mut rt = run_workspace();
    rt.state.audio = Some(Bridge::default());
    click(&mut rt, "output-status");
    for _ in 0..63 {
        rt.state.send_audio(Request::ResetClip)
    }
    click(&mut rt, "audio-apply");
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("audio-settings").is_none());
}

#[test]
fn the_hardware_defaults_hint_remains_fully_visible_at_minimum_size() {
    let mut rt = crate::application().headless_runtime(
        (960., 520.),
        rune::Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    click(&mut rt, "output-status");
    let elements = rt.elements();
    let hint = elements
        .iter()
        .find(|e| {
            e.text
                .as_deref()
                .is_some_and(|s| s.starts_with("Apply pauses playback"))
        })
        .unwrap();
    assert!(!hint.text_cut, "{:?}", hint.text);
}

#[test]
fn device_diagnostics_count_underruns_and_skipped_analyses_independently() {
    let mut rt = run_workspace();
    click(&mut rt, "output-status");
    let mut actual = vec![];
    for (xruns, skipped) in [(0, 0), (1, 2), (2, 1)] {
        rt.update(|s, tx| {
            s.status.xruns = xruns;
            s.status.skipped_analysis = skipped;
            tx.instant();
        });
        rt.frame(0.);
        actual.push(
            rt.elements()
                .into_iter()
                .filter_map(|e| e.text)
                .find(|text| text.contains("underrun"))
                .unwrap(),
        );
    }
    assert_eq!(
        actual,
        [
            "0 underruns   ·   0 skipped analyses",
            "1 underrun   ·   2 skipped analyses",
            "2 underruns   ·   1 skipped analysis"
        ]
    );
}

#[test]
fn autosave_settings_persist_without_reconfiguring_the_audio_device() {
    let sandbox = tempfile::tempdir().unwrap();
    let target = sandbox.path().join("Diva/settings.json");
    let mut rt = run_workspace();
    rt.state.output.path = Some(target.clone());
    rt.state.audio = Some(Bridge::default());
    rt.state.status.playing = true;
    click(&mut rt, "output-status");
    assert!(matches!(
        pending(&rt.state).as_slice(),
        [Request::ListDevices]
    ));
    for key in [
        "output-autosave",
        "autosave-interval",
        "minutes-1",
        "autosave-keep",
        "keep-10",
        "autosave-apply",
    ] {
        click(&mut rt, key);
    }
    let pending = pending(&rt.state);
    let [Request::Persist(path, prefs)] = pending.as_slice() else {
        panic!("expected only a preference write")
    };
    prefs.store(path).unwrap();
    let mut next = Workspace::default();
    assert!(next.restore_preferences(target.clone()));
    assert_eq!(next.files.autosave.settings.minutes, 1);
    assert_eq!(next.files.autosave.settings.keep, 10);
    assert_eq!(next.output.selected, rt.state.output.selected);
    assert!(rt.state.status.playing && !rt.state.session.is_dirty());
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&target).unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("autosave");
    std::fs::write(&target, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert!(next.restore_preferences(target));
    assert_eq!(next.files.autosave.settings.minutes, 5);
    assert_eq!(next.files.autosave.settings.keep, 100);
}

#[test]
fn autosave_settings_explain_a_suspended_preferences_file_and_keep_it_intact() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, b"broken").unwrap();
    let mut rt = run_workspace();
    assert!(!rt.state.restore_preferences(path.clone()));
    click(&mut rt, "output-status");
    click(&mut rt, "output-autosave");
    click(&mut rt, "autosave-interval");
    click(&mut rt, "minutes-1");
    click(&mut rt, "autosave-apply");
    assert!(rt.find("autosave-settings").is_some());
    assert_eq!(rt.state.files.autosave.settings.minutes, 5);
    assert!(rt.elements().iter().any(|e| {
        e.text
            .as_deref()
            .is_some_and(|s| s.contains("Choose an output in Audio Settings"))
            && !e.text_cut
    }));
    click(&mut rt, "autosave-back");
    assert!(rt.find("audio-settings").is_some());
    assert_eq!(std::fs::read(path).unwrap(), b"broken");
}
