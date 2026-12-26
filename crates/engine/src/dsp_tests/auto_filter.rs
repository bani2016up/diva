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
    assert_eq!(effect.selector(), Some(30));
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

#[test]
fn auto_filter_response_plot_matches_measured_frequency_and_phase_cancellation() {
    use crate::AutoFilterResponse;

    for rate in [44_100, 48_000] {
        for mode in 0..4 {
            for (slope, blend) in [(0., 100.), (1., 100.), (1., 52.)] {
                let keys = settings(
                    effect(),
                    [
                        ("Response", f64::from(mode)),
                        ("Slope", slope),
                        ("Resonance", 82.),
                        ("Blend", blend),
                        ("Cutoff", 1000.),
                    ],
                );
                let plot = AutoFilterResponse::from_controls(|p| keys[&p]);
                for hz in [200., 950., 1000., 1050., 5000.] {
                    let analytic = 10_f64.powf(plot.magnitude_db(rate, hz) / 20.);
                    let actual = measured(effect(), rate, hz, &keys);
                    assert!(
                        (analytic - actual).abs() < 0.00015,
                        "{rate} Hz, response {mode}, slope {slope}, blend {blend}%, {hz} Hz: {analytic} vs {actual}"
                    );
                }
            }
        }
    }
}

#[test]
fn auto_filter_live_cutoff_follows_sync_and_free_lfo_and_uses_automated_base() {
    use crate::{
        AudioStatus, Offline, audio_player_tests,
        live::{Action, Controller},
    };
    use diva_domain::{Command, Connection, Port, Session, Target, Time};

    let dir = tempfile::tempdir().unwrap();
    let (dry, paths) = audio_player_tests::song(dir.path());
    for (rate, bpm, sync, period) in [
        (48_000, 120., true, 24_000),
        (44_100, 60., true, 44_100),
        (44_100, 60., false, 22_050),
    ] {
        let mut p = dry.clone();
        p.bpm = bpm;
        let mut filter = Node::new(NodeKind::Effect(effect()), "Auto Filter", 0., 0.);
        filter.controls.insert(Param::AutoFilterCutoff, 1400.);
        let cutoff = Target::Node(filter.id, Param::AutoFilterCutoff);
        let mut lfo = Node::new(NodeKind::Lfo, "Quarter-note sweep", 0., 0.);
        if !sync {
            lfo.sync.remove(&Param::LfoRate);
            lfo.controls.insert(Param::LfoRate, 2.);
        }
        let route = Connection::modulation(&lfo, &filter, cutoff, 0.05);
        let route_id = route.id;
        let id = filter.id;
        p.connections[0].to = id;
        p.connections
            .extend([Connection::new(&filter, Port::Out, p.master(), 0), route]);
        p.nodes.extend([filter, lfo]);
        let mut session = Session::new(p).unwrap();
        for command in [
            Command::AddCurve(cutoff),
            Command::SetPoint(cutoff, Time::ZERO, 1400.),
            Command::SetPoint(cutoff, Time::new(1, 4), 1700.),
        ] {
            session.execute(command).unwrap();
        }
        let p = session.project();
        let mut live = vec![[0.; 2]; 5 * period / 4];
        let mut offline = live.clone();
        let (mut ui, mut audio) = Controller::channel(rate).unwrap();
        ui.update(p, &paths).unwrap();
        ui.action(Action::Play);
        let mut previous = 0;
        for (frame, sign) in [
            (period / 4, 1.),
            (3 * period / 4, -1.),
            (5 * period / 4, 1.),
        ] {
            for slice in live[previous..frame].chunks_mut(193) {
                no_heap(|| audio.render(slice));
            }
            previous = frame;
            let mut status = AudioStatus::default();
            ui.poll(&mut status);
            let reading = status.modulation[&route_id];
            assert!((reading.source - sign).abs() < 1e-5, "{bpm} BPM at {frame}");
            let actual_cutoff = status.auto_filters[&id].cutoff_hz();
            assert!((actual_cutoff - reading.value).abs() < 3.);
            assert!((actual_cutoff - reading.base) * sign > 890., "{reading:?}");
            assert!(reading.base > 1400.);
        }
        let mut renderer = Offline::new(p, &paths, rate, Time::ZERO, Time::ONE, 0.).unwrap();
        for slice in offline.chunks_mut(101) {
            assert_eq!(renderer.read(slice).unwrap(), slice.len());
        }
        assert_eq!(live, offline);

        let curve = p.curve(cutoff).unwrap().clone();
        session.execute(Command::Disconnect(route_id)).unwrap();
        let p = session.project();
        assert_eq!(p.curve(cutoff), Some(&curve));
        assert_eq!(
            p.node(id).unwrap().controls[&Param::AutoFilterCutoff],
            1400.
        );
        let mut renderer = Offline::new(p, &paths, rate, Time::ZERO, Time::ONE, 0.).unwrap();
        renderer.read(&mut offline).unwrap();
        assert!(
            live.iter()
                .zip(offline)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.002),
            "the automated cutoff must audibly change when the modulation cable is removed"
        );
    }
}
