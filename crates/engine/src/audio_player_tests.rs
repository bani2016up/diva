use crate::{
    Offline, PatchPaths,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
    render::{Plan, Player},
};
use diva_domain::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn marked(
    dir: &Path,
    p: &mut Project,
    paths: &mut PatchPaths,
    name: &str,
    scale: i16,
    frames: u32,
) -> Id {
    let path = dir.join(format!("{name}.wav"));
    let size = frames * 4;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    bytes.extend(24_000_u32.to_le_bytes());
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data");
    bytes.extend(size.to_le_bytes());
    for i in 0..frames {
        let v = scale * (1 + (i % 8000) as i16);
        bytes.extend(v.to_le_bytes());
        bytes.extend((-v).to_le_bytes());
    }
    fs::write(&path, &bytes).unwrap();
    let id = Id::new();
    p.assets.push(Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/{name}.wav"),
        bytes: u64::from(size) + 44,
        checksum: format!("{:x}", Sha256::digest(&bytes)),
        patches: vec![],
    });
    paths.insert(id, path);
    id
}

// At 120 BPM the row plays A for 250 ms, B for 120 ms with 130 ms of silence,
// then A from 100 ms through its 320 ms file end.
pub(crate) fn song(dir: &Path) -> (Project, PatchPaths) {
    let mut p = Project::new("One row");
    p.bpm = 120.;
    let mut paths = PatchPaths::new();
    let a = marked(dir, &mut p, &mut paths, "A", 1, 7680);
    let b = marked(dir, &mut p, &mut paths, "B", -2, 2880);
    let mut player = Node::new(NodeKind::AudioPlayer, "Voice", 0., 0.);
    player.recordings = vec![a, b];
    for (i, key) in [a, b, a].into_iter().enumerate() {
        let mut clip = AudioPlacement::new(player.id, key, Time::new(i as i64, 8), Time::new(1, 8));
        if i == 2 {
            clip.offset_nanos = 100_000_000;
        }
        p.audio_placements.push(clip);
    }
    p.connections
        .push(Connection::new(&player, Port::Out, p.master(), 0));
    p.nodes.push(player);
    p.validate().unwrap();
    (p, paths)
}

fn expected(sample: i32) -> [f32; 2] {
    [sample as f32 / 32768., -sample as f32 / 32768.]
}

#[test]
fn audio_player_reads_a_b_a_at_native_speed_through_seeks_resume_and_loop_wraps() {
    let dir = tempdir().unwrap();
    let (p, paths) = song(dir.path());
    for rate in [44_100, 48_000] {
        let mut player = Player::new(Plan::new(&p, &paths, rate, None).unwrap());
        player.play();
        let mut frames = vec![[f32::NAN; 2]; rate as usize];
        let mut at = 0;
        for size in [1, 37, 128, 1001].into_iter().cycle() {
            let end = (at + size).min(frames.len());
            no_heap(|| player.render(&mut frames[at..end], &mut ()).unwrap());
            at = end;
            if end == frames.len() {
                break;
            }
        }
        let index = |ms: usize| rate as usize * ms / 1000;
        for (ms, v) in [
            (0, 1),
            (100, 2401),
            (250, -2),
            (350, -4802),
            (370, 0),
            (500, 2401),
            (600, 4801),
            (720, 0),
            (750, 0),
        ] {
            assert_eq!(frames[index(ms)], expected(v), "at {ms} ms, rate {rate}");
        }
        player.seek(Time::new(3, 10));
        let mut first = [[0.; 2]; 127];
        player.render(&mut first, &mut ()).unwrap();
        assert_eq!(first, frames[index(600)..][..127]);
        player.pause();
        player.render(&mut first, &mut ()).unwrap();
        assert_eq!(first, [[0.; 2]; 127]);
        player.play();
        player.render(&mut first, &mut ()).unwrap();
        assert_eq!(first, frames[index(600) + 127..][..127]);

        let mut looped = p.clone();
        looped.loop_range = LoopRange {
            enabled: true,
            start: Time::new(3, 10),
            end: Time::new(7, 20),
        };
        let mut player = Player::new(Plan::new(&looped, &paths, rate, None).unwrap());
        player.play();
        let mut repeated = vec![[0.; 2]; 2 * index(100) + 9];
        no_heap(|| player.render(&mut repeated, &mut ()).unwrap());
        let cycle = &frames[index(600)..index(700)];
        for (i, frame) in repeated.iter().enumerate() {
            assert_eq!(*frame, cycle[i % cycle.len()]);
        }

        let mut offline = Offline::new(
            &looped,
            &paths,
            rate,
            Time::new(3, 10),
            Time::new(7, 20),
            0.1,
        )
        .unwrap();
        let mut export = vec![[f32::NAN; 2]; offline.frames() as usize];
        for chunk in export.chunks_mut(511) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(&export[..cycle.len()], cycle);
        assert!(export[cycle.len()..].iter().all(|f| *f == [0.; 2]));
    }
}

#[test]
fn audio_player_score_edits_keep_playing_and_tempo_moves_only_musical_boundaries() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Plan);
    ui.action(Action::PlayFrom(Time::new(1, 8)));
    let mut out = [[0.; 2]; 48];
    no_heap(|| audio.render(&mut out));
    assert_eq!(out[0], expected(-2));
    project.audio_placements[1].recording = project.audio_placements[0].recording;
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    assert_eq!(out[0], expected(25));
    project.bpm = 60.;
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    assert_eq!(out[0], expected(97));
    ui.action(Action::Seek(Time::new(1, 40)));
    no_heap(|| audio.render(&mut out));
    assert_eq!(out[0], expected(2401));
    ui.action(Action::Seek(Time::new(1, 10)));
    no_heap(|| audio.render(&mut out));
    assert_eq!(out, [[0.; 2]; 48]);
}

#[test]
fn audio_player_mute_solo_pre_post_and_downstream_delay_keep_existing_tails() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let id = project.nodes[1].id;
    let second = Node::new(NodeKind::Instrument, "Other", 0., 0.);
    project.nodes.push(second);
    let at_start = |p: &Project| {
        let mut out = [[0.; 2]; 1];
        Offline::new(p, &paths, 48_000, Time::ZERO, Time::ONE, 0.)
            .unwrap()
            .read(&mut out)
            .unwrap();
        out[0]
    };
    project.nodes[2].controls.insert(Param::Solo, 1.);
    assert_eq!(at_start(&project), [0.; 2]);
    project.nodes[1].controls.insert(Param::Solo, 1.);
    project.nodes[1].controls.insert(Param::Volume, -6.);
    assert!(at_start(&project)[0] < expected(1)[0] * 0.51);
    project.connections[0].controls.insert(Param::Tap, 1.);
    assert_eq!(at_start(&project), expected(1));
    project.nodes[1].controls.insert(Param::Mute, 1.);
    assert_eq!(at_start(&project), [0.; 2]);
    project.nodes[1].controls.insert(Param::Mute, 0.);
    let mut delay = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    let delay_id = delay.id;
    delay.sync.remove(&Param::Time);
    delay.controls.insert(Param::Time, 40.);
    delay.controls.insert(Param::Feedback, 0.);
    project.connections[0].to = delay.id;
    project
        .connections
        .push(Connection::new(&delay, Port::Out, project.master(), 0));
    project.nodes.push(delay);
    crate::fixtures::automation(
        &mut project,
        Target::Node(id, Param::Mute),
        &[(Time::ZERO, 0.), (Time::new(1, 200), 1.)],
    );
    let check_tail = |project: &Project, delay_frames: usize, active_frames: usize| {
        let mut offline = Offline::new(
            project,
            &paths,
            48_000,
            Time::ZERO,
            Time::new(1, 100),
            delay_frames as f64 / 48_000. + 0.02,
        )
        .unwrap();
        let mut out = vec![[0.; 2]; offline.frames() as usize];
        offline.read(&mut out).unwrap();
        let end = delay_frames + active_frames;
        assert_eq!(out[delay_frames - 1], [0.; 2]);
        assert_eq!(out[delay_frames], expected(1));
        assert_eq!(out[end - 2], expected(active_frames as i32 / 2));
        assert!(out[end..].iter().all(|f| *f == [0.; 2]));
    };
    check_tail(&project, 1_920, 480);

    crate::fixtures::node_mut(&mut project, delay_id)
        .sync
        .insert(Param::Time, Division::try_from([1, 4]).unwrap());
    check_tail(&project, 24_000, 480);
    project.bpm = 60.;
    check_tail(&project, 48_000, 960);
}

#[test]
fn audio_player_reads_the_end_of_a_long_recording_after_unlink_without_heap_work() {
    let dir = tempdir().unwrap();
    let (mut p, mut paths) = song(dir.path());
    let frames = 120 * 24_000;
    let take = marked(dir.path(), &mut p, &mut paths, "Long", 1, frames);
    p.nodes[1].recordings.push(take);
    p.audio_placements = vec![AudioPlacement::new(
        p.nodes[1].id,
        take,
        Time::ZERO,
        Time::bars(60),
    )];
    p.length = Time::bars(60);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &paths).unwrap();
    drop(dir);
    ui.action(Action::PlayFrom(Time::new(1199, 20)));
    let mut out = [[0.; 2]; 4801];
    no_heap(|| audio.render(&mut out));
    assert_eq!(out[0], expected(5601));
    assert_eq!(out[4798], expected(8000));
    assert_eq!(out[4800], [0.; 2]);
    ui.clear();
    no_heap(|| audio.render(&mut out));
}

#[test]
fn an_offset_at_exact_file_end_is_silent_even_when_seconds_round_down() {
    let dir = tempdir().unwrap();
    let (mut project, mut paths) = song(dir.path());
    let short = marked(dir.path(), &mut project, &mut paths, "End", 1, 216);
    project.nodes[1].recordings.push(short);
    project.audio_placements[0].recording = short;
    project.audio_placements[0].offset_nanos = 9_000_000;
    let mut render = Offline::new(&project, &paths, 48_000, Time::ZERO, Time::ONE, 0.).unwrap();
    let mut out = [[0.; 2]; 2];
    render.read(&mut out).unwrap();
    assert_eq!(out, [[0.; 2]; 2]);
}

#[test]
fn a_clip_starting_at_the_exclusive_export_end_never_leaks_into_a_rounded_window() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let (start, end) = (Time::new(1, 160_000), Time::new(1, 80_000));
    project.audio_placements[0].start = end;
    project.audio_placements[0].duration = Time::new(1, 16);
    let mut render = Offline::new(&project, &paths, 48_000, start, end, 0.).unwrap();
    let mut out = [[0.; 2]; 1];
    assert_eq!(render.read(&mut out).unwrap(), 1);
    assert_eq!(out, [[0.; 2]; 1]);
}

#[test]
fn an_unrenderable_audio_window_fails_preflight_before_replacing_the_playing_score() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    project.length = Time::bars(1_000_000_000_000_000);
    project.audio_placements[2].duration = project.length - project.audio_placements[2].start;
    project.validate().unwrap();
    assert!(matches!(
        Plan::new(&project, &paths, 48_000, None),
        Err(crate::EngineError::Timing)
    ));
    assert!(matches!(
        crate::validate_schedule(&project, 48_000),
        Err(crate::EngineError::Timing)
    ));
}

#[test]
fn audio_player_rejects_mismatched_asset_identity_on_first_load_and_cached_edits() {
    let dir = tempdir().unwrap();
    let (project, paths) = song(dir.path());
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Plan);
    audio.render(&mut [[0.; 2]; 1]);
    for size in [true, false] {
        let mut bad = project.clone();
        if size {
            bad.assets[0].bytes += 1;
        } else {
            bad.assets[0].checksum = "0".repeat(64);
        }
        assert!(
            Plan::new(&bad, &paths, 48_000, None).is_err(),
            "initial load, bad size {size}"
        );
        assert!(
            ui.update(&bad, &paths).is_err(),
            "cached load, bad size {size}"
        );
    }
}

#[test]
fn audio_player_uses_the_native_frame_count_to_snap_a_recording_window() {
    let mut project = Project::new("Clock");
    project.bpm = 120.;
    for sample_rate in [4_000, 44_100, 48_000, 384_004] {
        let mut info = crate::RecordingInfo {
            sample_rate,
            frames: u64::from(sample_rate) * 7 / 4,
            layout: crate::Layout::Stereo,
        };
        assert_eq!(info.snapped_duration(&project, 8).unwrap(), Time::new(7, 8));
        info.frames += 1;
        assert_eq!(info.snapped_duration(&project, 8).unwrap(), Time::ONE);
    }
    project.meter = Meter {
        beats: 7,
        denominator: 8,
    };
    project.bpm = 100.;
    let info = crate::RecordingInfo {
        sample_rate: 48_000,
        frames: 201_600,
        layout: crate::Layout::Mono,
    };
    assert_eq!(info.snapped_duration(&project, 4).unwrap(), Time::bars(2));
    assert!(info.snapped_duration(&project, 0).is_err());
}

fn loop_source(mut p: Project, take: Id, start: u64, end: u64, smooth: bool) -> Project {
    let id = p.audio_placements[0].player;
    let node = p.nodes.iter_mut().find(|n| n.id == id).unwrap();
    let mut raw = serde_json::to_value(&*node).unwrap();
    raw["audioLoops"] = serde_json::json!({take.to_string():{"enabled":true,"start":start,"end":end,"smooth":smooth}});
    *node = serde_json::from_value(raw).unwrap();
    p
}

#[test]
fn audio_loop_fills_two_and_a_half_bars_without_drifting_on_seek_or_export() {
    let dir = tempdir().unwrap();
    let (mut original, mut paths) = song(dir.path());
    let a = marked(dir.path(), &mut original, &mut paths, "One bar", 1, 48000);
    original.audio_placements.truncate(1);
    let id = original.audio_placements[0].player;
    original
        .nodes
        .iter_mut()
        .find(|n| n.id == id)
        .unwrap()
        .recordings
        .push(a);
    original.audio_placements[0].recording = a;
    original.audio_placements[0].duration = Time::new(5, 2);
    let p = loop_source(original.clone(), a, 0, 48000, false);
    for rate in [44_100, 48_000] {
        let n = rate as usize;
        let mut once =
            Offline::new(&original, &paths, rate, Time::ZERO, Time::bars(3), 0.).unwrap();
        let mut data = vec![[0.; 2]; 6 * n];
        once.read(&mut data).unwrap();
        assert!(data[2 * n..].iter().all(|s| *s == [0.; 2]));
        let mut live = Player::new(Plan::new(&p, &paths, rate, None).unwrap());
        live.play();
        let mut audio = vec![[0.; 2]; 6 * n];
        for block in audio.chunks_mut(511) {
            no_heap(|| live.render(block, &mut ()).unwrap());
        }
        assert_eq!(audio[2 * n], expected(1));
        assert!(audio[..2 * n] == audio[2 * n..4 * n]);
        assert!(audio[..n] == audio[4 * n..5 * n]);
        assert!(audio[5 * n..].iter().all(|s| *s == [0.; 2]));
        let mut offline = Offline::new(&p, &paths, rate, Time::ZERO, Time::bars(3), 0.).unwrap();
        for block in data.chunks_mut(73) {
            assert_eq!(offline.read(block).unwrap(), block.len());
        }
        assert!(audio == data);
        live.seek(Time::new(7, 4));
        let mut section = [[0.; 2]; 301];
        live.render(&mut section, &mut ()).unwrap();
        assert_eq!(section, data[7 * n / 2..][..301]);
    }
}

#[test]
fn audio_loop_nonzero_start_wraps_interpolation_and_offset_but_only_on_one_recording() {
    let dir = tempdir().unwrap();
    let (p, paths) = song(dir.path());
    let take = p.audio_placements[0].recording;
    let cycle = loop_source(p.clone(), take, 7, 10, false);
    let mut offline = Offline::new(&cycle, &paths, 48000, Time::ZERO, Time::ONE, 0.).unwrap();
    let mut data = vec![[0.; 2]; 96000];
    offline.read(&mut data).unwrap();
    assert_eq!(
        data[..7],
        [
            expected(8),
            [8.5 / 32768., -8.5 / 32768.],
            expected(9),
            [9.5 / 32768., -9.5 / 32768.],
            expected(10),
            expected(9),
            expected(8)
        ]
    );
    assert_eq!(data[12000], expected(-2));
    assert_eq!(data[24000], expected(8));
    let invalid = loop_source(p, take, 7, 7681, false);
    assert!(Offline::new(&invalid, &paths, 48000, Time::ZERO, Time::ONE, 0.).is_err());
}

#[test]
fn audio_loop_trims_keep_phase_and_transport_wraps_restart_inside_the_cycle() {
    let dir = tempdir().unwrap();
    let (mut original, paths) = song(dir.path());
    original.audio_placements.truncate(1);
    let clip = original.audio_placements[0].clone();
    let mut s = Session::new(loop_source(original, clip.recording, 100, 337, false)).unwrap();
    s.execute(Command::Trim(clip.id, Time::new(1, 20), Time::new(1, 10)))
        .unwrap();
    let mut trimmed = s.project().clone();
    let mut frames = vec![[f32::NAN; 2]; 12000];
    let mut player = Player::new(Plan::new(&trimmed, &paths, 48000, None).unwrap());
    player.play();
    no_heap(|| player.render(&mut frames, &mut ()).unwrap());
    assert_eq!(frames[4799], [0.; 2]);
    assert_eq!(frames[4800], expected(101 + 2400 % 237));
    assert_ne!(frames[9599], [0.; 2]);
    assert_eq!(frames[9600], [0.; 2]);
    trimmed.loop_range = LoopRange {
        enabled: true,
        start: Time::new(3, 40),
        end: Time::new(1, 10),
    };
    let mut wrap = Player::new(Plan::new(&trimmed, &paths, 48000, None).unwrap());
    wrap.play();
    let mut repeated = vec![[0.; 2]; 4999];
    no_heap(|| wrap.render(&mut repeated, &mut ()).unwrap());
    assert!(
        repeated
            .iter()
            .enumerate()
            .all(|(i, &s)| s == frames[7200 + i % 2400])
    );
}

#[test]
fn audio_loop_optional_smoothing_preserves_period_and_the_body_of_a_sustained_signal() {
    let dir = tempdir().unwrap();
    let (p, paths) = song(dir.path());
    let take = p.audio_placements[0].recording;
    let mut samples = [[0.; 2]; 600];
    for smooth in [false, true] {
        let project = loop_source(p.clone(), take, 7000, 7280, smooth);
        let mut offline = Offline::new(&project, &paths, 48000, Time::ZERO, Time::ONE, 0.).unwrap();
        offline.read(&mut samples).unwrap();
        assert_eq!(samples[0], if smooth { [0.; 2] } else { expected(7001) });
        assert_eq!(samples[200], expected(7101));
        assert_eq!(samples[558], if smooth { [0.; 2] } else { expected(7280) });
        assert_eq!(samples[..40], samples[560..]);
    }
}

mod warp;
