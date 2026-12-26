use super::*;
use std::f32::consts::TAU;

fn controls(effect: Effect) -> Controls {
    Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.).controls
}

fn harmonics(samples: &[f32]) -> f64 {
    let magnitude = |harmonic| {
        let (re, im) = samples
            .iter()
            .enumerate()
            .fold((0., 0.), |(re, im), (i, &amplitude)| {
                let (s, c) = (TAU * (i % 96) as f32 * harmonic as f32 / 96.).sin_cos();
                (re + f64::from(c * amplitude), im + f64::from(s * amplitude))
            });
        re.hypot(im)
    };
    (magnitude(2) + magnitude(3)) / magnitude(1)
}

#[test]
fn guitar_amp_modes_increase_harmonics_without_crossfeeding_channels() {
    let effect = Effect::GuitarAmp;
    let mut setup = controls(effect);
    let response: Vec<_> = (0..3)
        .map(|mode| {
            let mut unit = EffectUnit::new(effect, RATE, 0);
            setup.insert(Param::GuitarAmpMode, f64::from(mode));
            assert_eq!(unit.latency(), 0);
            let mut samples = Vec::new();
            for i in 0..9_600 {
                let dry = [0.2 * (TAU * (i % 96) as f32 / 96.).sin(), 0.];
                let [left, right] = unit.process(dry, &setup, false);
                assert!(left.is_finite() && left.abs() <= 1.5);
                assert_eq!(right, 0.);
                if i >= 4_800 {
                    samples.push(left);
                }
            }
            assert_eq!(unit.process([0.75, -0.5], &setup, true), impulse(0));
            assert_eq!(unit.process([0.; 2], &setup, false), [0.; 2]);
            harmonics(&samples)
        })
        .collect();
    assert!(response[0] < 0.03, "{response:?}");
    assert!(response[0] + 0.03 < response[1], "{response:?}");
    assert!(response[1] + 0.06 < response[2], "{response:?}");
}

#[test]
fn guitar_cabinet_voicings_filter_stereo_and_reset_at_supported_rates() {
    let effect = Effect::GuitarCabinet;
    let mut setup = controls(effect);
    for rate in [8_000, 44_100, 48_000, 96_000, 384_000] {
        let mut transfer = |voicing: f64, hz: f32| {
            let mut unit = EffectUnit::new(effect, rate, 0);
            assert_eq!(unit.latency(), 0);
            setup.insert(Param::GuitarCabinetVoicing, voicing);
            let mut power = 0.;
            for i in 0..rate / 8 {
                let a = 0.5 * (TAU * i as f32 * hz / rate as f32).sin();
                let [l, r] = unit.process([a, -2. * a], &setup, false);
                assert!(l.is_finite() && r.is_finite());
                assert_eq!(r, -2. * l);
                if i > rate / 16 {
                    power += l * l;
                }
            }
            unit.reset();
            assert_eq!(unit.process([0.; 2], &setup, false), [0.; 2]);
            power
        };
        let open = transfer(0., 500.);
        let closed = transfer(1., 500.);
        let high = (rate as f32 * 0.43).min(10_000.);
        assert!(open > 1. && closed > 1.);
        assert!(transfer(0., 28.) < open * 0.08);
        assert!(transfer(1., 28.) < closed * 0.08);
        assert!(transfer(0., high) < open * 0.4, "open treble at {rate} Hz");
        assert!(
            transfer(1., high) < closed * 0.4,
            "closed treble at {rate} Hz"
        );
        let open_body = transfer(0., 150.) / open;
        let closed_body = transfer(1., 150.) / closed;
        assert!((open_body - closed_body).abs() > 0.06);
    }
}

#[test]
fn guitar_effects_can_be_selected_in_splitter_and_recombine_at_unity() {
    for effect in [Effect::GuitarAmp, Effect::GuitarCabinet] {
        let project = Project::new("Guitar");
        let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        let selector = effect.selector().expect("registered Splitter effect");
        node.controls.insert(Param::Effect, selector as f64);
        let mut split = Splitter::for_node(&project, &node, RATE);
        assert!(split.prepared(effect));
        crate::live_tests::no_heap(|| {
            for i in 0..512 {
                let dry = impulse(i);
                let (a, b) = split.process(dry, effect, &node.controls, false);
                for channel in 0..2 {
                    assert!((a[channel] + b[channel] - dry[channel]).abs() < 1e-6);
                }
            }
        });
    }
}
