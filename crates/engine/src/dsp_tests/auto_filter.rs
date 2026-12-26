use super::{EffectUnit, Splitter};
use crate::{dsp::Frame, live_tests::no_heap};
use diva_domain::{Controls, Effect, Node, NodeKind, Param, Project};
use std::f64::consts::TAU;

fn effect() -> Effect {
    Effect::ALL
        .into_iter()
        .find(|kind| kind.info().id == "auto-filter")
        .expect("Auto Filter has a stable Library identity")
}

fn param(effect: Effect, label: &str) -> Param {
    effect
        .params()
        .iter()
        .copied()
        .find(|key| key.spec().name == label)
        .unwrap_or_else(|| panic!("missing registered {label} control"))
}

fn settings(effect: Effect, values: impl IntoIterator<Item = (&'static str, f64)>) -> Controls {
    let mut keys = Node::new(NodeKind::Effect(effect), "Auto Filter", 0., 0.).controls;
    keys.extend(
        values
            .into_iter()
            .map(|(label, value)| (param(effect, label), value)),
    );
    keys
}

fn tone(frequency: f64, sample: usize, rate: u32) -> f64 {
    TAU * frequency * sample as f64 / f64::from(rate)
}

fn measured(effect: Effect, rate: u32, hz: f64, keys: &Controls) -> f64 {
    let mut filter = EffectUnit::new(effect, rate, 0);
    let len = rate as usize / 10;
    let [sine, cosine] = (0..2 * len).fold([0.; 2], |[s, c], i| {
        let (sin, cos) = tone(hz, i, rate).sin_cos();
        let [wet, other] = filter.process([(0.01 * sin) as f32, 0.], keys, false);
        assert_eq!(other, 0.);
        if i >= len {
            [s + f64::from(wet) * sin, c + f64::from(wet) * cos]
        } else {
            [s, c]
        }
    });
    200. * sine.hypot(cosine) / len as f64
}

#[test]
fn auto_filter_sweeps_four_responses_and_steepens_the_skirts() {
    let effect = effect();
    assert_eq!(effect.info().name, "Auto Filter");
    assert_eq!(effect.info().category, "EQ & Filters");
    assert!(effect.selector().is_some());
    for rate in [44_100, 48_000, 96_000] {
        let mut results = [[0.; 3]; 4];
        for (mode, gains) in results.iter_mut().enumerate() {
            let keys = settings(effect, [("Response", mode as f64), ("Cutoff", 1000.)]);
            assert_eq!(param(effect, "Cutoff").spec().units, "Hz");
            *gains = [200., 1000., 5000.].map(|hz| measured(effect, rate, hz, &keys));
        }
        let [low, high, band, notch] = results;
        assert!(low[0] > 0.98 && low[2] < 0.05, "{low:?}");
        assert!(high[0] < 0.05 && high[2] > 0.98, "{high:?}");
        assert!(
            band[0] < 0.32 && band[1] > 0.99 && band[2] < 0.32,
            "{band:?}"
        );
        assert!(
            notch[0] > 0.95 && notch[1] < 0.002 && notch[2] > 0.95,
            "{notch:?}"
        );
        let steep = settings(effect, [("Slope", 1.), ("Cutoff", 1000.)]);
        assert!(measured(effect, rate, 5000., &steep) < low[2] * 0.1);
    }
}

#[test]
fn auto_filter_fast_resonant_sweeps_preserve_bypass_and_splitter_alignment() {
    let effect = effect();
    for rate in [44_100, 48_000, 96_000] {
        let mut p = Project::new("Parallel resonant filter");
        let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        node.controls
            .insert(Param::Effect, effect.selector().unwrap() as f64);
        p.nodes.push(node.clone());
        let mut split = Splitter::for_node(&p, &node, rate);
        let mut unit = EffectUnit::new(effect, rate, 0);
        let mut keys = settings(effect, [("Resonance", 100.), ("Slope", 1.), ("Drive", 16.)]);
        assert_eq!(split.latency(), 0);
        assert_eq!(unit.latency(), 0);
        for mode in 0..4 {
            keys.insert(param(effect, "Response"), f64::from(mode));
            unit.reset();
            split.reset();
            no_heap(|| {
                for i in 0..4000 {
                    keys.insert(
                        param(effect, "Cutoff"),
                        20. * 900_f64.powf((i % 317) as f64 / 316.),
                    );
                    let input: Frame = if i < 2500 {
                        [(0.23 * tone(220., i, rate).sin()) as f32, 0.]
                    } else {
                        [0.; 2]
                    };
                    let bypass = (2900..3000).contains(&i);
                    let filtered = unit.process(input, &keys, bypass);
                    let (a, b) = split.process(input, effect, &keys, bypass);
                    assert_eq!(a, filtered);
                    assert_eq!(a[1], 0.);
                    assert!(a[0].is_finite() && a[0].abs() < 4.);
                    assert!((a[0] + b[0] - input[0]).abs() < 3e-7);
                    if bypass {
                        assert_eq!((a, b), (input, [0.; 2]));
                    }
                    if i >= 3000 {
                        assert_eq!(a, [0.; 2]);
                    }
                }
            });
        }
    }
}
