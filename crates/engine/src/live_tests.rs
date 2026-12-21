use crate::{
    Analysis, AudioStatus, DeviceSettings, EngineError, Fault, PatchPaths,
    fixtures::*,
    live::{Action, Controller, Edit},
};
use diva_domain::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use tempfile::tempdir;

struct DetectHeap;
thread_local! { static OBSERVE: Cell<Option<usize>> = const { Cell::new(None) }; }
fn heap_event() {
    let _ = OBSERVE.try_with(|count| {
        if let Some(n) = count.get() {
            count.set(Some(n + 1))
        }
    });
}
// SAFETY: Delegate allocation and deallocation to the same System allocator.
// The counter is a const thread-local with no heap ownership.
unsafe impl GlobalAlloc for DetectHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        heap_event();
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        heap_event();
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static HEAP: DetectHeap = DetectHeap;

pub(crate) fn no_heap(f: impl FnOnce()) {
    OBSERVE.set(Some(0));
    f();
    assert_eq!(
        OBSERVE.replace(None),
        Some(0),
        "Rust allocation or deallocation on render thread"
    );
}

#[test]
fn live_bridge_moves_native_synths_and_retires_off_callback_without_rust_heap_work() {
    let root = tempdir().unwrap();
    let (mut p, osc, inst) = reference();
    let path = collected(&mut p, inst, root.path());
    let patches = PatchPaths::from([(inst, path)]);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Plan);
    ui.action(Action::Analysis(Analysis::All));
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 511];
    no_heap(|| audio.render(&mut out));
    assert!(out.iter().any(|frame| frame[0].abs() > 0.01));
    ui.poll(&mut status);
    assert!(status.playing);
    assert_eq!(status.position, 511. / 96_000.);
    assert_eq!(status.voices[&inst], 1);
    assert_eq!(status.midi[&osc][0].pitch, 60);
    assert!(status.signals[&p.connections[1].id].peak_db[0] > -30.);
    node_mut(&mut p, inst).x = 123.;
    p.connections[1].display = Some(SignalDisplay::Wire);
    p.patterns[0].name = "Only visual".into();
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Visual);
    let master = p.master().id;
    for gain in [-2., -3., -4.] {
        node_mut(&mut p, master)
            .controls
            .insert(Param::Volume, gain);
        assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Gain);
    }
    no_heap(|| audio.render(&mut out));
    assert_eq!(audio.coalesced(), 2);
    ui.poll(&mut status);
    assert!(status.playing);
    assert_eq!(status.voices[&inst], 1);
    p.patterns[0].notes.clear();
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.midi[&osc].is_empty());
    assert!(status.playing);
    p.connections.pop();
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Plan);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(!status.playing);
    assert_eq!(status.position, 1533. / 96_000.);
    assert_eq!(out, [[0.; 2]; 511]);
    ui.clear();
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(status.position, 0.);
    assert!(status.voices.is_empty());
}

#[test]
fn failed_patch_or_validation_never_replaces_the_playing_plan() {
    let root = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let path = collected(&mut p, inst, root.path());
    let good = PatchPaths::from([(inst, path)]);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &good).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 127];
    audio.render(&mut out);
    assert!(ui.update(&p, &PatchPaths::new()).is_err());
    let mut invalid = p.clone();
    invalid.connections[1].to = inst;
    assert!(ui.update(&invalid, &good).is_err());
    audio.render(&mut out);
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    assert!(status.playing);
    assert_eq!(status.position, 254. / 96_000.);
    assert!(out.iter().any(|f| f[0].abs() > 0.01));
}

#[test]
fn transport_actions_and_overflow_have_bounded_recovery_and_silence() {
    let root = tempdir().unwrap();
    let (mut p, osc, inst) = reference();
    let path = collected(&mut p, inst, root.path());
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &PatchPaths::from([(inst, path)])).unwrap();
    ui.action(Action::Seek(Time::new(1, 2)));
    ui.action(Action::Audition(osc, 61, 100));
    let mut out = [[0.; 2]; 128];
    no_heap(|| audio.render(&mut out));
    assert!(out.iter().any(|f| f[0].abs() > 0.01));
    ui.action(Action::Release);
    ui.action(Action::ResetClip);
    no_heap(|| audio.render(&mut out));
    assert_eq!(out, [[0.; 2]; 128]);
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    ui.action(Action::Pause);
    no_heap(|| audio.render(&mut out));
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    assert!(!status.playing);
    assert_eq!(status.position, 48_128. / 96_000.);
    for _ in 0..500 {
        ui.action(Action::Play)
    }
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(!status.playing);
    assert_eq!(out, [[0.; 2]; 128]);
    assert_eq!(status.error, Some(Fault::Overflow.to_string()));
    no_heap(|| audio.render(&mut out));
    assert_eq!(out, [[0.; 2]; 128]);
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.playing && status.error.is_none());
    ui.action(Action::Stop);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(status.position, 0.);
    assert_eq!(status.master.clip, [false, false]);
}

#[test]
fn default_device_settings_follow_system_and_round_trip_locally() {
    let automatic = DeviceSettings::default();
    assert_eq!(
        (
            automatic.id,
            automatic.first_channel,
            automatic.rate,
            automatic.buffer
        ),
        (None, 0, 0, 0)
    );
    let requested = DeviceSettings {
        id: Some("coreaudio:usb".into()),
        first_channel: 2,
        rate: 48_000,
        buffer: 128,
    };
    let json = serde_json::to_string(&requested).unwrap();
    assert_eq!(
        serde_json::from_str::<DeviceSettings>(&json).unwrap(),
        requested
    );
    let _: EngineError = Fault::Overflow.into();
}

#[test]
fn same_path_damage_and_repair_never_reuse_stale_native_sample_data() {
    let dir = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let path = collected(&mut p, inst, dir.path());
    let samples = path.with_file_name("tone.wav");
    let paths = PatchPaths::from([(inst, path)]);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &paths).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 127];
    audio.render(&mut out);
    let peak = |block: &[[f32; 2]]| block.iter().map(|f| f[0].abs()).fold(0., f32::max);
    let original = peak(&out);
    std::fs::write(&samples, b"damaged").unwrap();
    assert!(
        ui.update(&p, &paths).is_err(),
        "an invalidated sample stayed current"
    );
    audio.render(&mut out);
    assert!(
        peak(&out) > original * 0.9,
        "a failed repair interrupted the working plan"
    );
    wave(&samples, 2, 440., 0.06);
    assert_eq!(ui.update(&p, &paths).unwrap(), Edit::Plan);
    ui.action(Action::Stop);
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    assert!((peak(&out) / original - 0.1).abs() < 0.01);
    wave(&samples, 2, 440., 0.3);
    assert_eq!(ui.update(&p, &paths).unwrap(), Edit::Plan);
    ui.action(Action::Stop);
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    assert!((peak(&out) / original - 0.5).abs() < 0.01);
}

#[test]
fn graph_replacement_preserves_same_project_clip_latches_until_stop() {
    let dir = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let path = collected(&mut p, inst, dir.path());
    p.patterns[0].notes[0].velocity = 127;
    wave(&path.with_file_name("tone.wav"), 2, 440., 0.99);
    let paths = PatchPaths::from([(inst, path)]);
    node_mut(&mut p, inst).controls.insert(Param::Volume, 6.);
    p.connections[1].controls.insert(Param::Send, 12.);
    let cable = p.connections[1].id;
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &paths).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 128];
    audio.render(&mut out);
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    assert!(status.master.clip[0] && status.signals[&cable].clip[0]);
    p.nodes
        .push(Node::new(NodeKind::Effect(Effect::Delay), "Unused", 0., 0.));
    ui.update(&p, &paths).unwrap();
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(
        status.master.clip[0] && status.signals[&cable].clip[0],
        "structural pause lost the clip latch"
    );
    ui.action(Action::Stop);
    audio.render(&mut out);
    ui.poll(&mut status);
    assert_eq!(status.master.clip, [false; 2]);
    assert_eq!(status.signals[&cable].clip, [false; 2]);
}

#[test]
fn master_meter_follows_the_audible_master_independent_of_cable_visibility_and_reset() {
    let dir = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let master = p.master().id;
    node_mut(&mut p, master).controls.insert(Param::Volume, -9.);
    let paths = PatchPaths::from([(inst, collected(&mut p, inst, dir.path()))]);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &paths).unwrap();
    ui.action(Action::Analysis(Analysis::Off));
    ui.action(Action::Play);
    let mut out = vec![[0.; 2]; 24000];
    no_heap(|| audio.render(&mut out));
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    let mut check = crate::MasterMeter::new(48000);
    check.push(&out);
    assert_eq!(status.programme, check.reading());
    assert!(status.programme.integrated.is_some());
    ui.action(Action::Pause);
    no_heap(|| audio.render(&mut out[..111]));
    ui.poll(&mut status);
    assert_eq!(status.programme, check.finish());
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out[..111]));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 24111);
    ui.action(Action::ResetMeter);
    no_heap(|| audio.render(&mut out[..3000]));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 3000);
    assert_eq!(status.programme.integrated, None);
    ui.action(Action::Seek(Time::ONE));
    no_heap(|| audio.render(&mut out[..123]));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 123);
    ui.action(Action::Stop);
    no_heap(|| audio.render(&mut out[..123]));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 123);
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out[..512]));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 512);
}

#[test]
fn master_meter_does_not_count_preview_click_or_mixed_preview_tails() {
    let dir = tempdir().unwrap();
    let (mut p, osc, inst) = reference();
    let paths = PatchPaths::from([(inst, collected(&mut p, inst, dir.path()))]);
    p.metronome.enabled = true;
    p.patterns[0].notes.clear();
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&p, &paths).unwrap();
    let mut status = AudioStatus::default();
    let mut out = vec![[0.; 2]; 24000];
    ui.action(Action::Audition(osc, 60, 125));
    no_heap(|| audio.render(&mut out));
    assert!(out.iter().any(|f| f[0].abs() > 0.01));
    ui.poll(&mut status);
    assert_eq!(status.programme, crate::MasterReading::default());
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    assert!(out.iter().any(|f| f[0].abs() > 0.001));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 24000);
    assert_eq!(status.programme.sample_peak_db, [f32::NEG_INFINITY; 2]);
    assert!(status.programme.integrated.is_none());
    ui.action(Action::Audition(osc, 60, 120));
    no_heap(|| audio.render(&mut out));
    assert!(out.iter().any(|f| f[0].abs() > 0.01));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 24000);
    assert!(status.programme_held);
    ui.action(Action::PlayFrom(Time::ONE));
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(status.programme.frames, 24000);
    assert!(!status.programme_held);
    assert_eq!(status.programme.true_peak_db, [f32::NEG_INFINITY; 2]);
}

#[test]
fn master_meter_counts_loop_passes_and_never_changes_the_audio() {
    let dir = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let paths = PatchPaths::from([(inst, collected(&mut p, inst, dir.path()))]);
    p.loop_range.enabled = true;
    p.loop_range.end = Time::new(1, 8);
    let run = |analysis| {
        let (mut ui, mut audio) = Controller::channel(48000).unwrap();
        ui.update(&p, &paths).unwrap();
        ui.action(Action::Analysis(analysis));
        ui.action(Action::PlayFrom(Time::ZERO));
        let mut out = vec![[0.; 2]; 36017];
        no_heap(|| audio.render(&mut out));
        let mut status = AudioStatus::default();
        ui.poll(&mut status);
        assert!(status.programme.integrated.is_some());
        assert_eq!(status.programme.frames, 36017);
        (out, status.programme)
    };
    assert_eq!(run(Analysis::Off), run(Analysis::All));
}
