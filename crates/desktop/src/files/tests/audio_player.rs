use super::*;
use crate::tests::{add_at, at, click, drag, enter, key, modifiers};
use diva_domain::{Id, NodeKind, Param};
use rune::{FileDialogKind, Key, Mods};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn draft() -> (Runtime<Workspace>, Id) {
    let mut rt = run_workspace();
    let player = add_at(&mut rt, "audio-player", 380., 310.);
    let master = rt.state.project().master().id;
    assert!(rt.find(&format!("lane-{player}")).is_some());
    assert!(rt.find(&format!("in-{player}-0")).is_none());
    click(&mut rt, &format!("out-{player}-Out"));
    click(&mut rt, &format!("in-{master}-0"));
    assert_eq!(rt.state.project().connections.len(), 1);
    click(&mut rt, &format!("fit-node-{player}"));
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(120.)));
    });
    rt.frame(0.);
    (rt, player)
}

fn import(rt: &mut Runtime<Workspace>, player: Id, path: &Path) {
    click(rt, &format!("import-recording-{player}"));
    assert_eq!(rt.file_dialog().unwrap().0, FileDialogKind::Open);
    rt.resolve_file_dialog(Some(path.into())).unwrap();
    drain(rt);
}

fn pair(rt: &mut Runtime<Workspace>, player: Id) -> (Id, Id) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("take.flac");
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
    for file in [
        "clean-guitar/samples/bridge/small/C3_s2_02.flac",
        "upright-piano/samples/C8vL.flac",
    ] {
        fs::copy(samples.join(file), &path).unwrap();
        import(rt, player, &path);
        assert!(rt.state.files.ready(), "{:?}", rt.state.notice);
    }
    drop(dir);
    let node = rt.state.project().node(player).unwrap();
    assert_eq!(node.kind, NodeKind::AudioPlayer);
    assert_eq!(node.recordings.len(), 2, "{:?}", rt.state.notice);
    assert!(rt.find(&format!("waveform-{player}")).is_some());
    assert!(rt.state.project().audio_placements.is_empty());
    (node.recordings[0], node.recordings[1])
}

fn draw(rt: &mut Runtime<Workspace>, player: Id, take: Id, bar: f32, length: f32) -> Id {
    at(
        rt,
        &format!("lane-{player}"),
        (bar / 32., 0.5),
        (length / 32., 0.),
        false,
    );
    click(rt, &format!("use-recording-{take}"));
    let id = rt.state.selected[0];
    let clip = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(clip.recording, take);
    assert_eq!(clip.start.as_f64(), f64::from(bar));
    assert_eq!(clip.duration.as_f64(), f64::from(length));
    id
}

#[test]
fn audio_player_node_import_choose_per_placement_with_exact_offset_and_window() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let first = draw(&mut rt, player, a, 0.25, 4.);
    let second = draw(&mut rt, player, b, 5., 1.);
    let last = draw(&mut rt, player, a, 7., 2.);
    assert!(rt.find(&format!("source-region-{player}")).is_some());
    assert!(rt.find("rate").is_none());
    click(&mut rt, &format!("source-offset-{player}"));
    enter(&mut rt, "0.125");
    click(&mut rt, &format!("window-duration-{player}"));
    enter(&mut rt, "1.5");
    let p = rt.state.project().audio_placement(last).unwrap();
    assert_eq!((p.offset_nanos, p.duration), (125_000_000, Time::new(3, 2)));
    let before = rt.state.session.snapshot();
    click(&mut rt, &format!("clip-{second}"));
    click(&mut rt, &format!("recording-{player}"));
    click(&mut rt, &format!("use-recording-{a}"));
    let changed = rt.state.project();
    assert_eq!(changed.audio_placement(second).unwrap().recording, a);
    assert_eq!(
        changed.audio_placement(first),
        before.audio_placement(first)
    );
    assert_eq!(changed.audio_placement(last), before.audio_placement(last));
    assert_eq!(changed.connections, before.connections);
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, &format!("lane-Mute-{player}"));
    assert_eq!(
        rt.state.project().node(player).unwrap().controls[&Param::Mute],
        1.
    );
    click(&mut rt, &format!("node-Solo-{player}"));
    assert_eq!(
        rt.state.project().node(player).unwrap().controls[&Param::Solo],
        1.
    );
}

#[test]
fn audio_player_drags_trim_and_restore_reject_collisions_cancel_and_copy() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let id = draw(&mut rt, player, a, 1., 4.);
    let clip = format!("clip-{id}");
    let before = rt.state.session.snapshot();
    at(&mut rt, &clip, (0.02, 0.5), (0.25, 0.), true);
    assert_eq!(rt.state.session.snapshot(), before);
    at(&mut rt, &clip, (0.02, 0.5), (0.25, 0.), false);
    let p = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(
        (p.start, p.duration, p.offset_nanos),
        (Time::bars(2), Time::bars(3), 2_000_000_000)
    );
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, "redo");
    at(&mut rt, &clip, (0.02, 0.5), (-1. / 3., 0.), false);
    assert_eq!(rt.state.session.snapshot(), before);
    at(&mut rt, &clip, (0.98, 0.5), (-0.25, 0.), false);
    assert_eq!(
        rt.state.project().audio_placement(id).unwrap().duration,
        Time::bars(3)
    );
    at(&mut rt, &clip, (0.98, 0.5), (1. / 3., 0.), false);
    assert_eq!(rt.state.session.snapshot(), before);
    draw(&mut rt, player, b, 6., 2.);
    let two = rt.state.session.snapshot();
    at(&mut rt, &clip, (0.98, 0.5), (0.5, 0.), false);
    assert_eq!(rt.state.session.snapshot(), two);
    click(&mut rt, "dismiss-notice");
    at(&mut rt, &clip, (0.5, 0.5), (0.25, 0.), false);
    assert_eq!(
        rt.state.project().audio_placement(id).unwrap().start,
        Time::bars(2)
    );
    modifiers(
        &mut rt,
        Mods {
            alt: true,
            ..Mods::NONE
        },
    );
    at(&mut rt, &clip, (0.5, 0.5), (2., 0.), false);
    modifiers(&mut rt, Mods::NONE);
    let copied = rt.state.selected[0];
    assert_ne!(copied, id);
    assert_eq!(
        rt.state.project().audio_placement(copied).unwrap().start,
        Time::bars(10)
    );
    key(
        &mut rt,
        Key::Command('d'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    let repeated = rt.state.selected[0];
    assert_ne!(repeated, copied);
    assert_eq!(
        rt.state.project().audio_placement(repeated).unwrap().start,
        Time::bars(14)
    );
    key(&mut rt, Key::Delete, Mods::NONE);
    assert!(rt.state.project().audio_placement(repeated).is_none());
    assert_eq!(rt.state.project().assets.len(), 2);
}

#[test]
fn audio_player_import_failure_leaves_the_playing_row_and_selection_intact() {
    let (mut rt, player) = draft();
    let (_, b) = pair(&mut rt, player);
    let id = draw(&mut rt, player, b, 1., 1.);
    let before = rt.state.session.snapshot();
    let dir = tempdir().unwrap();
    let broken = dir.path().join("bad.wav");
    fs::write(&broken, b"RIFF").unwrap();
    import(&mut rt, player, &broken);
    assert!(
        rt.state
            .notice
            .as_deref()
            .unwrap()
            .contains("Import failed")
    );
    assert_eq!(rt.state.session.snapshot(), before);
    assert_eq!(rt.state.selected, [id]);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.render_paths().len(), 2);
}

#[test]
fn audio_player_drag_source_region_cancel_restore_and_switch_in_timeline() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let id = draw(&mut rt, player, a, 0.25, 1.);
    let wave = format!("waveform-{player}");
    let marker = format!("source-region-{player}");
    let info = rt.state.files.dependencies.waveforms[&a].info;
    let seconds = info.frames as f64 / f64::from(info.sample_rate);
    let before = rt.state.session.snapshot();
    at(&mut rt, &wave, (0.2, 0.5), (0.3, 0.), true);
    assert_eq!(rt.state.session.snapshot(), before);
    at(&mut rt, &wave, (0.2, 0.5), (0.3, 0.), false);
    let offset = rt
        .state
        .project()
        .audio_placement(id)
        .unwrap()
        .offset_seconds();
    assert!(
        (offset - seconds / 2.).abs() < 0.0001,
        "offset {offset}, length {seconds}"
    );
    let [x, _, w, _] = rt.presented(&wave).unwrap().0;
    let [start, _, len, _] = rt.presented(&marker).unwrap().0;
    assert!((start - x - w / 2.).abs() < 1.);
    assert!((len - w * 2. / seconds as f32).abs() < 1.);
    let after = rt.state.session.snapshot();
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, "redo");
    click(&mut rt, "selected-recording");
    assert!(rt.a11y_json().contains("1 · take.flac"));
    assert!(rt.a11y_json().contains("2 · take.flac"));
    click(&mut rt, &format!("use-recording-{b}"));
    let p = rt.state.project().audio_placement(id).unwrap();
    assert_eq!((p.recording, p.offset_nanos, p.duration), (b, 0, Time::ONE));
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), after);
}

#[test]
fn audio_player_reuses_a_project_recording_and_click_places_its_natural_snapped_length() {
    let (mut rt, first) = draft();
    let (a, _) = pair(&mut rt, first);
    let second = add_at(&mut rt, "audio-player", 880., 420.);
    click(&mut rt, &format!("lane-title-{second}"));
    click(&mut rt, &format!("recording-{second}"));
    click(&mut rt, &format!("use-recording-{a}"));
    drain(&mut rt);
    assert_eq!(rt.state.project().node(second).unwrap().recordings, [a]);
    assert_eq!(rt.state.project().assets.len(), 2);
    let info = rt.state.files.dependencies.waveforms[&a].info;
    let natural = info.frames as f64 / f64::from(info.sample_rate) / 2.;
    at(
        &mut rt,
        &format!("lane-{second}"),
        (31.1 / 32., 0.5),
        (0., 0.),
        false,
    );
    let p = rt
        .state
        .project()
        .audio_placement(rt.state.selected[0])
        .unwrap();
    assert_eq!(
        (p.player, p.recording, p.start),
        (second, a, Time::bars(31))
    );
    assert!(p.duration.as_f64() >= natural);
    assert!(p.duration.as_f64() < natural + 0.25);
    assert!(rt.state.project().length >= p.end());
    click(&mut rt, "undo");
    click(&mut rt, "undo");
    drain(&mut rt);
    assert!(
        rt.state
            .project()
            .node(second)
            .unwrap()
            .recordings
            .is_empty()
    );
    assert_eq!(rt.state.project().node(first).unwrap().recordings.len(), 2);
    assert!(rt.state.files.ready());
}

#[test]
fn audio_player_exports_the_selected_flac_window_in_the_native_file_flow() {
    let (mut rt, player) = draft();
    let (a, _) = pair(&mut rt, player);
    draw(&mut rt, player, a, 1., 0.5);
    click(&mut rt, &format!("source-offset-{player}"));
    enter(&mut rt, "0.125");
    let dir = tempdir().unwrap();
    let path = dir.path().join("Selection.wav");
    key(
        &mut rt,
        Key::Command('e'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    click(&mut rt, "wave-choose");
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(0.);
    click(&mut rt, "wave-render");
    drain(&mut rt);
    if rt.find("wave-warning").is_some() {
        click(&mut rt, "wave-continue");
        drain(&mut rt);
    }
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(bytes.len(), 44 + 48000 * 6);
    assert!(bytes[44..].iter().any(|b| *b != 0));
}

#[test]
fn audio_player_restores_left_trim_after_the_window_minimum_left_a_partial_grid_step() {
    let (mut rt, player) = draft();
    let (a, _) = pair(&mut rt, player);
    let id = draw(&mut rt, player, a, 1., 2.);
    click(&mut rt, &format!("window-duration-{player}"));
    enter(&mut rt, "1.6");
    let original = rt.state.session.snapshot();
    let clip = format!("clip-{id}");
    at(&mut rt, &clip, (0.02, 0.5), (1.5 / 1.6, 0.), false);
    let p = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(
        (p.duration, p.offset_nanos),
        (Time::new(1, 4), 2_700_000_000)
    );
    at(&mut rt, &clip, (0.02, 0.5), (-1.5 / 0.25, 0.), false);
    let restored = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(restored.offset_nanos, 0);
    assert_eq!(rt.state.session.snapshot(), original);
}

#[test]
fn audio_player_restores_a_left_trim_after_switching_to_coarser_snap() {
    let (mut rt, player) = draft();
    let (a, _) = pair(&mut rt, player);
    let id = draw(&mut rt, player, a, 1., 2.);
    let original = rt.state.session.snapshot();
    let clip = format!("clip-{id}");
    click(&mut rt, "snap");
    click(&mut rt, "snap-8");
    at(&mut rt, &clip, (0.02, 0.5), (0.375 / 2., 0.), false);
    assert_eq!(
        rt.state.project().audio_placement(id).unwrap().offset_nanos,
        750_000_000
    );
    click(&mut rt, "snap");
    click(&mut rt, "snap-4");
    at(&mut rt, &clip, (0.02, 0.5), (-0.5 / 1.625, 0.), false);
    assert_eq!(
        rt.state.project().audio_placement(id).unwrap().offset_nanos,
        0
    );
    assert_eq!(rt.state.session.snapshot(), original);
}

fn place_by_click(frames: u32, expected: Time) {
    let (mut rt, player) = draft();
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(100.)));
    });
    rt.frame(0.);
    let dir = tempdir().unwrap();
    let path = dir.path().join("Seven beats.wav");
    let size = frames * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(48000_u32.to_le_bytes());
    wav.extend(96000_u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(size.to_le_bytes());
    wav.resize(44 + size as usize, 1);
    fs::write(&path, wav).unwrap();
    import(&mut rt, player, &path);
    at(
        &mut rt,
        &format!("lane-{player}"),
        (0.1 / 32., 0.5),
        (0., 0.),
        false,
    );
    let p = rt
        .state
        .project()
        .audio_placement(rt.state.selected[0])
        .unwrap();
    assert_eq!(p.duration, expected);
    key(
        &mut rt,
        Key::Command('d'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    assert_eq!(
        rt.state
            .project()
            .audio_placement(rt.state.selected[0])
            .unwrap()
            .start,
        expected
    );
}

#[test]
fn audio_player_click_keeps_an_exact_grid_boundary_and_rounds_up_the_next_frame() {
    place_by_click(201_601, Time::bars(2));
    place_by_click(201_600, Time::new(7, 4));
}

#[test]
fn audio_player_restores_a_moved_clip_to_the_exact_end_of_its_neighbor() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let voice = diva_domain::AudioPlacement::new(player, a, Time::ZERO, Time::ONE);
    let neighbor = diva_domain::AudioPlacement::new(player, b, Time::ONE, Time::new(5, 4));
    let clip = format!("clip-{}", voice.id);
    rt.update(|s, _| {
        assert!(s.apply(Command::Compound(vec![
            Command::SetTempo(124.),
            Command::AddAudioPlacement(voice.clone()),
            Command::AddAudioPlacement(neighbor.clone()),
        ])));
    });
    rt.frame(0.);
    at(&mut rt, &clip, (0.02, 0.5), (0.25, 0.), false);
    at(&mut rt, &clip, (0.5, 0.5), (3., 0.), false);
    assert_eq!(
        rt.state.project().audio_placement(voice.id).unwrap().start,
        Time::new(5, 2)
    );
    at(&mut rt, &clip, (0.02, 0.5), (-0.4, 0.), false);
    let restored = rt.state.project().audio_placement(voice.id).unwrap();
    assert_eq!(
        (restored.start, restored.offset_nanos),
        (neighbor.end(), 0),
        "{:?}",
        rt.state.notice
    );
    assert_eq!(
        rt.state.project().audio_placement(neighbor.id),
        Some(&neighbor)
    );
}

fn confirm_unchanged(rt: &mut Runtime<Workspace>, key_name: &str) {
    let before = rt.state.session.snapshot();
    let revision = rt.state.session.revision();
    rt.state.session.mark_saved(revision);
    click(rt, key_name);
    assert!(rt.find("prompt").is_some());
    key(rt, Key::Enter, Mods::NONE);
    assert_eq!(
        rt.state.session.revision(),
        revision,
        "{key_name} created a history entry"
    );
    assert_eq!(rt.state.session.snapshot(), before);
    assert!(!rt.state.session.is_dirty());
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
}

#[test]
fn audio_player_confirming_a_rounded_window_keeps_exact_time_and_history() {
    let (mut rt, player) = draft();
    let (a, _) = pair(&mut rt, player);
    let id = draw(&mut rt, player, a, 1., 1.);
    let offset = format!("source-offset-{player}");
    click(&mut rt, &offset);
    enter(&mut rt, "0.123456789");
    confirm_unchanged(&mut rt, &offset);
    at(
        &mut rt,
        &format!("clip-{id}"),
        (0.02, 0.5),
        (-0.25, 0.),
        false,
    );
    let p = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(
        (p.duration, p.offset_nanos),
        (Time::new(2_123_456_789, 2_000_000_000), 0)
    );
    confirm_unchanged(&mut rt, &format!("window-duration-{player}"));
    click(&mut rt, "undo");
    assert_eq!(
        rt.state.project().audio_placement(id).unwrap().offset_nanos,
        123_456_789
    );
}

#[test]
fn audio_player_confirming_an_offset_trimmed_past_file_end_is_a_no_op() {
    let (mut rt, player) = draft();
    let (_, b) = pair(&mut rt, player);
    let id = draw(&mut rt, player, b, 1., 4.);
    at(
        &mut rt,
        &format!("clip-{id}"),
        (0.02, 0.5),
        (0.5, 0.),
        false,
    );
    let info = rt.state.files.dependencies.waveforms[&b].info;
    assert!(
        rt.state
            .project()
            .audio_placement(id)
            .unwrap()
            .offset_seconds()
            > info.frames as f64 / f64::from(info.sample_rate)
    );
    confirm_unchanged(&mut rt, &format!("source-offset-{player}"));
}

fn fractional_recording(
    rt: &mut Runtime<Workspace>,
    player: Id,
    take: Id,
    start: Time,
    end: Time,
) -> Id {
    let clip = diva_domain::AudioPlacement::new(player, take, start, end - start);
    let id = clip.id;
    rt.update(|s, _| {
        assert!(s.apply(Command::AddAudioPlacement(clip)), "{:?}", s.notice);
    });
    rt.frame(0.);
    id
}

#[test]
fn audio_player_fits_clicks_and_drag_selections_next_to_a_fine_boundary() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let edge = Time::bars(7) + Time::new(1, 1_000_000_000_000_000_001);
    fractional_recording(&mut rt, player, a, Time::ZERO, edge);
    let lane = format!("lane-{player}");
    let before = rt.state.session.snapshot();
    at(&mut rt, &lane, (8.05 / 32., 0.5), (0., 0.), false);
    let p = rt
        .state
        .project()
        .audio_placement(rt.state.selected[0])
        .unwrap();
    assert_eq!(
        (p.recording, p.start, p.duration),
        (b, Time::bars(8), Time::new(1, 4))
    );
    click(&mut rt, "undo");
    for (from, width) in [(7.05, 0.95), (8., -0.95)] {
        at(&mut rt, &lane, (from / 32., 0.5), (width / 32., 0.), false);
        click(&mut rt, &format!("use-recording-{b}"));
        let p = rt
            .state
            .project()
            .audio_placement(rt.state.selected[0])
            .unwrap();
        assert_eq!((p.start, p.end()), (edge, Time::bars(8)));
        click(&mut rt, "undo");
        assert_eq!(rt.state.session.snapshot(), before);
    }
}

#[test]
fn audio_player_overdragging_clamps_without_adding_unrepresentable_deltas() {
    let fine = Time::new(1, 4_000_000_000_000_000_000);
    for left in [true, false] {
        let (mut rt, player) = draft();
        let (a, _) = pair(&mut rt, player);
        let (start, end, x, bars) = if left {
            (Time::new(1, 2) + fine, Time::bars(2), 0.02, 4.)
        } else {
            (Time::ZERO, Time::new(3, 2) + fine, 0.98, -4.)
        };
        let id = fractional_recording(&mut rt, player, a, start, end);
        let old = rt.state.session.snapshot();
        at(
            &mut rt,
            &format!("clip-{id}"),
            (x, 0.5),
            (bars / 1.5, 0.),
            false,
        );
        let p = rt.state.project().audio_placement(id).unwrap();
        assert_eq!(p.duration, Time::new(1, 4));
        assert_eq!(p.start, if left { Time::new(7, 4) } else { start });
        assert_eq!(p.offset_nanos, if left { 2_500_000_000 } else { 0 });
        click(&mut rt, "undo");
        assert_eq!(rt.state.session.snapshot(), old);
    }
}

#[test]
fn audio_player_rejects_an_unrepresentable_trim_without_changing_history() {
    let (mut rt, player) = draft();
    let (a, _) = pair(&mut rt, player);
    let edge = Time::bars(7) + Time::new(1, 1_000_000_000_000_000_001);
    let id = fractional_recording(&mut rt, player, a, Time::ZERO, edge);
    let old = rt.state.session.snapshot();
    let revision = rt.state.session.revision();
    for x in [0.98, 0.02] {
        at(
            &mut rt,
            &format!("clip-{id}"),
            (x, 0.5),
            (0.25 / 7., 0.),
            false,
        );
        assert!(rt.state.notice.is_some());
        assert_eq!(rt.state.session.snapshot(), old);
        assert_eq!(rt.state.session.revision(), revision);
        click(&mut rt, "dismiss-notice");
    }
}

#[test]
fn audio_player_uses_the_whole_natural_window_when_one_grid_step_would_overflow() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let edge = Time::bars(7) + Time::new(1, 1_000_000_000_000_000_001);
    assert!(rt.state.apply(Command::SetMeter(diva_domain::Meter {
        beats: 1,
        denominator: 4
    })));
    assert_eq!(
        rt.state.files.dependencies.waveforms[&b]
            .info
            .snapped_duration(rt.state.project(), 4)
            .unwrap(),
        Time::ONE
    );
    fractional_recording(&mut rt, player, a, Time::ZERO, edge);
    for end in [edge + Time::ONE, Time::new(15, 2), Time::new(29, 4)] {
        let bounded = end < edge + Time::ONE;
        if bounded {
            fractional_recording(&mut rt, player, a, end, Time::bars(9));
        }
        at(
            &mut rt,
            &format!("lane-{player}"),
            (7.05 / 32., 0.5),
            (0., 0.),
            false,
        );
        assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
        let p = rt
            .state
            .project()
            .audio_placement(rt.state.selected[0])
            .unwrap();
        assert_eq!((p.recording, p.start, p.end()), (b, edge, end));
        click(&mut rt, "undo");
        if bounded {
            click(&mut rt, "undo");
        }
    }
}

#[test]
fn audio_player_restores_the_original_edge_after_two_trims_and_moves() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let voice = diva_domain::AudioPlacement::new(player, a, Time::new(1, 2), Time::bars(2));
    let neighbor = diva_domain::AudioPlacement::new(player, b, Time::ZERO, Time::new(5, 4));
    let id = voice.id;
    rt.update(|s, _| {
        assert!(s.apply(Command::Compound(vec![
            Command::SetTempo(124.),
            Command::AddAudioPlacement(voice),
            Command::Trim(id, Time::ONE, Time::new(5, 2)),
            Command::MovePlacements(vec![id], Time::new(1, 2)),
            Command::Trim(id, Time::new(9, 4), Time::bars(3)),
            Command::MovePlacements(vec![id], Time::new(1, 4)),
            Command::AddAudioPlacement(neighbor.clone()),
        ])));
    });
    rt.frame(0.);
    let before = rt.state.session.snapshot();
    let key = format!("clip-{id}");
    at(&mut rt, &key, (0.02, 0.5), (-2., 0.), true);
    assert_eq!(rt.state.session.snapshot(), before);
    at(&mut rt, &key, (0.02, 0.5), (-2., 0.), false);
    let p = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(
        (p.start, p.duration, p.offset_nanos),
        (neighbor.end(), Time::bars(2), 0),
        "{:?}",
        rt.state.notice
    );
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), before);
}

fn loop_revealed_clip(bar: i64) -> (Runtime<Workspace>, Id) {
    let (mut rt, player) = draft();
    let (a, _) = pair(&mut rt, player);
    click(&mut rt, "bpm");
    enter(&mut rt, "123.45");
    assert_eq!(rt.state.project().bpm, 123.45);
    let id = draw(&mut rt, player, a, bar as f32, 1.);
    click(&mut rt, &format!("source-offset-{player}"));
    enter(&mut rt, "0.01");
    assert_eq!(
        rt.state.project().audio_placement(id).unwrap().offset_nanos,
        10_000_000
    );
    at(
        &mut rt,
        &format!("clip-{id}"),
        (0.02, 0.5),
        (-0.5, 0.),
        false,
    );
    let p = rt.state.project().audio_placement(id).unwrap();
    assert_eq!(p.offset_nanos, 0);
    assert!(p.start < Time::bars(bar));
    assert_eq!(p.end(), Time::bars(bar + 1));
    let start = p.start;
    key(
        &mut rt,
        Key::Command('l'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    let range = rt.state.project().loop_range;
    assert!(range.enabled);
    assert_eq!((range.start, range.end), (start, Time::bars(bar + 1)));
    assert_eq!(rt.state.transport.cursor, start);
    (rt, id)
}

#[test]
fn audio_player_revealed_loop_start_is_displayable_and_editable() {
    let (mut rt, id) = loop_revealed_clip(5);
    let saved = rt.state.session.snapshot();
    click(&mut rt, "loop-start");
    assert_eq!(rt.state.input.text, "5.994856");
    key(&mut rt, Key::Enter, Mods::NONE);
    assert_eq!(rt.state.session.snapshot(), saved);
    click(&mut rt, "loop-length");
    enter(&mut rt, "2");
    let range = rt.state.project().loop_range;
    assert_eq!(range.end.checked_sub(range.start).unwrap(), Time::bars(2));
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), saved);
    click(&mut rt, "toggle-timeline");
    assert!(rt.find("mini").is_some());
    click(&mut rt, "toggle-timeline");
    assert_eq!(rt.state.selected, [id]);
    key(
        &mut rt,
        Key::Command('d'),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    let copy = rt
        .state
        .project()
        .audio_placement(rt.state.selected[0])
        .unwrap();
    assert_ne!(copy.id, id);
    assert_eq!(copy.start, Time::bars(6));
}

#[test]
fn audio_player_revealed_loop_body_can_move_and_cancel() {
    let (mut rt, _) = loop_revealed_clip(1);
    let old = rt.state.session.snapshot();
    let bar = rt.presented("ruler").unwrap().0[2] / 32.;
    drag(&mut rt, "brace", bar, 0., true);
    assert_eq!(rt.state.session.snapshot(), old);
    drag(&mut rt, "brace", bar, 0., false);
    let range = rt.state.project().loop_range;
    assert_eq!(
        range.start.checked_sub(old.loop_range.start).unwrap(),
        Time::ONE
    );
    assert_eq!(range.end, Time::bars(3));
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), old);
    drag(&mut rt, "brace", 40. * bar, 0., false);
    let range = rt.state.project().loop_range;
    assert_eq!(range.end, Time::bars(32));
    assert_eq!(
        range.end - range.start,
        old.loop_range.end - old.loop_range.start
    );
}

#[test]
fn audio_player_revealed_loop_left_drag_clamps_to_the_last_step() {
    let (mut rt, _) = loop_revealed_clip(1);
    let old = rt.state.session.snapshot();
    let bar = rt.presented("ruler").unwrap().0[2] / 32.;
    drag(&mut rt, "loop-left", 5. * bar, 0., false);
    let range = rt.state.project().loop_range;
    assert_eq!((range.start, range.end), (Time::new(7, 4), Time::bars(2)));
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), old);
}

#[test]
fn audio_player_revealed_loop_right_drag_keeps_the_restored_start() {
    let (mut rt, _) = loop_revealed_clip(5);
    let old = rt.state.session.snapshot();
    let bar = rt.presented("ruler").unwrap().0[2] / 32.;
    drag(&mut rt, "loop-right", -5. * bar, 0., false);
    let range = rt.state.project().loop_range;
    assert_eq!(range.start, old.loop_range.start);
    assert_eq!(range.end - range.start, Time::new(1, 4));
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), old);
}

fn recording_shortcut(rt: &mut Runtime<Workspace>, letter: char) {
    key(rt, Key::Command(letter), Mods::CMD);
}

fn disabled(rt: &Runtime<Workspace>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .disabled
}

#[test]
fn audio_player_missing_wav_keeps_offset_visible_and_window_editable_until_locate() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let (mut original, player) = draft();
    import(&mut original, player, &source);
    let asset = original.state.project().assets[0].clone();
    let clip = draw(&mut original, player, asset.id, 1., 1.);
    let offset = format!("source-offset-{player}");
    let window = format!("window-duration-{player}");
    click(&mut original, &offset);
    enter(&mut original, "0.123456789");
    click(&mut original, &window);
    enter(&mut original, "1.125001");
    // A saved placement can be trimmed far beyond the file into silence.
    let mut silent = diva_domain::AudioPlacement::new(player, asset.id, Time::bars(5), Time::ONE);
    silent.offset_nanos = u64::MAX;
    let silent_id = silent.id;
    original.update(|s, _| assert!(s.apply(Command::AddAudioPlacement(silent))));

    let dir = tempdir().unwrap();
    let mut files = original.state.files.project.clone();
    files
        .save_as(original.state.project(), dir.path(), "Missing WAV")
        .unwrap();
    let root = files.root().unwrap();
    fs::remove_file(root.join(&asset.path)).unwrap();
    let mut rt = run_workspace();
    recording_shortcut(&mut rt, 'o');
    rt.resolve_file_dialog(Some(root.to_owned())).unwrap();
    drain(&mut rt);
    assert!(rt.find(&format!("locate-{}", asset.id)).is_some());
    click(&mut rt, "file-close");
    click(&mut rt, &format!("fit-node-{player}"));
    rt.enable_key_warnings();
    click(&mut rt, &format!("clip-{silent_id}"));
    for warning in rt.key_warnings().unwrap() {
        assert!(!warning.contains(&format!("/node-{player}/")), "{warning}");
    }
    assert!(disabled(&rt, &offset));
    assert!(rt.a11y_json().contains("Offset 18446744073.709551615 s"));
    click(&mut rt, &format!("clip-{clip}"));
    assert_eq!(rt.state.selected, [clip]);
    assert!(rt.find(&format!("waveform-{player}")).is_none());
    assert!(disabled(&rt, &offset));
    assert!(!disabled(&rt, &window));
    for label in [
        "Offset 0.123456789 s",
        "Window 1.125001 bars · 2.250 s",
        "Locate the recording to edit Offset.",
    ] {
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some(label)),
            "missing {label}"
        );
    }
    let before = rt.state.session.snapshot();
    confirm_unchanged(&mut rt, &window);
    click(&mut rt, &window);
    enter(&mut rt, "2.375001");
    let next = rt.state.project().audio_placement(clip).unwrap();
    assert_eq!((next.recording, next.offset_nanos), (asset.id, 123_456_789));
    assert_eq!(next.duration, Time::new(2_375_001, 1_000_000));
    let edited = rt.state.session.snapshot();
    assert!(!rt.state.files.ready());
    click(&mut rt, "undo");
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, "redo");
    recording_shortcut(&mut rt, 's');
    drain(&mut rt);
    assert_eq!(ProjectFiles::open(root).unwrap().1, *edited);
    assert!(rt.find("file-dependencies").is_some());
    click(&mut rt, &format!("locate-{}", asset.id));
    rt.resolve_file_dialog(Some(source)).unwrap();
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), edited);
    for warning in rt.key_warnings().unwrap() {
        assert!(!warning.contains(&format!("/node-{player}/")), "{warning}");
    }
    assert!(rt.state.files.ready());
    assert!(rt.find(&format!("waveform-{player}")).is_some());
    assert!(!disabled(&rt, &offset));
    click(&mut rt, &offset);
    enter(&mut rt, "0.02");
    assert_eq!(
        rt.state
            .project()
            .audio_placement(clip)
            .unwrap()
            .offset_nanos,
        20_000_000
    );
}

#[test]
fn audio_player_missing_export_dependency_keeps_other_verified_waveforms_and_click_placement() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    click(&mut rt, &format!("recording-{player}"));
    click(&mut rt, &format!("use-recording-{a}"));
    let first = draw(&mut rt, player, a, 1., 1.);
    let wave_a = rt.state.files.dependencies.waveforms[&a].clone();
    let natural = wave_a.info.snapped_duration(rt.state.project(), 4).unwrap();
    let path_a = rt.state.files.dependencies.recordings[&a].clone();
    let path_b = rt.state.files.dependencies.recordings[&b].clone();
    let temp = tempdir().unwrap();
    let saved_b = temp.path().join("B.flac");
    let saved_a = temp.path().join("A.flac");
    let output = temp.path().join("Master.wav");
    fs::rename(&path_b, &saved_b).unwrap();
    assert!(rt.state.files.ready());
    let before = rt.state.session.snapshot();
    recording_shortcut(&mut rt, 'e');
    click(&mut rt, "wave-choose");
    rt.resolve_file_dialog(Some(output.clone())).unwrap();
    rt.frame(0.);
    click(&mut rt, "wave-render");
    drain(&mut rt);
    assert!(!output.exists());
    assert!(rt.find(&format!("locate-{b}")).is_some());
    assert!(!rt.state.files.ready());
    assert!(rt.state.files.dependencies.render_paths().is_empty());
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, "file-close");
    assert!(rt.find(&format!("waveform-{player}")).is_some());
    assert!(rt.find(&format!("source-region-{player}")).is_some());
    assert!(!disabled(&rt, &format!("source-offset-{player}")));
    assert!(!disabled(&rt, &format!("window-duration-{player}")));
    let waves = &rt.state.files.dependencies.waveforms;
    assert_eq!(waves.len(), 1);
    assert_eq!(waves[&a].peaks, wave_a.peaks);
    at(
        &mut rt,
        &format!("lane-{player}"),
        (5.1 / 32., 0.5),
        (0., 0.),
        false,
    );
    let second = rt.state.selected[0];
    assert_ne!(second, first, "{:?}", rt.state.notice);
    let clip = rt.state.project().audio_placement(second).unwrap();
    assert_eq!(
        (clip.recording, clip.start, clip.duration),
        (a, Time::bars(5), natural)
    );
    assert!(!rt.state.files.ready());
    recording_shortcut(&mut rt, 'e');
    assert!(rt.find("file-export").is_none());
    assert!(rt.find("file-dependencies").is_some());
    fs::rename(&saved_b, &path_b).unwrap();
    fs::rename(&path_a, &saved_a).unwrap();
    click(&mut rt, "file-recheck");
    drain(&mut rt);
    assert!(rt.find(&format!("locate-{a}")).is_some());
    let waves = &rt.state.files.dependencies.waveforms;
    assert_eq!(waves.len(), 1);
    assert!(waves.contains_key(&b));
    assert!(rt.state.files.dependencies.render_paths().is_empty());
    fs::rename(&saved_a, &path_a).unwrap();
    click(&mut rt, "file-recheck");
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.render_paths().len(), 2);
    assert_eq!(rt.state.files.dependencies.waveforms.len(), 2);
    assert!(rt.find(&format!("source-region-{player}")).is_some());
    assert!(!output.exists());
}

#[test]
fn audio_player_import_adds_a_verified_recording_beside_a_missing_take_on_the_same_node() {
    let dir = tempdir().unwrap();
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
    let source = samples.join("studio-kit/samples/ClosedHiHat01-01.wav");
    let (mut original, player) = draft();
    import(&mut original, player, &source);
    let a = original.state.project().assets[0].clone();
    let clip = draw(&mut original, player, a.id, 1., 1.);
    let mut files = original.state.files.project.clone();
    files
        .save_as(original.state.project(), dir.path(), "Unresolved take")
        .unwrap();
    let root = files.root().unwrap();
    fs::remove_file(root.join(&a.path)).unwrap();

    let mut rt = run_workspace();
    recording_shortcut(&mut rt, 'o');
    rt.resolve_file_dialog(Some(root.into())).unwrap();
    drain(&mut rt);
    assert!(rt.find(&format!("locate-{}", a.id)).is_some());
    click(&mut rt, "file-close");
    click(&mut rt, &format!("fit-node-{player}"));
    let old = rt.state.session.snapshot();
    let second = samples.join("upright-piano/samples/C8vL.flac");
    import(&mut rt, player, &second);
    let both = rt.state.session.snapshot();
    let recordings = &both.node(player).unwrap().recordings;
    assert_eq!(recordings.len(), 2, "{:?}", rt.state.notice);
    let b = recordings[1];
    assert_ne!(b, a.id);
    assert_eq!(recordings[0], a.id);
    assert_eq!(old.audio_placement(clip), both.audio_placement(clip));
    assert_eq!(rt.state.files.dependencies.issues.len(), 1);
    assert_eq!(rt.state.files.dependencies.issues[0].asset, Some(a.id));
    assert!(rt.find(&format!("locate-{}", a.id)).is_some());
    assert!(rt.state.files.dependencies.waveforms.contains_key(&b));
    assert!(rt.state.files.dependencies.render_paths().is_empty());
    assert!(!rt.state.files.ready());
    click(&mut rt, "file-close");
    click(&mut rt, "play");
    assert!(!rt.state.status.playing);
    assert!(rt.state.notice.as_deref().unwrap().contains("dependencies"));
    click(&mut rt, "dismiss-notice");
    click(&mut rt, "undo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), old);
    assert!(!rt.state.files.dependencies.waveforms.contains_key(&b));
    click(&mut rt, "file-close");
    click(&mut rt, "redo");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), both);
    assert!(rt.state.files.dependencies.waveforms.contains_key(&b));
    click(&mut rt, &format!("locate-{}", a.id));
    rt.resolve_file_dialog(Some(source)).unwrap();
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.render_paths().len(), 2);
    click(&mut rt, "play");
    assert!(rt.state.status.playing);
}

#[test]
fn audio_player_import_progress_identifies_the_recording() {
    // Defer polling so the actual modal stays visible even on a fast filesystem.
    let mut rt = rune::App::new(rune::AppSpec::new(
        "Diva",
        (1512., 982.),
        Workspace::default,
        crate::view,
    ))
    .headless_runtime(
        (1512., 982.),
        rune::Env {
            system_dark: true,
            scale: 2.,
        },
    );
    let node = diva_domain::Node::new(NodeKind::AudioPlayer, "Voice", 32., 48.);
    let player = node.id;
    rt.update(|s, tx| {
        assert!(s.apply(Command::AddNode(node)));
        s.import_recording(player, tx);
    });
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    rt.resolve_file_dialog(Some(source)).unwrap();
    rt.frame(0.);
    assert!(rt.find("file-working").is_some());
    let dialog = rt.a11y_json();
    assert!(dialog.contains("Preparing recording…"));
    assert!(!dialog.contains("Preparing instrument…"));
    drain(&mut rt);
    assert_eq!(rt.state.project().node(player).unwrap().recordings.len(), 1);

    let node = diva_domain::Node::new(NodeKind::Instrument, "Drums", 512., 48.);
    let instrument = node.id;
    rt.update(|s, tx| {
        assert!(s.apply(Command::AddNode(node)));
        s.import_sfz(instrument, tx);
    });
    let bank =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds/studio-kit/patch.sfz");
    rt.resolve_file_dialog(Some(bank)).unwrap();
    rt.frame(0.);
    assert!(rt.find("file-working").is_some());
    let dialog = rt.a11y_json();
    assert!(dialog.contains("Preparing instrument…"));
    assert!(!dialog.contains("Preparing recording…"));
    drain(&mut rt);
    assert!(rt.state.project().node(instrument).unwrap().patch.is_some());
}

fn last_peak_clip(rate: u32, frames: u32) -> (Runtime<Workspace>, Id) {
    let (mut rt, player) = draft();
    let dir = tempdir().unwrap();
    let path = dir.path().join("Last peak.wav");
    let size = frames * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(size.to_le_bytes());
    wav.resize(44 + size as usize - 2, 0);
    wav.extend(i16::MAX.to_le_bytes());
    fs::write(&path, wav).unwrap();
    import(&mut rt, player, &path);
    let take = rt.state.project().assets[0].id;
    let clip = draw(&mut rt, player, take, 1., 1.);
    (rt, clip)
}

#[test]
fn audio_player_offset_must_be_inside_the_file_after_rounding_to_nanoseconds() {
    // At 24 kHz, seven frames end at 291666 and two thirds nanoseconds.
    for (rate, frames, valid, nanos, invalid) in [
        (44_100, 44_100, "0.999999999", 999_999_999, "0.9999999999"),
        (24_000, 7, "0.000291666", 291_666, "0.0002916666"),
    ] {
        let (mut rt, clip) = last_peak_clip(rate, frames);
        let player = rt.state.project().audio_placement(clip).unwrap().player;
        let field = format!("source-offset-{player}");
        click(&mut rt, &field);
        enter(&mut rt, valid);
        assert_eq!(
            rt.state
                .project()
                .audio_placement(clip)
                .unwrap()
                .offset_nanos,
            nanos
        );
        let revision = rt.state.session.revision();
        click(&mut rt, &field);
        enter(&mut rt, invalid);
        assert_eq!(
            rt.state
                .project()
                .audio_placement(clip)
                .unwrap()
                .offset_nanos,
            nanos,
            "{invalid} rounds to or past the file end"
        );
        assert_eq!(rt.state.session.revision(), revision);
        assert!(rt.state.notice.is_some());
    }
}

fn clip_has_waveform_pixels(rt: &mut Runtime<Workspace>, id: Id) -> bool {
    let pixels = rt
        .capture_subtree_pixels(&format!("clip-wave-{id}"))
        .unwrap();
    let bytes = pixels.rgba();
    let (rgba, _) = bytes.as_chunks::<4>();
    rgba.iter().any(|pixel| pixel[3] != 0)
}

#[test]
fn audio_player_clip_waveform_ends_at_the_last_frame_of_a_partial_bin() {
    let (mut rt, clip) = last_peak_clip(44_100, 44_100);
    at(
        &mut rt,
        &format!("clip-{clip}"),
        (0.02, 0.5),
        (0.5, 0.),
        false,
    );
    let p = rt.state.project().audio_placement(clip).unwrap();
    assert_eq!(p.offset_nanos, 1_000_000_000);
    assert_eq!(p.duration, Time::new(1, 2));
    let wave = &rt.state.files.dependencies.waveforms[&p.recording];
    assert_ne!(wave.info.frames % wave.frames_per_bin, 0);
    assert!(wave.peaks.last().unwrap()[1] > 0.99);
    let exact = clip_has_waveform_pixels(&mut rt, clip);
    let mut visible = |nanos| {
        rt.update(|s, _| assert!(s.apply(Command::SetRecordingOffset(clip, nanos))));
        rt.frame(0.);
        clip_has_waveform_pixels(&mut rt, clip)
    };
    assert_eq!(
        [
            visible(999_977_324),
            exact,
            visible(1_000_000_001),
            visible(2_000_000_000)
        ],
        [true, false, false, false],
        "last source frame, exclusive end, one nanosecond past, far past"
    );
}

#[test]
fn audio_player_clip_waveform_is_blank_at_file_end_when_frame_conversion_rounds_down() {
    let (mut rt, clip) = last_peak_clip(24_000, 216);
    rt.update(|s, _| assert!(s.apply(Command::SetRecordingOffset(clip, 9_000_000))));
    rt.frame(0.);
    assert!(!clip_has_waveform_pixels(&mut rt, clip));
}

#[test]
fn audio_player_clip_waveform_stays_within_the_file_when_frame_conversion_rounds_up() {
    let (mut rt, clip) = last_peak_clip(24_000, 7);
    assert!(clip_has_waveform_pixels(&mut rt, clip));
}

#[test]
fn audio_loop_selects_a_region_in_native_frames_for_one_recording_and_survives_undo() {
    let (mut rt, player) = draft();
    let (a, b) = pair(&mut rt, player);
    let first = draw(&mut rt, player, a, 0., 2.);
    click(&mut rt, &format!("source-loop-{player}"));
    click(&mut rt, &format!("loop-in-{player}"));
    enter(&mut rt, "200");
    click(&mut rt, &format!("loop-out-{player}"));
    enter(&mut rt, "3000");
    assert!(rt.find(&format!("loop-region-{player}")).is_some());
    let before = rt.state.session.snapshot();
    click(&mut rt, &format!("loop-out-{player}"));
    enter(&mut rt, "199");
    assert_eq!(rt.state.session.snapshot(), before);
    draw(&mut rt, player, b, 3., 1.);
    assert!(rt.find(&format!("loop-region-{player}")).is_none());
    click(&mut rt, &format!("clip-{first}"));
    assert!(rt.find(&format!("loop-region-{player}")).is_some());
    click(&mut rt, &format!("source-loop-{player}"));
    assert!(rt.find(&format!("loop-region-{player}")).is_none());
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert!(rt.find(&format!("loop-region-{player}")).is_some());
}

#[test]
fn audio_loop_keeps_the_chosen_frames_when_the_project_moves() {
    let (mut rt, player) = draft();
    let (take, _) = pair(&mut rt, player);
    let id = draw(&mut rt, player, take, 1., 2.);
    click(&mut rt, &format!("source-loop-{player}"));
    click(&mut rt, &format!("loop-out-{player}"));
    enter(&mut rt, "301");
    click(&mut rt, &format!("loop-seam-{player}"));
    assert!(rt.find(&format!("clip-loop-{id}")).is_some());
    let dir = tempdir().unwrap();
    let mut files = rt.state.files.project.clone();
    files
        .save_as(rt.state.project(), dir.path(), "Portable")
        .unwrap();
    let moved = dir.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    let (files, song) = diva_storage::ProjectFiles::open(&moved).unwrap();
    assert!(files.check(&song).is_ready());
    assert_eq!(song.node(player), rt.state.project().node(player));
}

#[test]
fn audio_warp_first_beat_and_source_bpm_drive_click_length_and_waveforms_independently_of_loop() {
    // At 120 source BPM this is a two-bar phrase after 100 ms of lead-in.
    let (mut rt, first) = last_peak_clip(24_000, 98_400);
    let player = rt.state.project().audio_placement(first).unwrap().player;
    rt.update(|s, _| {
        assert!(s.apply(Command::DeletePlacements(vec![first])));
        assert!(s.apply(Command::SetTempo(100.)));
    });
    rt.frame(0.);
    let warp = format!("source-warp-{player}");
    let beat = format!("warp-first-beat-{player}");
    let bpm = format!("warp-bpm-{player}");
    assert!(rt.find(&warp).is_some());
    click(&mut rt, &bpm);
    enter(&mut rt, "120");
    click(&mut rt, &beat);
    enter(&mut rt, "2400");
    let before = rt.state.session.snapshot();
    click(&mut rt, &beat);
    enter(&mut rt, "98400");
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, &bpm);
    enter(&mut rt, "0");
    assert_eq!(rt.state.session.snapshot(), before);
    click(&mut rt, &warp);
    assert!(rt.find(&format!("warp-marker-{player}")).is_some());
    assert!(rt.find(&format!("loop-region-{player}")).is_none());
    at(
        &mut rt,
        &format!("lane-{player}"),
        (0.1 / 32., 0.5),
        (0., 0.),
        false,
    );
    let clip = rt.state.selected[0];
    assert_eq!(
        rt.state.project().audio_placement(clip).unwrap().duration,
        Time::bars(2)
    );
    assert!(clip_has_waveform_pixels(&mut rt, clip));
    click(&mut rt, &format!("source-offset-{player}"));
    enter(&mut rt, "4");
    assert_eq!(
        rt.state
            .project()
            .audio_placement(clip)
            .unwrap()
            .offset_nanos,
        0
    );
    click(&mut rt, &format!("source-loop-{player}"));
    assert!(rt.find(&format!("clip-loop-{clip}")).is_some());
    click(&mut rt, &warp);
    assert!(rt.find(&format!("warp-marker-{player}")).is_none());
    assert!(rt.find(&format!("clip-loop-{clip}")).is_some());
    click(&mut rt, "undo");
    assert!(rt.find(&format!("warp-marker-{player}")).is_some());
    click(&mut rt, "undo");
    assert!(rt.find(&format!("clip-loop-{clip}")).is_none());
    rt.update(|s, _| assert!(s.apply(Command::SetRecordingOffset(clip, 4_000_000_000))));
    rt.frame(0.);
    assert!(!clip_has_waveform_pixels(&mut rt, clip));
    click(&mut rt, &warp);
    assert!(clip_has_waveform_pixels(&mut rt, clip));
}
