use super::*;
use crate::{
    Offline,
    audio_player_tests::song,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
};
use diva_domain::Param::{
    UtilityBalance, UtilityBassMono, UtilityChannel, UtilityCrossover, UtilityDc, UtilityGain,
    UtilityInvertLeft, UtilityInvertRight, UtilityMidSide, UtilityMode, UtilityMono, UtilityMute,
    UtilityWidth,
};
use std::f64::consts::TAU;

fn controls(values: &[(Param, f64)]) -> Controls {
    let mut keys = Node::new(NodeKind::Effect(Effect::Utility), "Utility", 0., 0.).controls;
    keys.extend(values.iter().copied());
    keys
}

#[test]
fn utility_neutral_is_bit_transparent_and_routing_observes_input_polarity() {
    let mut unit = EffectUnit::new(Effect::Utility, RATE, 0);
    assert_eq!(unit.latency(), 0);
    for input in [
        [0., -0.],
        [1e-20, -3.2],
        [0.675, 0.675],
        [-1., 1.],
        [0.125, 0.],
    ] {
        assert_eq!(
            unit.process(input, &controls(&[]), false).map(f32::to_bits),
            input.map(f32::to_bits)
        );
    }
    let input = [0.75, -0.5];
    let check = |settings: &[(Param, f64)]| {
        let mut unit = EffectUnit::new(Effect::Utility, RATE, 0);
        let params = controls(settings);
        assert_eq!(unit.process(input, &params, true), input);
        unit.process(input, &params, false)
    };
    assert_eq!(check(&[(UtilityChannel, 3.)]), [-0.5, 0.75]);
    assert_eq!(
        check(&[(UtilityInvertLeft, 1.), (UtilityChannel, 3.)]),
        [-0.5, -0.75]
    );
    assert_eq!(
        check(&[(UtilityInvertRight, 1.), (UtilityChannel, 2.)]),
        [0.5; 2]
    );
    assert_eq!(
        check(&[
            (UtilityChannel, 1.),
            (UtilityMode, 1.),
            (UtilityMidSide, 100.)
        ]),
        [0.75; 2]
    );
    assert_eq!(
        check(&[(UtilityChannel, 2.), (UtilityWidth, 400.)]),
        [-0.5; 2]
    );
    assert_eq!(check(&[(UtilityMono, 1.)]), [0.125; 2]);
    assert_eq!(check(&[(UtilityWidth, 0.)]), [0.125; 2]);
    assert_eq!(check(&[(UtilityWidth, 200.)]), [1.375, -1.125]);
    assert_eq!(
        check(&[(UtilityMode, 1.), (UtilityMidSide, -100.)]),
        [0.125; 2]
    );
    assert_eq!(
        check(&[(UtilityMode, 1.), (UtilityMidSide, 100.)]),
        [0.625, -0.625]
    );
    assert_eq!(
        check(&[(UtilityMode, 1.), (UtilityMidSide, 50.)]),
        [0.6875, -0.5625]
    );
    assert_eq!(
        check(&[(UtilityGain, 6.)]),
        input.map(|v| v * amplitude(6.))
    );
    assert_eq!(check(&[(UtilityGain, UtilityGain.spec().min)]), [0.; 2]);
    assert_eq!(
        check(&[(UtilityBalance, -50.)]),
        balance(input, Layout::Stereo, -50.)
    );
    assert_eq!(
        check(&[(UtilityBalance, 75.)]),
        balance(input, Layout::Stereo, 75.)
    );
    let mono = controls(&[(UtilityMono, 1.)]);
    assert_eq!(unit.process([1., -1.], &mono, false), [0.; 2]);
    assert_eq!(unit.process([1., 0.], &mono, false), [0.5; 2]);
    assert_eq!(unit.process([1., 1.], &mono, false), [1.; 2]);
}

#[test]
fn utility_bass_mono_centers_only_the_low_band_reconstructs_and_auditions() {
    use crate::dsp::{EffectValues, Frame};
    use std::cell::Cell;
    #[derive(Clone, Copy)]
    struct Listen<'a>(&'a Controls, &'a Cell<Frame>);
    impl EffectValues for Listen<'_> {
        fn value(self, key: Param) -> f64 {
            self.0[&key]
        }
        fn band(self, _: usize, _: Param) -> f64 {
            unreachable!()
        }
        fn listening_to_band(self, band: Option<usize>) -> bool {
            band.is_none()
        }
        fn monitor(self, frame: Frame) {
            self.1.set(frame);
        }
    }

    for rate in [8000, 44100, 48000, 96000] {
        let keys = controls(&[(UtilityBassMono, 1.), (UtilityCrossover, 200.)]);
        let mut unit = EffectUnit::new(Effect::Utility, rate, 0);
        let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        node.controls
            .insert(Param::Effect, Effect::Utility.selector().unwrap() as f64);
        let mut split = Splitter::for_node(&Project::new("Test"), &node, rate);
        assert_eq!(split.latency(), 0);
        let audition = Cell::new([0.; 2]);
        let listen = Listen(&keys, &audition);
        let mut bins = [[0f64; 2]; 6];
        for i in 0..rate {
            let time = f64::from(i) / f64::from(rate);
            let low = TAU * time * 40.;
            let high = TAU * time * 2000.;
            let x = [(low.sin() + high.sin()) as f32 * 0.25, 0.];
            let y = unit.process(x, listen, false);
            let (a, b) = split.process(x, Effect::Utility, &keys, false);
            assert_eq!(a, y, "the monitor must leave program samples intact");
            let heard = audition.get();
            assert_eq!(heard[0], heard[1]);
            for c in 0..2 {
                assert!((a[c] + b[c] - x[c]).abs() < 1e-6);
            }
            if i >= rate / 2 {
                for (j, sample) in [y[0], y[1], heard[0]].into_iter().enumerate() {
                    for (n, phase) in [low, high].into_iter().enumerate() {
                        let bin = &mut bins[2 * j + n];
                        bin[0] += f64::from(sample) * phase.cos();
                        bin[1] += f64::from(sample) * phase.sin();
                    }
                }
            }
        }
        let measured = bins.map(|[a, b]| a.hypot(b) * 4. / f64::from(rate));
        for (v, expected) in measured
            .into_iter()
            .zip([0.125, 0.25, 0.125, 0., 0.125, 0.])
        {
            assert!((v - expected).abs() < 0.0003, "{rate} Hz: {measured:?}");
        }
    }
}

#[test]
fn utility_dc_mute_reset_and_fast_crossover_changes_never_leave_residual_audio() {
    let mut unit = EffectUnit::new(Effect::Utility, RATE, 0);
    let mut keys = controls(&[(UtilityDc, 1.)]);
    let mut y = [0.; 2];
    for _ in 0..RATE {
        y = unit.process([0.8, -0.1], &keys, false);
    }
    assert!(y.iter().all(|v| v.abs() < 1e-6));
    keys.insert(UtilityBassMono, 1.);
    for i in 0..24000 {
        keys.insert(UtilityCrossover, if i % 2 == 0 { 50. } else { 500. });
        let y = unit.process([(0.1 * i as f32).sin(), -0.2], &keys, false);
        assert!(y.iter().all(|v| v.abs() < 4.));
    }
    keys.insert(UtilityMute, 1.);
    for _ in 0..256 {
        assert_eq!(unit.process([1., -1.], &keys, false), [0.; 2]);
    }
    keys.insert(UtilityMute, 0.);
    assert_eq!(unit.process([3., 1.], &keys, true), [3., 1.]);
    assert_eq!(unit.process([0.; 2], &keys, false), [0.; 2]);
}

#[test]
fn utility_live_manual_gain_ramps_to_exact_silence_and_matches_offline_on_replay() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let source = p.connections.pop().unwrap().from;
    let node = Node::new(NodeKind::Effect(Effect::Utility), "Trim", 0., 0.);
    let id = node.id;
    p.connections.extend([
        Connection::new(p.node(source).unwrap(), Port::Out, &node, 0),
        Connection::new(&node, Port::Out, p.master(), 0),
    ]);
    p.nodes.push(node);
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    ui.update(&p, &paths).unwrap();
    ui.action(Action::Play);
    let mut out = [[0.; 2]; 257];
    no_heap(|| audio.render(&mut out));
    assert!(out[256][0] > 0.);
    crate::fixtures::node_mut(&mut p, id)
        .controls
        .insert(UtilityGain, UtilityGain.spec().min);
    assert_eq!(ui.update(&p, &paths).unwrap(), Edit::Gain);
    no_heap(|| audio.render(&mut out));
    assert!(out[0][0] > 0. && out[239][0] > 0.);
    assert_eq!(out[240..], [[0.; 2]; 17]);
    crate::fixtures::node_mut(&mut p, id)
        .controls
        .insert(UtilityGain, 0.);
    crate::fixtures::automation(
        &mut p,
        Target::Node(id, UtilityGain),
        &[(Time::ZERO, -3.), (Time::new(1, 200), 3.)],
    );
    crate::fixtures::automation(
        &mut p,
        Target::Node(id, UtilityMute),
        &[(Time::ZERO, 0.), (Time::new(1, 1000), 1.)],
    );
    ui.action(Action::Stop);
    ui.update(&p, &paths).unwrap();
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut out));
    assert!(out[95][0] > 0.);
    assert_eq!(out[96..], [[0.; 2]; 161]);
    let mut offline = Offline::new(&p, &paths, RATE, Time::ZERO, Time::ONE, 0.).unwrap();
    let mut rendered = [[0.; 2]; 257];
    for block in rendered.chunks_mut(13) {
        assert_eq!(offline.read(block).unwrap(), block.len());
    }
    assert_eq!(out, rendered);
}

#[test]
fn utility_live_low_band_hold_returns_to_the_uninterrupted_mix() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, paths) = song(dir.path());
    let source = p.connections.pop().unwrap().from;
    let mut node = Node::new(NodeKind::Splitter, "Bass check", 0., 0.);
    node.controls
        .insert(Param::Effect, Effect::Utility.selector().unwrap() as f64);
    node.controls.insert(UtilityBassMono, 1.);
    node.controls.insert(UtilityInvertRight, 1.);
    let id = node.id;
    p.connections.extend([
        Connection::new(p.node(source).unwrap(), Port::Out, &node, 0),
        Connection::new(&node, Port::A, p.master(), 0),
        Connection::new(&node, Port::B, p.master(), 0),
    ]);
    p.nodes.push(node);

    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    ui.update(&p, &paths).unwrap();
    ui.action(Action::Play);
    ui.action(Action::ListenEffect(Some(crate::EffectListen {
        node: id,
        effect: Effect::Utility,
        band: None,
    })));
    let mut expected = [[0.; 2]; 257];
    let mut heard = expected;
    let mut offline = Offline::new(&p, &paths, RATE, Time::ZERO, Time::ONE, 0.).unwrap();
    no_heap(|| audio.render(&mut heard));
    offline.read(&mut expected).unwrap();
    assert!(heard.iter().all(|[l, r]| l == r));
    assert!(heard.iter().any(|[l, _]| l.abs() > 1e-5));
    assert_ne!(heard, expected);
    ui.action(Action::ListenEffect(None));
    no_heap(|| audio.render(&mut heard));
    offline.read(&mut expected).unwrap();
    assert_eq!(heard, expected);
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn utility_splitter_pads_zero_latency_to_a_prepared_lookahead_choice() {
    let mut p = Project::new("Aligned Utility");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let utility = Effect::Utility.selector().unwrap() as f64;
    let hollow = Effect::Hollow.selector().unwrap() as f64;
    node.controls.insert(Param::Effect, utility);
    let params = controls(&[(UtilityChannel, 3.)]);
    p.nodes.push(node.clone());
    crate::fixtures::automation(
        &mut p,
        Target::Node(node.id, Param::Effect),
        &[(Time::ZERO, utility), (Time::ONE, hollow)],
    );
    let mut split = Splitter::for_node(&p, &node, RATE);
    assert_eq!(split.latency(), 11);
    for i in 0..24 {
        let (a, b) = split.process(impulse(i), Effect::Utility, &params, false);
        assert_eq!(
            [a[0] + b[0], a[1] + b[1]],
            if i == 11 { impulse(0) } else { [0.; 2] }
        );
        assert_eq!(a, if i == 11 { [-0.5, 0.75] } else { [0.; 2] });
    }
}
