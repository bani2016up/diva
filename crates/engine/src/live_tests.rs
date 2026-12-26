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
    // The following score supersedes the pending gain and must release the held note.
    node_mut(&mut p, master).controls.insert(Param::Volume, -5.);
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Gain);
    p.patterns[0].notes.clear();
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    assert!(status.midi[&osc].is_empty());
    assert_eq!(audio.coalesced(), 3);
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
fn live_effect_lanes_match_offline_audio_without_callback_allocation() {
    let dir = tempdir().unwrap();
    let (mut original, _, inst) = reference();
    let patches = PatchPaths::from([(inst, collected(&mut original, inst, dir.path()))]);
    let render = |project: &Project, size: usize| {
        let mut offline =
            crate::Offline::new(project, &patches, 48_000, Time::ZERO, Time::new(1, 32), 0.)
                .unwrap();
        let mut output = vec![[0.; 2]; 3000];
        for chunk in output.chunks_mut(size) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        output
    };
    let dry = render(&original, 128);
    assert!(dry.iter().any(|frame| frame[0].abs() > 0.01));
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let mut p = original.clone();
        let mut fx = Node::new(kind, "Shelves", 0., 0.);
        let id = fx.id;
        let mut low = EqBand::default();
        let mut high = EqBand::default();
        low.controls.insert(Param::Frequency, 200.);
        high.controls.insert(Param::Frequency, 8000.);
        high.controls.insert(Param::Gain, -4.);
        let target = Target::Band(id, low.id, Param::Gain);
        fx.bands.extend([high, low]);
        p.connections.pop();
        let port = if kind == NodeKind::Splitter {
            Port::A
        } else {
            Port::Out
        };
        p.connections.extend([
            Connection::new(p.node(inst).unwrap(), Port::Out, &fx, 0),
            Connection::new(&fx, port, p.master(), 0),
        ]);
        p.nodes.push(fx);
        let at = |frame| Time::new(frame, 96000);
        automation(&mut p, target, &[(Time::ZERO, -7.), (at(1900), 8.)]);
        automation(
            &mut p,
            Target::Node(id, Param::ShelfFrequency),
            &[(Time::ZERO, 300.), (at(2400), 8000.)],
        );
        automation(
            &mut p,
            Target::Node(id, Param::Bypass),
            &[(Time::ZERO, 0.), (at(1700), 1.), (at(2400), 0.)],
        );
        if kind == NodeKind::Splitter {
            automation(
                &mut p,
                Target::Node(id, Param::Effect),
                &[(Time::ZERO, 0.), (at(630), 4.), (at(900), 0.)],
            );
            let mut sum = p.clone();
            sum.connections.push(Connection::new(
                sum.node(id).unwrap(),
                Port::B,
                sum.master(),
                0,
            ));
            for (frame, input) in render(&sum, 128).iter().flatten().zip(dry.iter().flatten()) {
                assert!((frame - input).abs() < 1e-6);
            }
        }
        let expected = render(&p, 128);
        assert_ne!(expected[..600], dry[..600]);
        assert_eq!(expected[1700..2400], dry[1700..2400]);
        for block in [31, 128, 511] {
            let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
            assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Plan);
            ui.action(Action::Play);
            let mut output = vec![[0.; 2]; expected.len()];
            for samples in output.chunks_mut(block) {
                no_heap(|| audio.render(samples));
            }
            // The upstream SFZ voice must see the same block boundaries in both paths.
            let equivalent = render(&p, block);
            for (live, offline) in output.iter().flatten().zip(equivalent.iter().flatten()) {
                assert!(
                    (live - offline).abs() < 1e-6,
                    "{kind:?} · {block} · {live} vs {offline}"
                );
            }
            let mut edited = p.clone();
            for db in [1., 3., 6.] {
                node_mut(&mut edited, id).bands[0]
                    .controls
                    .insert(Param::Gain, db);
                assert_eq!(ui.update(&edited, &patches).unwrap(), Edit::Gain);
                assert!(crate::same_schedule(&p, &edited));
            }
            no_heap(|| audio.render(&mut output[..block]));
            assert_eq!(audio.coalesced(), 2);
            for value in [Some(-3.), Some(4.), None] {
                let previous = edited.clone();
                edited.curves[0].override_value = value;
                assert_eq!(ui.update(&edited, &patches).unwrap(), Edit::Gain);
                assert!(crate::same_schedule(&previous, &edited));
            }
            no_heap(|| audio.render(&mut output[..block]));
            assert_eq!(audio.coalesced(), 4);
            let mut status = AudioStatus::default();
            ui.poll(&mut status);
            assert!(status.playing && status.error.is_none());
            node_mut(&mut edited, id).bands.remove(0);
            assert_eq!(ui.update(&edited, &patches).unwrap(), Edit::Score);
            ui.action(Action::PlayFrom(Time::ZERO));
            no_heap(|| audio.render(&mut output[..block]));
            assert_eq!(output[..block], render(&edited, block)[..block]);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PendingGain {
    ResumeBand,
    ResumeAll,
    ChangeFrequencyThenResumeBand,
    ChangeFrequencyThenResumeAll,
    UndoRedo,
}

fn check_pending_band_override(kind: NodeKind, action: PendingGain) {
    use PendingGain::*;
    let resume_all = matches!(action, ResumeAll | ChangeFrequencyThenResumeAll | UndoRedo);
    let change_frequency = matches!(
        action,
        ChangeFrequencyThenResumeBand | ChangeFrequencyThenResumeAll
    );
    let dir = tempdir().unwrap();
    let (mut project, instrument, frequency) =
        crate::render_tests::shelf_project(kind, true, 20., 0.);
    let paths = PatchPaths::from([(instrument, collected(&mut project, instrument, dir.path()))]);
    let fx = project.node(frequency.owner()).unwrap();
    let gain = Target::Band(fx.id, fx.bands[0].id, Param::Gain);
    let at = |frame| Time::new(frame, 96_000);
    automation(
        &mut project,
        gain,
        &[(at(16), 0.), (at(136), 9.), (at(256), 0.)],
    );

    let shelf = Target::Node(frequency.owner(), Param::ShelfFrequency);
    if resume_all || change_frequency {
        // The main shelf is flat, so releasing its override should leave the signal unchanged.
        automation(&mut project, shelf, &[(Time::ZERO, 5000.)]);
    }

    // Give the sampler identical block boundaries in the untouched reference.
    let mut reference =
        crate::Offline::new(&project, &paths, 48_000, Time::ZERO, at(257), 0.).unwrap();
    let mut expected = [[0.; 2]; 257];
    assert_eq!(reference.read(&mut expected[..16]).unwrap(), 16);
    assert_eq!(reference.read(&mut expected[16..]).unwrap(), 241);
    assert!(reference.peak() > 0.1);

    let mut session = Session::new(project).unwrap();
    if resume_all {
        session.execute(Command::SetValue(shelf, 301.)).unwrap();
    }
    if action == UndoRedo {
        session.execute(Command::SetValue(gain, -3.)).unwrap();
        session.execute(Command::ResumeAutomation(None)).unwrap();
    }
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(session.project(), &paths).unwrap();
    ui.action(Action::Play);
    let mut actual = [[0.; 2]; 257];
    no_heap(|| audio.render(&mut actual[..16]));
    if action == UndoRedo {
        let before = session.snapshot();
        assert!(session.undo());
        assert_eq!(ui.update(session.project(), &paths).unwrap(), Edit::Score);
        assert!(session.redo());
        assert_eq!(ui.update(session.project(), &paths).unwrap(), Edit::Score);
        assert_eq!(session.snapshot(), before);
    } else {
        session.execute(Command::SetValue(gain, -3.)).unwrap();
        assert_eq!(ui.update(session.project(), &paths).unwrap(), Edit::Gain);
        if change_frequency {
            session.execute(Command::SetValue(shelf, 700.)).unwrap();
            assert_eq!(ui.update(session.project(), &paths).unwrap(), Edit::Score);
        }
        let target = if resume_all { None } else { Some(gain) };
        session.execute(Command::ResumeAutomation(target)).unwrap();
        assert_eq!(
            ui.update(session.project(), &paths).unwrap(),
            if resume_all { Edit::Score } else { Edit::Gain }
        );
    }
    no_heap(|| audio.render(&mut actual[16..]));
    for (frame, (live, offline)) in actual.iter().zip(&expected).enumerate() {
        for (a, b) in live.iter().zip(offline) {
            assert!(
                (a - b).abs() < 1e-6,
                "{kind:?} {action:?} frame {frame}: {a} vs {b}"
            );
        }
    }
    assert_eq!(audio.coalesced(), u64::from(action != UndoRedo));
}

#[test]
fn pending_eq_band_override_and_resume_preserve_the_scheduled_peak() {
    check_pending_band_override(NodeKind::Effect(Effect::Eq), PendingGain::ResumeBand);
}

#[test]
fn pending_splitter_band_override_and_resume_preserve_the_scheduled_peak() {
    check_pending_band_override(NodeKind::Splitter, PendingGain::ResumeBand);
}

#[test]
fn resume_all_preserves_the_eq_peak_after_a_pending_band_override() {
    check_pending_band_override(NodeKind::Effect(Effect::Eq), PendingGain::ResumeAll);
}

#[test]
fn resume_all_preserves_the_splitter_peak_after_a_pending_band_override() {
    check_pending_band_override(NodeKind::Splitter, PendingGain::ResumeAll);
}

#[test]
fn undo_redo_between_blocks_preserves_the_eq_peak() {
    check_pending_band_override(NodeKind::Effect(Effect::Eq), PendingGain::UndoRedo);
}

#[test]
fn undo_redo_between_blocks_preserves_the_splitter_peak() {
    check_pending_band_override(NodeKind::Splitter, PendingGain::UndoRedo);
}

#[test]
fn changing_frequency_before_resuming_the_band_preserves_automation() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        check_pending_band_override(kind, PendingGain::ChangeFrequencyThenResumeBand);
    }
}

#[test]
fn changing_frequency_before_resuming_all_preserves_automation() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        check_pending_band_override(kind, PendingGain::ChangeFrequencyThenResumeAll);
    }
}

#[test]
fn coalescing_preserves_non_gain_edits_and_stops_at_transport_and_graph_changes() {
    let dir = tempdir().unwrap();
    let (mut project, instrument, frequency) =
        crate::render_tests::shelf_project(NodeKind::Effect(Effect::Eq), true, 20., 0.);
    let paths = PatchPaths::from([(instrument, collected(&mut project, instrument, dir.path()))]);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    ui.update(&project, &paths).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 16];
    no_heap(|| audio.render(&mut out));

    let mut edit = |key, value| {
        node_mut(&mut project, frequency.owner()).bands[0]
            .controls
            .insert(key, value);
        ui.update(&project, &paths).unwrap()
    };
    assert_eq!(edit(Param::Frequency, 100.), Edit::Score);
    assert_eq!(edit(Param::Frequency, 400.), Edit::Score);
    assert_eq!(edit(Param::Gain, 3.), Edit::Gain);
    ui.action(Action::Pause);
    node_mut(&mut project, frequency.owner()).bands[0]
        .controls
        .insert(Param::Gain, 6.);
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Gain);
    node_mut(&mut project, frequency.owner()).bands.clear();
    assert_eq!(ui.update(&project, &paths).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out));
    assert_eq!(audio.coalesced(), 1);
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    assert!(!status.playing && status.error.is_none());
}

#[test]
fn band_gain_allows_preflight_reuse_but_frequency_and_point_edits_do_not() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut original, _, frequency) = crate::render_tests::shelf_project(kind, true, 20., 0.);
        let id = frequency.owner();
        let gain = Target::Band(id, original.node(id).unwrap().bands[0].id, Param::Gain);
        automation(
            &mut original,
            gain,
            &[(Time::ZERO, 0.), (Time::new(1, 2), 9.)],
        );
        let mut pending = original.clone();
        pending.curves[0].override_value = Some(-3.);
        assert!(crate::same_schedule(&original, &pending));
        assert!(crate::same_schedule(&pending, &original));

        let mut frequency_edit = pending.clone();
        node_mut(&mut frequency_edit, id).bands[0]
            .controls
            .insert(Param::Frequency, 1000.);
        assert!(!crate::same_schedule(&original, &frequency_edit));
        pending.curves[0].points[1].value = 6.;
        assert!(!crate::same_schedule(&original, &pending));
    }
}

#[test]
fn extending_a_shared_pattern_never_repeats_added_notes_in_shorter_live_uses() {
    let dir = tempdir().unwrap();
    let (mut project, osc, instrument) = reference();
    project.length = Time::bars(8);
    project.loop_range.enabled = false;
    project.placements[1].start = Time::bars(4);
    let path = collected(&mut project, instrument, dir.path());
    let patches = PatchPaths::from([(instrument, path)]);
    let first = project.placements[0].id;
    let pattern = project.patterns[0].id;
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut session = Session::new(project).unwrap();
    ui.update(session.project(), &patches).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 512];
    audio.render(&mut out);
    session
        .execute(Command::Trim(first, Time::ZERO, Time::bars(3)))
        .unwrap();
    session
        .execute(Command::AddNote(
            pattern,
            Note::new(60, Time::bars(2), Time::new(1, 4), 110),
        ))
        .unwrap();
    assert_eq!(ui.update(session.project(), &patches).unwrap(), Edit::Score);
    let mut status = AudioStatus::default();
    for (bar, audible) in [(2, true), (6, false)] {
        ui.action(Action::Seek(Time::bars(bar)));
        no_heap(|| audio.render(&mut out));
        ui.poll(&mut status);
        assert!(status.playing);
        assert_eq!(out.iter().any(|frame| frame[0].abs() > 0.01), audible);
        assert_eq!(status.midi[&osc].len(), usize::from(audible));
    }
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
    for _ in 0..3 {
        ui.poll(&mut status);
        assert_eq!(status.programme, crate::MasterReading::default());
    }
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
    ui.action(Action::ResetMeter);
    ui.action(Action::ResetMeter);
    ui.poll(&mut status);
    assert_eq!(status.programme, crate::MasterReading::default());
    no_heap(|| audio.render(&mut out[..123]));
    ui.poll(&mut status);
    assert_eq!(status.programme, crate::MasterReading::default());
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

#[test]
fn master_meter_callback_budget_and_hidden_panel_sample_parity() {
    // Diagnostic wall times, not a deadline assertion on shared CI runners.
    let dir = tempdir().unwrap();
    let (mut p, _, inst) = reference();
    let paths = PatchPaths::from([(inst, collected(&mut p, inst, dir.path()))]);
    let run = |analysis| {
        let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
        ui.update(&p, &paths).unwrap();
        ui.action(Action::Analysis(analysis));
        ui.action(Action::Play);
        let mut output = vec![[0.; 2]; 512 * 128];
        let mut times = [0_u128; 512];
        for (samples, ns) in output.as_chunks_mut::<128>().0.iter_mut().zip(&mut times) {
            let start = std::time::Instant::now();
            no_heap(|| audio.render(samples));
            *ns = start.elapsed().as_nanos();
        }
        let mut status = AudioStatus::default();
        ui.poll(&mut status);
        assert_eq!(status.programme.frames, output.len() as u64);
        times.sort_unstable();
        let missed = times
            .iter()
            .filter(|ns| **ns * 48_000 > 128_000_000_000)
            .count();
        eprintln!(
            "Master {analysis:?}, 48 kHz, 128 frames, 512 blocks. p50 {} ns, p99 {} ns, max {} ns, over budget {missed}",
            times[255], times[506], times[511]
        );
        (output, status.programme)
    };
    let (off, meter) = run(Analysis::Off);
    let (all, other) = run(Analysis::All);
    assert_eq!(meter, other);
    assert!(off == all);
}

#[test]
fn midi_splitter_closing_the_audition_path_clears_the_scope_and_spectrum() {
    let dir = tempdir().unwrap();
    let (mut p, osc, inst) = reference();
    let path = collected(&mut p, inst, dir.path());
    let patches = PatchPaths::from([(inst, path)]);
    let mut split = Node::new(NodeKind::Splitter, "Gates", 0., 0.);
    let group = MidiGroup::new("C", vec![PitchRange::one(60)]);
    let (id, port) = (split.id, Port::MidiGroup(group.id));
    split.midi_split = MidiSplit {
        enabled: true,
        groups: vec![group],
    };
    p.connections.retain(|c| c.from != osc);
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &split, 0),
        Connection::new(&split, port, p.node(inst).unwrap(), 0),
    ]);
    p.nodes.push(split);
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    ui.update(&p, &patches).unwrap();
    ui.action(Action::Analysis(Analysis::All));
    ui.action(Action::Audition(osc, 60, 100));
    let mut buf = [[0.; 2]; 512];
    for _ in 0..12 {
        no_heap(|| audio.render(&mut buf));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while status.master.spectrum_db.is_empty() {
        assert!(std::time::Instant::now() < deadline, "no audition spectrum");
        ui.poll(&mut status);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    assert!(!status.master.waveform.is_empty());
    node_mut(&mut p, id).midi_split.groups[0].ranges[0] = PitchRange::one(61);
    assert_eq!(ui.update(&p, &patches).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut buf));
    ui.poll(&mut status);
    assert!(buf.iter().all(|s| *s == [0., 0.]));
    assert!(status.master.spectrum_db.is_empty() && status.master.waveform.is_empty());
}

mod phrase;

#[test]
fn automation_write_clock_tracks_unpolled_audio_callbacks_and_discontinuities() {
    let (mut ui, mut audio) = Controller::channel(48000).unwrap();
    let mut p = Project::new("Clock");
    p.bpm = 120.;
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ONE,
        end: Time::new(97, 96),
    };
    ui.update(&p, &PatchPaths::default()).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 1000];
    no_heap(|| audio.render(&mut out[..300]));
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    let clock = status.capture_clock.unwrap();
    let a = clock.read().unwrap();
    assert_eq!(a.frame, 96300);
    // No UI event or worker poll for the next five complete passes.
    for _ in 0..5 {
        no_heap(|| audio.render(&mut out));
    }
    no_heap(|| audio.render(&mut out[..10]));
    let b = clock.read().unwrap();
    assert_eq!(b.frame, 96310);
    assert_eq!(b.elapsed - a.elapsed, 5010);
    assert_eq!(b.run, a.run);
    ui.action(Action::Seek(Time::ONE));
    no_heap(|| audio.render(&mut out[..10]));
    assert_ne!(clock.read().unwrap().run, b.run);
    ui.action(Action::Pause);
    no_heap(|| audio.render(&mut out[..10]));
    assert!(clock.read().is_none());
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out[..10]));
    assert!(clock.read().is_some());
    drop(audio);
    assert!(
        clock.read().is_none(),
        "retired output stops publishing immediately"
    );
}

#[test]
fn automation_write_monitoring_and_commit_share_the_playing_clock_across_a_partial_loop() {
    let (mut ui, mut audio) = Controller::channel(48_000).unwrap();
    let mut p = Project::new("Wrap");
    p.bpm = 120.;
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 96),
    };
    let target = Target::Node(p.master().id, Param::Volume);
    let paths = PatchPaths::default();
    let mut session = Session::new(p).unwrap();
    ui.update(session.project(), &paths).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 840];
    no_heap(|| audio.render(&mut out));
    let mut status = AudioStatus::default();
    ui.poll(&mut status);
    let clock = status.capture_clock.unwrap();
    let start = clock.read().unwrap();
    let mut take = crate::AutomationTake::begin(session.project(), target, start, -6.).unwrap();
    for (db, frames) in [(-6., 100), (-12., 120)] {
        let stamp = clock.read().unwrap();
        take.push(stamp, db).unwrap();
        let preview = session.prepare(Command::SetValue(target, db)).unwrap();
        assert_eq!(ui.update(preview.project(), &paths).unwrap(), Edit::Gain);
        no_heap(|| audio.render(&mut out[..frames]));
    }
    let release = clock.read().unwrap();
    assert_eq!(release.frame, 60);
    assert_eq!(release.run, start.run);
    session.execute(take.finish(release).unwrap()).unwrap();
    let recorded = session.project();
    for (frame, db) in [
        (0, -12.),
        (59, -12.),
        (60, 0.),
        (839, 0.),
        (840, -6.),
        (890, -9.),
        (940, -12.),
        (999, -12.),
        (1000, 0.),
    ] {
        assert_eq!(
            recorded.value(target, Time::new(frame, 96000)),
            Some(db),
            "{frame}"
        );
    }
    assert_eq!(ui.update(recorded, &paths).unwrap(), Edit::Score);
    no_heap(|| audio.render(&mut out[..32]));
    let after = clock.read().unwrap();
    assert_eq!((after.run, after.frame), (start.run, 92));
    assert!(session.undo() && !session.can_undo());
}
