use crate::{
    AudioStatus, PatchPaths,
    fixtures::node_mut,
    live::{Action, Controller},
    live_tests::no_heap,
    render_tests::shelf_project,
};
use diva_domain::*;

#[test]
fn adding_moving_and_removing_a_band_never_interrupts_the_running_transport() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut project, _, target) = shelf_project(kind, true, 440., -6.);
        let (mut ui, mut callback) = Controller::channel(48_000).unwrap();
        let paths = PatchPaths::new();
        ui.update(&project, &paths).unwrap();
        ui.action(Action::Play);
        let mut block = [[0.; 2]; 128];
        no_heap(|| callback.render(&mut block));
        let id = target.owner();
        for step in 0..3 {
            let node = node_mut(&mut project, id);
            match step {
                0 => node.bands.push(EqBand::default()),
                1 => node.bands.swap(0, 1),
                _ => {
                    node.bands.remove(0);
                }
            }
            ui.update(&project, &paths).unwrap();
            no_heap(|| callback.render(&mut block));
            let mut status = AudioStatus::default();
            ui.poll(&mut status);
            assert!(
                status.playing && status.error.is_none(),
                "interrupted at step {step}"
            );
            assert_eq!(status.position, (step + 2) as f64 * 128. / 96000.);
        }
    }
}

use crate::dsp::{EffectUnit, EffectValues, Splitter};
use std::f64::consts::TAU;

impl EffectValues for &Node {
    fn value(self, key: Param) -> f64 {
        self.controls[&key]
    }
    fn band(self, index: usize, key: Param) -> f64 {
        self.bands[index].controls[&key]
    }
}

fn flat(shape: EqShape, gain: f64) -> Node {
    let mut node = Node::new(NodeKind::Splitter, "Filter", 0., 0.);
    node.controls.insert(Param::EqCutBypass, 1.);
    node.controls.insert(Param::EqShelfBypass, 1.);
    node.bands.push(EqBand::new(shape, 1500., gain));
    node
}

fn tone(rate: u32, hz: f64, sample: usize) -> f32 {
    (TAU * hz * sample as f64 / f64::from(rate)).sin() as f32
}

fn measure(node: &Node, rate: u32, hz: f64) -> f64 {
    let mut eq = EffectUnit::new(Effect::Eq, rate, node.bands.len());
    let mut power = [0.; 2];
    let span = rate as usize / 5;
    for i in 0..2 * span {
        let x = tone(rate, hz, i);
        let y = eq.process([x, 0.], node, false);
        assert_eq!(y[1], 0.);
        if i >= span {
            power[0] += f64::from(x).powi(2);
            power[1] += f64::from(y[0]).powi(2);
        }
    }
    10. * (power[1] / power[0]).log10()
}

#[test]
fn a_narrow_bell_can_cross_two_tones_and_bypass_exactly() {
    let mut node = flat(EqShape::Bell, -8.);
    node.bands[0].controls.insert(Param::EqQ, 14.);
    for hz in [600., 2100.] {
        node.bands[0].controls.insert(Param::Frequency, hz);
        assert!((measure(&node, 48000, hz) + 8.).abs() < 0.01);
        assert!(measure(&node, 48000, 2700. - hz).abs() < 0.02);
    }
    node.bands[0].controls.insert(Param::Bypass, 1.);
    assert_eq!(measure(&node, 48000, 2100.), 0.);
}

#[test]
fn cuts_keep_their_corner_as_slope_changes_and_notch_nulls_the_center() {
    for shape in [EqShape::LowCut, EqShape::HighCut] {
        let mut node = flat(shape, 0.);
        for slope in 0..4 {
            node.bands[0].controls.insert(Param::EqSlope, slope as f64);
            let stop = if shape == EqShape::LowCut {
                750.
            } else {
                3000.
            };
            let measured = measure(&node, 96000, stop);
            assert!(
                (measured + 12. * (slope + 1) as f64).abs() < 0.75,
                "{measured}"
            );
            assert!((measure(&node, 96000, 1500.) + 3.0103).abs() < 0.02);
        }
    }
    let notch = flat(EqShape::Notch, 4.);
    assert!(measure(&notch, 48000, 1500.) < -100.);
}

#[test]
fn linked_dynamics_follow_only_the_selected_range_then_recover_and_recombine() {
    for range in [-9., 7.] {
        let mut node = flat(EqShape::Bell, 0.);
        let band = &mut node.bands[0].controls;
        band.insert(Param::EqRange, range);
        band.insert(Param::EqQ, 15.);
        band.insert(Param::EqThreshold, -24.);
        let mut splitter = Splitter::for_node(&Project::new("Monitor"), &node, 48000);
        for (amplitude, hz, expected) in [
            (0.01, 1500., 0.),
            (0.75, 6000., 0.),
            (0.75, 1500., range),
            (0.01, 1500., 0.),
        ] {
            let mut power = [0.; 2];
            for i in 0..48000 {
                let x = [
                    amplitude * tone(48000, hz, i),
                    -0.003 * tone(48000, 1500., i),
                ];
                let (a, b) = splitter.process(x, Effect::Eq, &node, false);
                for ch in 0..2 {
                    assert!((a[ch] + b[ch] - x[ch]).abs() < 1e-6);
                }
                if i > 43200 {
                    power[0] += f64::from(x[1]).powi(2);
                    power[1] += f64::from(a[1]).powi(2);
                }
            }
            let measured = 10. * (power[1] / power[0]).log10();
            assert!(
                (measured - expected).abs() < 0.05,
                "{range}/{amplitude}/{hz}: {measured} vs {expected}"
            );
        }
    }
}
