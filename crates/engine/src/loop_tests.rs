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
        assert_eq!(crate::validate_loop(&p, 48_000).is_ok(), playable);
        p.loop_range.enabled = false;
        crate::validate_loop(&p, 48_000).unwrap();
    }
    p.loop_range = bounds(0, 1);
    for rate in [8_000, 44_100, 48_000, 96_000, 192_000, 384_000] {
        assert_eq!(crate::validate_loop(&p, rate).is_ok(), rate == 384_000);
    }
    p.loop_range = bounds(0, 6);
    p.bpm = 240.;
    assert!(crate::validate_loop(&p, 48_000).is_err());
    p.bpm = 124.;
    p.meter = Meter {
        beats: 3,
        denominator: 8,
    };
    assert!(crate::validate_loop(&p, 48_000).is_err());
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
