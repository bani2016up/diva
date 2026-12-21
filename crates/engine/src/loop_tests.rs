use crate::{
    AudioStatus, Offline, PatchPaths,
    fixtures::reference,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
};
use diva_domain::*;

fn bounds(a: i64, b: i64) -> LoopRange {
    LoopRange {
        start: Time::new(a, 1_000_000),
        end: Time::new(b, 1_000_000),
        enabled: true,
    }
}

#[test]
fn preflight_uses_absolute_frame_boundaries_at_the_current_rate_and_tempo() {
    let mut p = Project::new("Fractional boundaries");
    p.bpm = 124.;
    for (a, b, playable) in [(0, 1, false), (0, 6, true), (3, 6, true), (6, 12, false)] {
        p.loop_range = bounds(a, b);
        assert_eq!(crate::validate_schedule(&p, 48_000).is_ok(), playable);
        p.loop_range.enabled = false;
        crate::validate_schedule(&p, 48_000).unwrap();
    }
    p.loop_range = bounds(0, 1);
    for rate in [8_000, 44_100, 48_000, 96_000, 192_000, 384_000] {
        assert_eq!(crate::validate_schedule(&p, rate).is_ok(), rate == 384_000);
    }
    p.loop_range = bounds(0, 6);
    p.bpm = 240.;
    assert!(crate::validate_schedule(&p, 48_000).is_err());
    p.bpm = 124.;
    p.meter = Meter {
        beats: 3,
        denominator: 8,
    };
    assert!(crate::validate_schedule(&p, 48_000).is_err());
}

#[test]
fn rejected_activation_or_graph_refresh_preserves_the_working_transport() {
    let (mut p, osc, _) = reference();
    p.bpm = 124.;
    let patches = PatchPaths::new();
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    let mut out = [[0.; 2]; 127];
    p.loop_range = bounds(0, 1);
    p.loop_range.enabled = false;
    control.update(&p, &patches).unwrap();
    control.action(Action::Play);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing);
    assert_eq!(status.midi[&osc][0].pitch, 60);
    p.loop_range.enabled = true;
    for structural in [false, true] {
        let mut candidate = p.clone();
        if structural {
            candidate.connections.pop();
        }
        let error = control.update(&candidate, &patches).unwrap_err();
        let before = status.position;
        no_heap(|| callback.render(&mut out));
        control.poll(&mut status);
        assert!(status.playing && status.position > before);
        assert_eq!(status.midi[&osc][0].pitch, 60);
        assert!(error.to_string().contains("Loop"), "{error}");
    }
    p.loop_range = bounds(3, 6);
    assert_eq!(control.update(&p, &patches).unwrap(), Edit::Score);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing && status.position == 0.);
    p.bpm = 240.;
    assert!(control.update(&p, &patches).is_err());
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing && status.position == 0.);
}

#[test]
fn disabling_repairs_an_unrepresentable_loop_without_blocking_a_custom_export() {
    let mut p = Project::new("One short loop");
    p.loop_range = bounds(0, 1);
    let patches = PatchPaths::new();
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    let mut out = [[f32::NAN; 2]; 63];
    let error = control.update(&p, &patches).unwrap_err();
    control.action(Action::Play);
    no_heap(|| callback.render(&mut out));
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    assert!(!status.playing);
    assert_eq!(out, [[0.; 2]; 63]);
    for (start, end) in [(Time::ZERO, p.length), (Time::ONE, Time::bars(2))] {
        let mut wav = Offline::new(&p, &patches, 48_000, start, end, 0.).unwrap();
        assert_eq!(wav.read(&mut out).unwrap(), out.len());
    }
    p.loop_range.enabled = false;
    control.update(&p, &patches).unwrap();
    control.action(Action::Play);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing && status.position > 0.);
    assert!(error.to_string().contains("Loop"), "{error}");
}

fn repeated_chord(pitches: u8, frames: i64) -> Project {
    let (mut p, _, _) = reference();
    p.placements.truncate(1);
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(frames, 96_000),
    };
    p.patterns[0].notes = (0..pitches)
        .map(|pitch| Note::new(pitch, Time::ZERO, Time::new(1, 4), 80))
        .collect();
    p
}

#[test]
fn repeated_attacks_and_forced_releases_share_one_preflight_budget() {
    let patches = PatchPaths::new();
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    let mut status = AudioStatus::default();
    let mut out = [[0.; 2]; 128];
    // Two tracks (Instrument, visible MIDI) × two transitions × 8 × 128 = 4096.
    for p in [repeated_chord(8, 1), repeated_chord(128, 16)] {
        crate::validate_schedule(&p, 48_000).unwrap();
        control.update(&p, &patches).unwrap();
        control.action(Action::Play);
        no_heap(|| callback.render(&mut out));
        control.poll(&mut status);
        assert!(status.playing && status.position == 0.);
    }
    for mut p in [
        repeated_chord(9, 1),
        repeated_chord(33, 1),
        repeated_chord(128, 15),
    ] {
        assert!(matches!(
            control.update(&p, &patches),
            Err(crate::EngineError::Density { limit: 4096 })
        ));
        assert!(matches!(
            crate::validate_schedule(&p, 48_000),
            Err(crate::EngineError::Density { limit: 4096 })
        ));
        no_heap(|| callback.render(&mut out));
        control.poll(&mut status);
        assert!(status.playing && status.position == 0.);
        let mut wav = Offline::new(&p, &patches, 48_000, Time::ZERO, p.length, 0.).unwrap();
        assert_eq!(wav.read(&mut out).unwrap(), out.len());
        p.loop_range.enabled = false;
        crate::validate_schedule(&p, 48_000).unwrap();
        control.update(&p, &patches).unwrap();
        control.action(Action::Play);
        no_heap(|| callback.render(&mut out));
        control.poll(&mut status);
        assert!(status.playing && status.position > 0.);
        control.update(&repeated_chord(8, 1), &patches).unwrap();
        control.action(Action::Play);
        no_heap(|| callback.render(&mut out));
    }
}

#[test]
fn wrapped_remainder_shares_the_inclusive_4096_transition_limit() {
    // At 512 frames there is no complete cycle. The final and first frame
    // clusters become adjacent at a wrap but are far apart on the timeline.
    let mut frames = vec![100; 2048];
    frames.extend([611; 2048]);
    crate::schedule::check_loop_density(&frames, (100, 612), 0).unwrap();
    frames.push(612); // Exclusive end. It will never fire.
    crate::schedule::check_loop_density(&frames, (100, 612), 0).unwrap();
    assert!(matches!(
        crate::schedule::check_loop_density(&frames, (100, 612), 1),
        Err(crate::EngineError::Density { limit: 4096 })
    ));
    // Two full 60-frame cycles plus an 8-frame remainder. One transition at
    // offset 7 after the wrap takes the final cluster over budget.
    let mut frames = vec![6; 682];
    frames.extend([59; 683]); // 1365 × 3 = 4095
    crate::schedule::check_loop_density(&frames, (0, 60), 0).unwrap();
    frames.insert(682, 7); // preceding 59 to 7 now spans 9 frames, so 4097
    assert!(crate::schedule::check_loop_density(&frames, (0, 60), 0).is_err());
}

#[test]
fn disabled_bounds_do_not_hide_an_overloaded_linear_schedule() {
    let (mut p, osc, _) = reference();
    p.loop_range = bounds(0, 1);
    p.loop_range.enabled = false;
    p.placements.truncate(1);
    p.patterns[0].notes = (0..1025)
        .map(|n| Note::new(60, Time::new(n, 96_000_000), Time::new(1, 96_000_000), 80))
        .collect();
    p.validate().unwrap();
    let mut without_use = p.clone();
    without_use.placements.clear();
    crate::validate_schedule(&without_use, 48_000).unwrap();
    let mut muted = p.clone();
    crate::fixtures::node_mut(&mut muted, osc)
        .controls
        .insert(Param::Mute, 1.);
    crate::validate_schedule(&muted, 48_000).unwrap();
    assert!(matches!(
        crate::validate_schedule(&p, 48_000),
        Err(crate::EngineError::Density { limit: 4096 })
    ));
    p.patterns[0].notes.pop();
    crate::validate_schedule(&p, 48_000).unwrap();
}

#[test]
fn reuse_a_preflight_for_visual_and_gain_edits_only() {
    let (p, osc, instrument) = reference();
    crate::validate_schedule(&p, 48_000).unwrap();
    let mut gain = p.clone();
    gain.patterns[0].name.push('!');
    crate::fixtures::node_mut(&mut gain, osc).x += 10.;
    assert!(crate::same_schedule(&p, &gain));
    gain.connections[1].controls.insert(Param::Send, -12.);
    crate::fixtures::node_mut(&mut gain, instrument)
        .controls
        .insert(Param::Volume, -6.);
    assert!(crate::same_schedule(&p, &gain));

    let mut next = p.clone();
    next.patterns[0].notes.clear();
    assert!(!crate::same_schedule(&p, &next));
    let mut next = p.clone();
    next.bpm = 200.;
    assert!(!crate::same_schedule(&p, &next));
    let mut next = p.clone();
    next.loop_range.enabled = !p.loop_range.enabled;
    assert!(!crate::same_schedule(&p, &next));
    let mut next = p.clone();
    crate::fixtures::node_mut(&mut next, osc)
        .controls
        .insert(Param::Mute, 1.);
    assert!(!crate::same_schedule(&p, &next));
    let mut next = p.clone();
    let dir = tempfile::tempdir().unwrap();
    crate::fixtures::collected(&mut next, instrument, dir.path());
    assert!(!crate::same_schedule(&p, &next));
}

fn sampled_layers(root: &std::path::Path, count: usize, pitches: u8) -> (Project, PatchPaths) {
    let mut p = repeated_chord(pitches, 1);
    let source = p.placements[0].oscillator;
    let first = p.connections[0].to;
    let mut paths = PatchPaths::new();
    for index in 0..count {
        let id = if index == 0 {
            first
        } else {
            let ins = Node::new(NodeKind::Instrument, format!("Layer {index}"), 0., 0.);
            let id = ins.id;
            p.connections
                .push(Connection::new(p.node(source).unwrap(), Port::Out, &ins, 0));
            p.connections
                .push(Connection::new(&ins, Port::Out, p.master(), 0));
            p.nodes.push(ins);
            id
        };
        paths.insert(id, crate::fixtures::collected(&mut p, id, root));
    }
    (p, paths)
}

#[test]
fn short_sampled_loop_rejects_repeated_resets_before_activation_and_recovers() {
    let root = tempfile::tempdir().unwrap();
    let (mut p, paths) = sampled_layers(root.path(), 7, 1);
    let (mut control, mut callback) = Controller::channel(48_000).unwrap();
    let short = p.loop_range;
    p.loop_range.end = Time::new(16, 96_000);
    let mut out = [[0.; 2]; 129];
    let mut status = AudioStatus::default();
    crate::validate_schedule(&p, 48_000).unwrap();
    control.update(&p, &paths).unwrap();
    control.action(Action::Play);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing && status.position > 0. && status.position < 0.001);

    p.loop_range = short;
    let error = control.update(&p, &paths).unwrap_err();
    assert!(error.to_string().contains("Lengthen the loop"), "{error}");
    assert_eq!(
        error.to_string(),
        crate::validate_schedule(&p, 48_000)
            .unwrap_err()
            .to_string()
    );
    let last = status.position;
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing && status.position > last);
    for (a, b) in [(Time::ZERO, p.length), (Time::ZERO, Time::new(1, 8))] {
        let mut wav = Offline::new(&p, &paths, 48_000, a, b, 0.).unwrap();
        assert_eq!(wav.read(&mut out).unwrap(), out.len());
        assert!(out.iter().flatten().any(|v| v.abs() > 0.01));
    }
    p.loop_range.enabled = false;
    control.update(&p, &paths).unwrap();
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.playing && status.position > 0.001);
    control.action(Action::Stop);
    no_heap(|| callback.render(&mut out));
    assert_eq!(out, [[0.; 2]; 129]);
}

#[test]
fn short_sampled_loop_charges_only_live_native_paths_and_current_attacks() {
    let root = tempfile::tempdir().unwrap();
    let (mut p, _) = sampled_layers(root.path(), 7, 1);
    let master = p.master().id;
    let first = p.connections[0].to;
    let all = p.connections.clone();
    p.connections.retain(|c| c.to != master || c.from == first);
    crate::validate_schedule(&p, 48_000).unwrap();
    p.connections.retain(|c| c.to == first || c.to == master);
    crate::validate_schedule(&p, 48_000).unwrap();
    p.connections = all;
    assert!(crate::validate_schedule(&p, 48_000).is_err());
    p.loop_range.end = Time::new(128, 96_000);
    crate::validate_schedule(&p, 48_000).unwrap();

    let (mut p, _) = sampled_layers(root.path(), 1, 8);
    assert!(crate::validate_schedule(&p, 48_000).is_err());
    p.patterns[0].notes.truncate(6);
    crate::validate_schedule(&p, 48_000).unwrap();
    // A seventh note on the exclusive boundary cannot start this cycle.
    p.patterns[0]
        .notes
        .push(Note::new(100, p.loop_range.end, Time::new(1, 4), 80));
    crate::validate_schedule(&p, 48_000).unwrap();
    p.patterns[0].notes.last_mut().unwrap().start = Time::ZERO;
    assert!(crate::validate_schedule(&p, 48_000).is_err());
}

#[test]
fn short_sampled_loop_scales_by_device_deadline_and_maximum_wrap_count() {
    let root = tempfile::tempdir().unwrap();
    let (mut p, _) = sampled_layers(root.path(), 3, 1);
    crate::validate_schedule(&p, 48_000).unwrap();
    p.loop_range.end = Time::new(1, 192_000);
    assert!(crate::validate_schedule(&p, 96_000).is_err());
    p.loop_range.end = Time::new(2, 192_000);
    crate::validate_schedule(&p, 96_000).unwrap();
    let (mut p, _) = sampled_layers(root.path(), 4, 1);
    assert!(crate::validate_schedule(&p, 48_000).is_err());
    p.loop_range.end = Time::new(2, 96_000);
    crate::validate_schedule(&p, 48_000).unwrap();
    let (mut p, _) = sampled_layers(root.path(), 7, 0);
    // Even an empty cycle renders and resets each connected sampler.
    assert!(crate::validate_schedule(&p, 48_000).is_err());
    p.loop_range.end = Time::new(16, 96_000);
    crate::validate_schedule(&p, 48_000).unwrap();
}

#[test]
fn short_sampled_loop_checks_all_starting_phases_of_a_partial_cycle() {
    let root = tempfile::tempdir().unwrap();
    let (mut p, _) = sampled_layers(root.path(), 7, 2);
    p.loop_range.end = Time::new(3, 96_000);
    // 42 full cycles plus the reset frame and both onsets at the wrap.
    assert!(crate::validate_schedule(&p, 48_000).is_err());
    // Staggering the second onset keeps the worst two-frame remainder in budget.
    p.patterns[0].notes[1].start = Time::new(1, 96_000);
    crate::validate_schedule(&p, 48_000).unwrap();
}
