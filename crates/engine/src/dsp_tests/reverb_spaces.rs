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
    for (id, (response, first)) in SPACES.iter().zip(responses.iter().zip(firsts)) {
        let side: f64 = response.iter().map(|[l, r]| f64::from(l - r).powi(2)).sum();
        println!(
            "{id}: onset {:.2} ms, side {:.1}%, dry sample {:?}",
            1000. * first as f64 / f64::from(RATE),
            50. * side / energy(response),
            response[0],
        );
    }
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
        let wet_at = |pre_delay| [("Mix", 100.), ("Modulation", 0.), ("Pre-delay", pre_delay)];
        let now = render(fx, &wet_at(0.), 5000);
        let later = render(fx, &wet_at(24.), 5000);
        let offset = 1152;
        assert_eq!(first(&later), first(&now) + offset, "{fx:?}");
        assert_eq!(later[offset..], now[..5000 - offset], "{fx:?}");

        let mut unit = EffectUnit::new(fx, RATE, 0);
        assert_eq!(unit.latency(), 0, "{fx:?}");
        let mut values = controls(fx, &wet_at(24.));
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

        values.insert(key(fx, "Mix"), 0.);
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

fn band_energy(response: &[[f32; 2]], cutoff: f32, high: bool) -> f64 {
    let a = 1. - (-std::f32::consts::TAU * cutoff / RATE as f32).exp();
    let mut stages = [0.; 3];
    let mut power = 0.;
    for (i, &[l, r]) in response.iter().enumerate() {
        let mut frame = l + r;
        for state in &mut stages {
            *state += a * (frame - *state);
            frame = if high { frame - *state } else { *state };
        }
        if i >= RATE as usize / 2 {
            power += f64::from(frame).powi(2);
        }
    }
    power
}

#[test]
fn reverb_spaces_change_bass_and_treble_tail_times_in_the_feedback_path() {
    let fx = effect("reverb-hall");
    let probe = |low, high| {
        render(
            fx,
            &[
                ("Mix", 100.),
                ("Decay", 1.9),
                ("Modulation", 0.),
                ("Low decay", low),
                ("High decay", high),
            ],
            RATE as usize,
        )
    };
    let flat = probe(100., 100.);
    let less_bass = probe(25., 100.);
    let less_treble = probe(100., 10.);
    let bass = |response: &[_]| band_energy(response, 90., false);
    let treble = |response: &[_]| band_energy(response, 5800., true);
    println!(
        "Hall at 0.5–1 s: low-band change {:.1} dB, high-band change {:.1} dB",
        10. * (bass(&less_bass) / bass(&flat)).log10(),
        10. * (treble(&less_treble) / treble(&flat)).log10()
    );
    assert!(bass(&flat) > 4. * bass(&less_bass));
    assert!(treble(&flat) > 4. * treble(&less_treble));
    assert!(bass(&less_treble) > 0.6 * bass(&flat));
    assert!(treble(&less_bass) > 0.6 * treble(&flat));
}

#[test]
fn reverb_spaces_shared_returns_sum_and_stop_clears_the_tank() {
    use crate::{fixtures::reference, render::Player, render_tests::plan};

    let (mut project, oscillator, instrument) = reference();
    let second = Node::new(NodeKind::Instrument, "Second", 0., 0.);
    let kind = effect("reverb-room");
    let mut fx = Node::new(NodeKind::Effect(kind), "Drum room", 0., 0.);
    fx.controls.insert(key(kind, "Mix"), 100.);
    let first_send = Connection::new(project.node(instrument).unwrap(), Port::Out, &fx, 0);
    let second_send = Connection::new(&second, Port::Out, &fx, 0);
    let second_send_id = second_send.id;
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(oscillator).unwrap(), Port::Out, &second, 0),
        first_send,
        second_send,
        Connection::new(&fx, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([second, fx]);
    let mut single = project.clone();
    single.connections.retain(|c| c.id != second_send_id);

    let play = |project, block| {
        let mut player = Player::new(plan(project));
        player.play();
        let mut capture = vec![[0.; 2]; 42_000];
        for chunk in capture.chunks_mut(block) {
            player.render(chunk, &mut ()).unwrap();
        }
        (player, capture)
    };
    let (mut player, shared) = play(&project, 271);
    assert_eq!(shared, play(&project, 1024).1);
    let (_, one) = play(&single, 271);
    assert_eq!(shared[0], [0.; 2]);
    assert!(energy(&shared[24_000..28_000]) > 1e-4);
    assert!(energy(&shared[37_000..]) < energy(&shared[24_000..28_000]) / 20.);
    for (a, b) in shared.into_iter().zip(one) {
        for channel in 0..2 {
            assert!((a[channel] - 2. * b[channel]).abs() < 1e-6);
        }
    }

    player.stop();
    let mut after_stop = [[1.; 2]; 2000];
    player.render(&mut after_stop, &mut ()).unwrap();
    assert_eq!(after_stop, [[0.; 2]; 2000]);
    player.seek(Time::new(3, 8));
    player.play();
    player.render(&mut after_stop, &mut ()).unwrap();
    assert_eq!(after_stop, [[0.; 2]; 2000]);
}

#[test]
fn reverb_spaces_splitter_preview_covers_long_pre_delay_without_moving_dry() {
    let kind = effect("reverb-plate");
    let keys = kind.reverb_keys().unwrap();
    let mut node = Node::new(NodeKind::Splitter, "Predelayed plate", 0., 0.);
    node.controls
        .insert(Param::Effect, kind.selector().unwrap() as f64);
    node.sync.remove(&keys.pre_delay);
    node.controls.insert(keys.pre_delay, 6000.);
    node.controls.insert(keys.mix, 100.);
    let id = node.id;
    let mut project = Project::new("Long pre-delay");
    project.nodes.push(node);
    let preview = splitter_preview(&project, id, None, Time::ZERO).unwrap();
    assert_eq!(preview.input.len(), 52_000);
    assert!(preview.a[..48_000].iter().all(|sample| *sample == 0.));
    assert!(preview.a[48_000..].iter().any(|sample| sample.abs() > 0.01));
    assert_eq!(preview.b[..48_000], preview.input[..48_000]);
    assert!(preview.matches_input);
}

#[test]
#[ignore = "writes the original, level-matched Reverb listening examples"]
fn reverb_spaces_listening_fixture() {
    use std::{env, f32::consts::TAU, fs, path::PathBuf};

    let folder = PathBuf::from(env::var_os("DIVA_REVERB_AUDIO").expect("set DIVA_REVERB_AUDIO"));
    fs::create_dir_all(&folder).unwrap();
    let frames = RATE as usize * 22 / 10;
    let mut reel = Vec::with_capacity(frames * 8);
    let mut random = 731_u32;
    for (index, kind) in SPACES.map(effect).into_iter().enumerate() {
        let dry: Vec<_> = (0..frames)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let sample = match index {
                    0 => [0., 0.18, 0.45, 0.63]
                        .into_iter()
                        .filter(|&start| t >= start)
                        .map(|start| {
                            random ^= random << 13;
                            random ^= random >> 17;
                            random ^= random << 5;
                            let noise = random as f32 / u32::MAX as f32 * 2. - 1.;
                            let age = t - start;
                            let phase = TAU * (56. * age + 2.1 * (1. - (-48. * age).exp()));
                            0.31 * phase.sin() * (-41. * age).exp()
                                + 0.16 * noise * (-62. * age).exp()
                        })
                        .sum(),
                    1 | 2 if t < 0.79 => {
                        let fundamental = 126. + 6. * (TAU * 0.85 * t).sin();
                        let formants = [(510. + 540. * t, 220.), (1540. - 570. * t, 260.)];
                        let mut sample = 0.;
                        for harmonic in 1..=24 {
                            let h = harmonic as f32;
                            let f = h * fundamental;
                            let weight = formants
                                .iter()
                                .map(|&(center, width)| (-((f - center) / width).powi(2)).exp())
                                .sum::<f32>();
                            let phase =
                                126. * t + 6. * (1. - (TAU * 0.85 * t).cos()) / (TAU * 0.85);
                            sample += (weight + 0.08) * (TAU * h * phase).sin() / (h + 3.);
                        }
                        sample * 0.61 * (std::f32::consts::PI * t / 0.79).sin()
                    }
                    3 if t < 1.05 => {
                        let chord: f32 = [123.47, 146.83, 185., 220.]
                            .iter()
                            .map(|&f| (TAU * f * t).sin() + 0.17 * (TAU * 3. * f * t).sin())
                            .sum();
                        chord * 0.08 * (t * 8.).min(1.).min((1.05 - t) * 10.)
                    }
                    _ => 0.,
                };
                [sample; 2]
            })
            .collect();

        let mut unit = EffectUnit::new(kind, RATE, 0);
        let values = controls(kind, &[]);
        let wet: Vec<_> = dry
            .iter()
            .map(|&x| unit.process(x, &values, false))
            .collect();
        let gain = (energy(&dry) / energy(&wet)).sqrt() as f32;
        println!("{kind:?} wet gain {gain:.3}");
        reel.extend(dry);
        reel.extend(wet.into_iter().map(|mut frame| {
            frame.iter_mut().for_each(|x| *x *= gain);
            frame
        }));
    }

    let size = reel.len() as u32 * 4;
    let mut wave = b"RIFF".to_vec();
    wave.extend((36 + size).to_le_bytes());
    wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wave.extend(RATE.to_le_bytes());
    wave.extend((RATE * 4).to_le_bytes());
    wave.extend(b"\x04\0\x10\0data");
    wave.extend(size.to_le_bytes());
    for sample in reel.into_iter().flatten() {
        assert!(sample.is_finite() && sample.abs() <= 1.);
        wave.extend(((sample * 32767.) as i16).to_le_bytes());
    }
    fs::write(folder.join("reverb-spaces-ab.wav"), wave).unwrap();
}
