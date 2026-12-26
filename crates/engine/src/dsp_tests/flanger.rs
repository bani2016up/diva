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
                for i in 0..24_000 {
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
                    if i >= 23_000 {
                        assert!(a[0].abs() < 2e-5);
                    }
                }
            });
        }
    }
}
