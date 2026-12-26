use super::*;

const SPACES: [&str; 4] = [
    "reverb-room",
    "reverb-hall",
    "reverb-plate",
    "reverb-modulated",
];

fn effect(id: &str) -> Effect {
    Effect::ALL
        .into_iter()
        .find(|effect| effect.info().id == id)
        .unwrap_or_else(|| panic!("missing registered space: {id}"))
}

fn key(kind: Effect, name: &str) -> Param {
    *kind
        .params()
        .iter()
        .find(|key| key.spec().name == name)
        .unwrap_or_else(|| panic!("{kind:?} is missing {name}"))
}

fn controls(kind: Effect, settings: &[(&str, f64)]) -> Controls {
    let mut defaults = Node::new(NodeKind::Effect(kind), "Space", 0., 0.).controls;
    for &(name, value) in settings {
        defaults.insert(key(kind, name), value);
    }
    defaults
}

fn render(kind: Effect, settings: &[(&str, f64)], len: usize) -> Vec<[f32; 2]> {
    let values = controls(kind, settings);
    let mut unit = EffectUnit::new(kind, RATE, 0);
    (0..len)
        .map(|i| unit.process(impulse(i), &values, false))
        .collect()
}

fn energy(frames: &[[f32; 2]]) -> f64 {
    frames.iter().flatten().map(|&x| f64::from(x).powi(2)).sum()
}

fn first(frames: &[[f32; 2]]) -> usize {
    frames
        .iter()
        .position(|frame| *frame != [0.; 2])
        .expect("an audible wet reflection")
}

#[test]
fn reverb_spaces_have_distinct_early_and_late_behavior() {
    let responses: Vec<_> = SPACES
        .map(effect)
        .into_iter()
        .map(|fx| render(fx, &[("Mix", 100.), ("Pre-delay", 0.)], RATE as usize))
        .collect();
    let firsts: Vec<_> = responses.iter().map(|v| first(v)).collect();
    assert!(firsts.iter().all(|&n| n > 0), "{firsts:?}");
    assert!(firsts[0] < firsts[1] && firsts[2] < firsts[1], "{firsts:?}");
    assert_ne!(responses[1], responses[3]);
    let early_fraction = |index: usize| {
        let response = &responses[index];
        energy(&response[..1920]) / energy(response)
    };
    assert!(early_fraction(0) > early_fraction(1));
    assert!(early_fraction(0) > early_fraction(2));
    assert!(energy(&responses[3][24_000..]) > 50. * energy(&responses[0][24_000..]));
}

#[test]
fn reverb_spaces_move_only_the_wet_path_and_clear_its_history() {
    for fx in SPACES.map(effect) {
        let common = &[("Mix", 100.), ("Modulation", 0.)];
        let now = render(fx, &[&common[..], &[("Pre-delay", 0.)]].concat(), 5000);
        let mut settings = [&common[..], &[("Pre-delay", 24.)]].concat();
        let later = render(fx, &settings, 5000);
        let offset = 1152;
        assert_eq!(first(&later), first(&now) + offset, "{fx:?}");
        assert_eq!(later[offset..], now[..5000 - offset], "{fx:?}");

        let mut unit = EffectUnit::new(fx, RATE, 0);
        assert_eq!(unit.latency(), 0, "{fx:?}");
        let mut values = controls(fx, &settings);
        unit.process(impulse(0), &values, false);
        assert_eq!(unit.process(impulse(0), &values, true), impulse(0));
        for _ in 0..5000 {
            assert_eq!(unit.process([0.; 2], &values, false), [0.; 2]);
        }
        unit.process(impulse(0), &values, false);
        unit.reset();
        for _ in 0..5000 {
            assert_eq!(unit.process([0.; 2], &values, false), [0.; 2]);
        }

        settings.extend([("Mix", 0.)]);
        values = controls(fx, &settings);
        assert_eq!(unit.process(impulse(0), &values, false), impulse(0));

        let mono = render(fx, &[("Mix", 100.), ("Width", 0.)], 10_000);
        assert!(mono.iter().all(|frame| frame[0] == frame[1]), "{fx:?}");
        assert!(energy(&mono) > 0.0001, "{fx:?}");
    }
}

#[test]
fn reverb_spaces_change_reflections_density_size_and_motion_independently() {
    for fx in SPACES.map(effect) {
        let impulse_with =
            |name, value| render(fx, &[("Mix", 100.), ("Pre-delay", 0.), (name, value)], 8000);
        let open = impulse_with("Reflections", 100.);
        let closed = impulse_with("Reflections", 0.);
        assert_ne!(open, closed, "{fx:?} reflections");

        let small = impulse_with("Size", 50.);
        let large = impulse_with("Size", 150.);
        assert!(first(&small) < first(&large), "{fx:?} size");

        assert_ne!(
            impulse_with("Diffusion", 0.),
            impulse_with("Diffusion", 100.),
            "{fx:?} diffusion"
        );
        assert_ne!(
            impulse_with("Modulation", 0.),
            impulse_with("Modulation", 100.),
            "{fx:?} modulation"
        );
    }
}
