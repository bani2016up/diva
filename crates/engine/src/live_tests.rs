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
