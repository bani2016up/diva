use super::{EffectUnit, RATE, Splitter};
use crate::{
    AudioStatus, EffectListen, Offline,
    audio_player_tests::song,
    dsp::{DelayLine, Frame},
    live::{Action, Controller},
    live_tests::no_heap,
};
use diva_domain::*;
use std::f64::consts::TAU;

const KIND: Effect = Effect::MultibandDynamics;

fn settings() -> Controls {
    Node::new(NodeKind::Effect(KIND), "Multiband", 0., 0.).controls
}

fn tone(i: usize, hz: f64) -> f32 {
    (TAU * i as f64 * hz / f64::from(RATE)).sin() as f32
}

fn component(signal: &[Frame], frequency: f64) -> f32 {
    let projections = signal
        .iter()
        .enumerate()
        .fold([0.; 2], |[s, c], (i, frame)| {
            let (sin, cos) = (TAU * i as f64 * frequency / f64::from(RATE)).sin_cos();
            [s + sin * f64::from(frame[0]), c + cos * f64::from(frame[0])]
        });
    (2. * projections[0].hypot(projections[1]) / signal.len() as f64) as f32
}

#[test]
fn multiband_controls_loud_and_quiet_bass_without_changing_a_steady_high_tone() {
    let low = MultibandBand::Low.parameters();
    let mut params = settings();
    params.extend([
        (low.down_threshold, -23.),
        (low.down_ratio, 4.),
        (low.up_threshold, -28.),
        (low.up_ratio, 4.),
        (low.attack, 3.),
        (low.release, 65.),
    ]);
    let mut fx = EffectUnit::new(KIND, RATE, 0);
    let mut window = Vec::new();
    let mut gains = Vec::new();
    for (segment, bass) in [0.45, 0.024].into_iter().enumerate() {
        let start = segment * RATE as usize;
        for i in start..start + RATE as usize {
            let x = bass * tone(i, 60.) + 0.09 * tone(i, 6000.);
            let y = fx.process([x, x * 0.4], &params, false);
            assert!((y[1] - y[0] * 0.4).abs() < 3e-7, "stereo link");
            if i - start >= RATE as usize / 2 {
                window.push(y);
            }
        }
        let bass_gain = component(&window, 60.) / bass;
        let high_gain = component(&window, 6000.) / 0.09;
        assert!((20. * high_gain.log10()).abs() < 0.03, "{high_gain}");
        gains.push(bass_gain);
        let meter = fx.multiband().unwrap();
        assert_eq!(&meter[1..], &[0.; 2]);
        assert_eq!(meter[0].is_sign_positive(), segment == 1, "{meter:?}");
        window.clear();
    }
    assert!(gains[0] < 0.45, "{gains:?}");
    assert!(gains[1] > 1.4, "{gains:?}");
}

#[test]
fn multiband_neutral_and_splitter_reconstruct_the_same_delayed_input_through_moves() {
    let mut project = Project::new("Multiband alignment");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    node.controls
        .insert(Param::Effect, KIND.selector().unwrap() as f64);
    project.nodes.push(node.clone());
    let mut neutral = EffectUnit::new(KIND, RATE, 0);
    let mut split = Splitter::for_node(&project, &node, RATE);
    assert_eq!(neutral.latency(), 516);
    assert_eq!(split.latency(), neutral.latency());
    let mut delay = DelayLine::new(split.latency());
    let mut params = settings();
    let mut neutral_params = settings();
    let mut changed = false;
    let low = MultibandBand::Low.parameters();
    let high = MultibandBand::High.parameters();
    let mid = MultibandBand::Mid.parameters();
    params.extend([
        (low.up_ratio, 12.),
        (low.up_threshold, -6.),
        (mid.down_ratio, 12.),
        (mid.down_threshold, -54.),
        (high.gain, -12.),
    ]);
    no_heap(|| {
        for i in 0..24_000 {
            let cut = if i < 10_000 {
                60. + (i % 540) as f64
            } else {
                190.
            };
            for controls in [&mut params, &mut neutral_params] {
                *controls.get_mut(&Param::MultibandLowerCrossover).unwrap() = cut;
                *controls.get_mut(&Param::MultibandUpperCrossover).unwrap() =
                    if i < 8000 { 9000. } else { 1200. };
                *controls.get_mut(&low.bypass).unwrap() = if i < 12_000 { 0. } else { 1. };
            }
            let x = if i < 20_000 {
                [
                    0.15 * tone(i, 55.) + 0.07 * tone(i, 900.),
                    0.05 * tone(i, 1700.),
                ]
            } else {
                [0.; 2]
            };
            let aligned = delay.delay(x, split.latency());
            let bypass = (5000..5500).contains(&i);
            let dry = neutral.process(x, &neutral_params, bypass);
            let (a, b) = split.process(x, KIND, &params, bypass);
            assert_eq!(dry, aligned, "{i}");
            if bypass {
                assert_eq!((a, b), (aligned, [0.; 2]));
            } else {
                changed |= aligned != a;
            }
            for channel in 0..2 {
                assert!(a[channel].abs() < 3.);
                assert!((a[channel] + b[channel] - aligned[channel]).abs() < 3e-7);
            }
            if let Some(reading) = split.multiband() {
                assert!(reading.into_iter().all(|db| db.abs() <= 18.001));
            }
            if i >= 22_000 {
                assert!(a.into_iter().chain(b).all(|x| x.abs() < 1e-10));
            }
        }
    });
    assert!(changed);
}

#[test]
fn multiband_live_solo_leaves_the_aligned_programme_and_offline_render_intact() {
    let dir = tempfile::tempdir().unwrap();
    let (dry, paths) = song(dir.path());
    for kind in [NodeKind::Effect(KIND), NodeKind::Splitter] {
        let mut p = dry.clone();
        let source = p.connections.pop().unwrap().from;
        let mut node = Node::new(kind, "Multiband", 0., 0.);
        let low = MultibandBand::Low.parameters();
        let id = node.id;
        if kind == NodeKind::Splitter {
            node.controls
                .insert(Param::Effect, KIND.selector().unwrap() as f64);
        }
        node.controls
            .extend([(low.down_threshold, -35.), (low.down_ratio, 3.)]);
        let port = if kind == NodeKind::Splitter {
            Port::A
        } else {
            Port::Out
        };
        p.connections.extend([
            Connection::new(p.node(source).unwrap(), Port::Out, &node, 0),
            Connection::new(&node, port, p.master(), 0),
        ]);
        if kind == NodeKind::Splitter {
            p.connections
                .push(Connection::new(&node, Port::B, p.master(), 0));
        }
        p.nodes.push(node);
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        ui.update(&p, &paths).unwrap();
        ui.action(Action::Play);
        let mut offline = Offline::new(&p, &paths, RATE, Time::ZERO, Time::ONE, 0.).unwrap();
        // Device playback includes the alignment interval. Offline puts the
        // corresponding first programme sample at the beginning of the file.
        let mut preroll = vec![[0.; 2]; EffectUnit::new(KIND, RATE, 0).latency()];
        no_heap(|| audio.render(&mut preroll));
        let mut expected = [[0.; 2]; 3000];
        let mut heard = expected;
        no_heap(|| audio.render(&mut heard));
        offline.read(&mut expected).unwrap();
        for (i, (&a, &b)) in heard.iter().zip(&expected).enumerate() {
            assert_eq!(a, b, "{kind:?} sample {i}");
        }

        ui.action(Action::ListenEffect(Some(EffectListen {
            node: id,
            effect: KIND,
            band: Some(MultibandBand::High.listen_id()),
        })));
        no_heap(|| audio.render(&mut heard));
        offline.read(&mut expected).unwrap();
        assert!(expected.iter().any(|frame| frame[0].abs() > 0.01));
        assert!(heard.iter().all(|frame| frame[0].abs() < 0.003));
        let mut status = AudioStatus::default();
        ui.poll(&mut status);
        assert!(status.multiband[&id][0] < -1.);
        assert_eq!(&status.multiband[&id][1..], &[0.; 2]);

        ui.action(Action::ListenEffect(None));
        no_heap(|| audio.render(&mut heard));
        offline.read(&mut expected).unwrap();
        for (i, (&a, &b)) in heard.iter().zip(&expected).enumerate() {
            assert_eq!(a, b, "{kind:?} sample {i}");
        }
    }
}
