use super::{EffectUnit, RATE, Splitter};
use crate::{dsp::DelayLine, live_tests::no_heap};
use diva_domain::{Controls, Effect, Node, NodeKind, Param, Project};
use std::f64::consts::TAU;

fn setup(through_zero: bool) -> (Effect, impl Fn(&str) -> Param) {
    let identity = if through_zero {
        "through-zero-flanger"
    } else {
        "flanger"
    };
    let prefix = if through_zero {
        "throughZeroFlanger"
    } else {
        "flanger"
    };
    (
        serde_json::from_value(identity.into()).unwrap(),
        move |key| serde_json::from_value(format!("{prefix}{key}").into()).unwrap(),
    )
}

fn rms_at(base: f64, position: f64, frequency: f64) -> f64 {
    let (effect, key) = setup(false);
    let controls = Controls::from([
        (key("BaseDelay"), base),
        (key("Depth"), 100.),
        (key("Position"), position),
        (key("SweepMode"), 1.),
        (key("StereoPhase"), 0.),
        (key("Feedback"), 0.),
        (key("Mix"), 50.),
    ]);
    let mut fx = EffectUnit::new(effect, RATE, 0);
    assert_eq!(fx.latency(), 0);
    let mut power = 0.;
    let frames = RATE as usize;
    for i in 0..2 * frames {
        let x = (TAU * i as f64 * frequency / f64::from(RATE)).sin() as f32 * 0.5;
        let y = fx.process([x, 0.], &controls, false);
        assert_eq!(y[1], 0.);
        if i >= frames {
            power += f64::from(y[0]).powi(2);
        }
    }
    (power / frames as f64).sqrt()
}

#[test]
fn flanger_manual_sweep_moves_the_classic_comb_notch() {
    // At 125 Hz, 4 ms is a half cycle. At 250 Hz, 2 ms is a half cycle.
    assert!(rms_at(4., 0., 125.) < 1e-6);
    assert!(rms_at(4., -50., 125.) > 0.24);
    assert!(rms_at(4., -50., 250.) < 1e-6);
    assert!(rms_at(4., 0., 250.) > 0.35);
}

#[test]
fn flanger_through_zero_tap_runs_on_both_sides_and_nulls_at_crossing() {
    let (effect, key) = setup(true);
    let mut controls = Controls::from([
        (key("BaseDelay"), 6.),
        (key("Depth"), 100.),
        (key("SweepMode"), 1.),
        (key("StereoPhase"), 0.),
        (key("Feedback"), 0.),
        (key("Mix"), 50.),
    ]);
    for rate in [8_000, 44_100, 48_000, 192_000] {
        let mut fx = EffectUnit::new(effect, rate, 0);
        let reference = fx.latency();
        assert_eq!(reference, (f64::from(rate) * 0.006).round() as usize);
        // Use the nearest whole-frame wet tap to verify an exact cancellation.
        controls.insert(key("BaseDelay"), reference as f64 * 1000. / f64::from(rate));
        for position in [-50., 0., 50.] {
            controls.insert(key("Position"), position);
            fx.reset();
            let mut wet = None;
            let mut dry = None;
            for i in 0..=reference * 2 {
                let x = if i == 0 { [0.75, -0.5] } else { [0.; 2] };
                let y = fx.process(x, &controls, false);
                if position == 0. {
                    assert!(y.iter().all(|v| v.abs() < 1e-6), "{rate}: {i} {y:?}");
                } else {
                    if y[0] < -0.15 {
                        wet = Some(i);
                    }
                    if y[0] > 0.35 {
                        dry = Some(i);
                    }
                }
            }
            if position != 0. {
                assert_eq!(dry, Some(reference));
                assert_eq!(wet.unwrap() < reference, position < 0.);
            }
        }
        fx.reset();
        for i in 0..reference * 2 {
            let frame = [0.75, -0.5];
            let y = fx.process(if i == 0 { frame } else { [0.; 2] }, &controls, true);
            assert_eq!(y, if i == reference { frame } else { [0.; 2] });
        }
    }
}

#[test]
fn flanger_feedback_polarities_decay_and_splitter_is_allocation_free() {
    for through_zero in [false, true] {
        let (effect, key) = setup(through_zero);
        let mut project = Project::new("Flanger split");
        let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        node.controls
            .insert(Param::Effect, effect.selector().unwrap() as f64);
        project.nodes.push(node.clone());
        let mut split = Splitter::for_node(&project, &node, RATE);
        let mut fx = EffectUnit::new(effect, RATE, 0);
        let reference = split.latency();
        let mut delay = DelayLine::new(reference);
        assert_eq!(reference, fx.latency());
        let mut controls = Controls::from([
            (key("BaseDelay"), 5.),
            (key("Depth"), 0.),
            (key("StereoPhase"), 0.),
            (key("Mix"), 100.),
            (key("Feedback"), 0.),
            (key("Rate"), 12.),
        ]);
        for feedback in [-90., 90.] {
            controls.insert(key("Feedback"), feedback);
            no_heap(|| {
                fx.reset();
                split.reset();
                delay.reset();
                for i in 0..26_000 {
                    let x = if i == 0 { [0.5, 0.] } else { [0.; 2] };
                    let output = fx.process(x, &controls, false);
                    let (a, b) = split.process(x, effect, &controls, false);
                    let dry = delay.delay(x, reference);
                    assert_eq!(output, a, "standalone and Splitter effects");
                    assert_eq!(a[1], 0.);
                    assert!((a[0] + b[0] - dry[0]).abs() < 1e-6);
                    if i == 480 {
                        let wet_sign = if through_zero { -1. } else { 1. };
                        assert!((a[0] - wet_sign * 0.005 * feedback as f32).abs() < 1e-6);
                    }
                    assert!(a[0].is_finite() && a[0].abs() <= 0.5);
                    if i >= 24_000 {
                        assert!(a[0].abs() < 2e-5);
                    }
                }
            });
        }
    }
}

#[test]
fn flanger_sync_controls_scale_the_lfo_and_base_tap_with_tempo() {
    let effect = Effect::Flanger;
    let key = effect.flanger_keys().unwrap();
    let node = Node::new(NodeKind::Effect(effect), "Sweep", 0., 0.);
    let target = |key| diva_domain::Target::Node(node.id, key);
    let mut project = Project::new("Clocked Flanger");
    project.nodes.push(node.clone());
    for bpm in [80., 160.] {
        project.bpm = bpm;
        let base = project
            .value(target(key.base), diva_domain::Time::ZERO)
            .unwrap();
        let hz = project
            .value(target(key.rate), diva_domain::Time::ZERO)
            .unwrap();
        assert_eq!(hz, bpm / 240.);
        let controls = Controls::from([
            (key.base, base),
            (key.rate, hz),
            (key.depth, 75.),
            (key.feedback, 0.),
            (key.stereo_phase, 180.),
            (key.mix, 100.),
        ]);
        let mut fx = EffectUnit::new(effect, RATE, 0);
        let quarter = (f64::from(RATE) / hz / 4.).round() as usize;
        for i in 0..=4 * quarter {
            // A linear ramp directly measures the fractional tap offset.
            let x = i as f32 / RATE as f32;
            let actual = fx.process([x; 2], &controls, false);
            if i > 0 && i % quarter == 0 {
                let position = (i as f64 / (4. * quarter as f64) * TAU).sin();
                let expected = [position, -position].map(|position| {
                    let delay = base * (1. + 0.75 * position);
                    (f64::from(x) - delay / 1000.) as f32
                });
                for (y, expected) in actual.into_iter().zip(expected) {
                    assert!(
                        (y - expected).abs() < 5e-7,
                        "{bpm} BPM at {i}: {y} vs {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn flanger_live_crossing_stays_nulled_beside_parallel_dry_at_loop_wraps() {
    use crate::{
        AudioStatus,
        audio_player_tests::song,
        live::{Action, Controller},
    };
    use diva_domain::{Connection, LoopRange, Port, Time};

    let dir = tempfile::tempdir().unwrap();
    let (mut original, paths) = song(dir.path());
    original.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 8),
    };
    let source = original.nodes[1].clone();
    let effect = Effect::ThroughZeroFlanger;
    let key = effect.flanger_keys().unwrap();
    let mut output = vec![[0.; 2]; 24_900];
    let mut reference = output.clone();
    let render = |project: &Project, preroll: usize, output: &mut [[f32; 2]]| {
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        ui.update(project, &paths).unwrap();
        ui.action(Action::Play);
        let mut delayed = vec![[0.; 2]; preroll];
        if !delayed.is_empty() {
            no_heap(|| audio.render(&mut delayed));
        }
        for block in output.chunks_mut(257) {
            no_heap(|| audio.render(block));
        }
        let mut status = AudioStatus::default();
        ui.poll(&mut status);
        assert!(status.playing);
        assert!(status.error.is_none());
    };
    render(&original, 0, &mut reference);
    assert!(reference.iter().any(|frame| frame[0] > 0.1));
    for kind in [NodeKind::Effect(effect), NodeKind::Splitter] {
        let mut p = original.clone();
        let mut node = Node::new(kind, effect.info().name, 0., 0.);
        node.sync.remove(&key.base);
        node.controls.extend([
            (key.base, 6.),
            (key.position, 0.),
            (key.sweep_mode, 1.),
            (key.feedback, 0.),
            (key.stereo_phase, 0.),
            (key.mix, 50.),
        ]);
        let port = if kind == NodeKind::Splitter {
            node.controls
                .insert(Param::Effect, effect.selector().unwrap() as f64);
            Port::A
        } else {
            Port::Out
        };
        p.connections.extend([
            Connection::new(&source, Port::Out, &node, 0),
            Connection::new(&node, port, p.master(), 0),
        ]);
        p.nodes.push(node);
        render(&p, EffectUnit::new(effect, RATE, 0).latency(), &mut output);
        for (i, (&a, &b)) in output.iter().zip(&reference).enumerate() {
            assert_eq!(a, b, "{kind:?} frame {i}");
        }
    }
}

#[test]
fn flanger_fast_full_depth_sweeps_stay_bounded_at_the_delay_limits() {
    let rate = 192_000;
    for effect in [Effect::Flanger, Effect::ThroughZeroFlanger] {
        let keys = effect.flanger_keys().unwrap();
        let mut fx = EffectUnit::new(effect, rate, 0);
        let spec = keys.base.spec();
        let mut controls = Controls::from([
            (keys.base, spec.min),
            (keys.depth, 100.),
            (keys.rate, 128.),
            (keys.stereo_phase, 180.),
            (keys.feedback, -90.),
            (keys.mix, 100.),
        ]);
        for (base, feedback) in [(spec.min, -90.), (spec.max, 90.)] {
            controls.insert(keys.base, base);
            controls.insert(keys.feedback, feedback);
            no_heap(|| {
                fx.reset();
                for i in 0..rate / 2 {
                    let phase = f64::from(i) * TAU * 137. / f64::from(rate);
                    let x = 0.05 * phase.sin() as f32;
                    let y = fx.process([0., x], &controls, false);
                    assert_eq!(y[0], 0.);
                    assert!(y[1].is_finite() && y[1].abs() <= 0.5);
                }
            });
        }
    }
}
