use super::*;
use crate::{GateState, dsp::technical_latency};
use std::f32::consts::TAU;

fn controls(effect: Effect, attack: f64, hold: f64, release: f64) -> Controls {
    let [threshold, hysteresis, range, rise, stay, fall, _, _] = effect.params() else {
        unreachable!("gate test settings");
    };
    let mut controls = Node::new(NodeKind::Effect(effect), "", 0., 0.).controls;
    controls.extend([
        (*threshold, -20.),
        (*hysteresis, 6.),
        (*range, -30.),
        (*rise, attack),
        (*stay, hold),
        (*fall, release),
    ]);
    controls
}

#[test]
fn gate_sweeps_a_tone_in_both_directions_without_chatter() {
    for effect in [Effect::Gate, Effect::DrumGate] {
        let mut unit = EffectUnit::new(effect, RATE, 0);
        let settings = controls(effect, 0., 5., 0.);
        let steps = [0.045, 0.085, 0.115, 0.085, 0.075, 0.045, 0.085, 0.115];
        let mut gain_changes = Vec::new();
        let mut previous = amplitude(-30.);
        for (step, level) in steps.into_iter().enumerate() {
            for i in 0..960 {
                let tone = level * (TAU * i as f32 / 48.).sin();
                // Only the louder right channel crosses the opening threshold.
                let program = [-0.5 * tone, tone];
                let out = unit.process(program, &settings, false);
                let gain = unit.gate().unwrap().gain;
                assert_eq!(out[0], -0.5 * out[1]);
                if gain != previous {
                    gain_changes.push((step, gain));
                    previous = gain;
                }
            }
        }
        assert_eq!(gain_changes, [(2, 1.), (5, amplitude(-30.)), (7, 1.)]);
    }
}

#[test]
fn gate_measures_hold_release_range_and_clears_the_latch_on_reset_and_bypass() {
    for rate in [44_100, 48_000] {
        for effect in [Effect::Gate, Effect::DrumGate] {
            let mut gate = EffectUnit::new(effect, rate, 0);
            let settings = controls(effect, 0., 20., 30.);
            let program = [0.25, -0.125];
            let ghost = Some([0.08, 0.]);
            let dry = program.map(|v| v * amplitude(-30.));
            assert_eq!(technical_latency(effect, rate, 480), 0);
            assert_eq!(gate.process_keyed(program, ghost, &settings, false), dry);
            assert_eq!(
                gate.process_keyed(program, Some([0., -0.2]), &settings, false),
                program
            );
            let mut hold = 0;
            let mut release = 0;
            let mut previous = 1.;
            for _ in 0..rate / 10 {
                let out = gate.process_keyed(program, Some([0.; 2]), &settings, false);
                let reading = gate.gate().unwrap();
                assert!(reading.gain <= previous);
                assert_eq!(out, program.map(|v| v * reading.gain));
                previous = reading.gain;
                match reading.state {
                    GateState::Holding => hold += 1,
                    GateState::Releasing => release += 1,
                    GateState::Closed => break,
                    _ => (),
                }
            }
            assert_eq!(hold, rate / 50);
            assert_eq!(release + 1, rate * 30 / 1000);
            assert_eq!(gate.gate().unwrap().gain, amplitude(-30.));
            assert!((gate.gate().unwrap().attenuation_db() - 30.).abs() < 1e-5);

            assert_eq!(gate.process(program, &settings, false), program);
            assert_eq!(gate.process_keyed(program, ghost, &settings, true), program);
            assert_eq!(gate.gate(), None);
            assert_eq!(gate.process_keyed(program, ghost, &settings, false), dry);
            assert_eq!(gate.process(program, &settings, false), program);
            gate.reset();
            assert_eq!(gate.process_keyed(program, ghost, &settings, false), dry);
        }
    }
}

#[test]
fn drum_gate_preserves_more_of_the_onset_at_the_same_attack_duration() {
    let mut early = Vec::new();
    for effect in [Effect::Gate, Effect::DrumGate] {
        let mut gate = EffectUnit::new(effect, RATE, 0);
        let settings = controls(effect, 16., 0., 0.);
        let mut first_millisecond = 0.;
        let end = RATE as usize * 16 / 1000;
        for i in 0..end {
            let hit = 0.6 * (-(i as f32) / 80.).exp();
            let out = gate.process_keyed([hit, -hit], Some([0.2; 2]), &settings, false);
            if i < 48 {
                first_millisecond += out[0].powi(2);
            }
            if i + 1 < end {
                assert_eq!(gate.gate().unwrap().state, GateState::Opening);
            }
        }
        early.push(first_millisecond);
        assert_eq!(gate.gate().unwrap().state, GateState::Open);
        assert_eq!(gate.gate().unwrap().gain, 1.);
    }
    assert!(early[1] > 20. * early[0], "{early:?}");
}

#[test]
fn gate_detector_filters_remove_key_energy_without_filtering_program() {
    for effect in [Effect::Gate, Effect::DrumGate] {
        let mut gate = EffectUnit::new(effect, RATE, 0);
        let program = [0.4, -0.3];
        let closed = program.map(|v| v * amplitude(-30.));
        let [.., high, low] = effect.params() else {
            unreachable!("detector controls")
        };
        for (hz, param, cutoff) in [(40., high, 240.), (8000., low, 300.)] {
            for level in [0., cutoff] {
                let mut settings = controls(effect, 0., 30., 0.);
                settings.insert(*param, level);
                gate.reset();
                let mut last = [0.; 2];
                for i in 0..12_000 {
                    let key = 0.2 * (TAU * hz * i as f32 / RATE as f32).sin();
                    last = gate.process_keyed(program, Some([0., key]), &settings, false);
                }
                assert_eq!(last, if level == 0. { program } else { closed });
            }
        }
    }
}
