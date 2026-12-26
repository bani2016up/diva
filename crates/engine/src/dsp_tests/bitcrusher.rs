use super::*;
use crate::{
    Offline, audio_player_tests,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
};
use std::f64::consts::TAU;

fn controls(values: impl IntoIterator<Item = (Param, f64)>) -> Controls {
    let mut defaults =
        Node::new(NodeKind::Effect(Effect::Bitcrusher), "Bitcrusher", 0., 0.).controls;
    defaults.extend([(Param::CrusherDepth, 0.), (Param::CrusherMix, 100.)]);
    defaults.extend(values);
    defaults
}

#[test]
fn ramp_counts_eight_levels_at_three_bits_without_changing_cadence() {
    let mut unit = EffectUnit::new(Effect::Bitcrusher, RATE, 0);
    let params = controls([(Param::CrusherDepth, 3.)]);
    let mut levels: Vec<_> = (0..=1024)
        .map(|i| unit.process([i as f32 / 512. - 1.; 2], &params, false)[0])
        .collect();
    levels.dedup();
    assert_eq!(levels, [-1., -0.75, -0.5, -0.25, 0., 0.25, 0.5, 0.75]);
    assert_eq!(unit.process([0.; 2], &params, false), [0.; 2]);
}

#[test]
fn holds_preserve_unquantized_stereo_samples_at_integer_and_fractional_rates() {
    for frequency in [12_000., 6400.] {
        let params = controls([(Param::CrusherHold, 1.), (Param::CrusherRate, frequency)]);
        let mut unit = EffectUnit::new(Effect::Bitcrusher, RATE, 0);
        let ramp = |i: usize| [(i as f32 + 1.) / 656., -(i as f32 + 7.) / 1136.];
        let mut capture = 0;
        let mut nth = 1;
        for i in 0..400 {
            if i as f64 >= (f64::from(RATE) * nth as f64 / frequency).ceil() {
                capture = i;
                nth += 1;
            }
            assert_eq!(
                unit.process(ramp(i), &params, false),
                ramp(capture),
                "{frequency} Hz at frame {i}"
            );
        }
    }
}

fn tone_amplitude(input: f64, output: f64, pre: f64, post: f64) -> f64 {
    let mut unit = EffectUnit::new(Effect::Bitcrusher, RATE, 0);
    let params = controls([
        (Param::CrusherHold, 1.),
        (Param::CrusherRate, 8000.),
        (Param::CrusherPreFilter, pre),
        (Param::CrusherPostFilter, post),
    ]);
    let mut sine = 0.;
    let mut cosine = 0.;
    for i in 0..2 * RATE {
        let t = f64::from(i) / f64::from(RATE);
        let frequency = TAU * input * t;
        let frame = [frequency.sin() as f32; 2];
        let wet = f64::from(unit.process(frame, &params, false)[0]);
        if i >= RATE {
            let (s, c) = (TAU * output * t).sin_cos();
            sine += wet * s;
            cosine += wet * c;
        }
    }
    2. * sine.hypot(cosine) / f64::from(RATE)
}

#[test]
fn pre_filter_rejects_the_source_of_an_alias_and_post_filter_attenuates_its_image() {
    // At 8 kHz the 6 kHz tone folds to 2 kHz. A hold also produces a 6 kHz image.
    let alias = tone_amplitude(6000., 2000., 0., 0.);
    let image = tone_amplitude(6000., 6000., 0., 0.);
    assert!(alias > 0.8 && image > 0.25, "{alias}, {image}");
    assert!(tone_amplitude(6000., 2000., 1400., 0.) < alias * 0.30);
    assert!(tone_amplitude(6000., 2000., 0., 3500.) > alias * 0.80);
    assert!(tone_amplitude(6000., 6000., 0., 3500.) < image * 0.60);
    assert!(tone_amplitude(300., 300., 1400., 3500.) > 0.95);
}

#[test]
fn jitter_varies_one_stereo_clock_and_repeats_after_reset() {
    let mut unit = EffectUnit::new(Effect::Bitcrusher, RATE, 0);
    let params = controls([
        (Param::CrusherHold, 1.),
        (Param::CrusherRate, 1200.),
        (Param::CrusherJitter, 25.),
    ]);
    let render = |unit: &mut EffectUnit| -> Vec<[f32; 2]> {
        (0..1500)
            .map(|i| {
                let v = (i as f32 + 1.) / 2048.;
                unit.process([v, -v], &params, false)
            })
            .collect()
    };
    let original = render(&mut unit);
    let times: Vec<_> = original
        .windows(2)
        .enumerate()
        .filter_map(|(i, pair)| (pair[0] != pair[1]).then_some(i + 1))
        .collect();
    assert!(times.len() > 25);
    for delta in times.windows(2).map(|p| p[1] - p[0]) {
        assert!((30..=50).contains(&delta));
    }
    assert!(times.windows(2).any(|p| p[1] - p[0] != 40));
    assert!(original.iter().all(|[l, r]| *l == -*r));
    assert_eq!(
        render(&mut EffectUnit::new(Effect::Bitcrusher, RATE, 0)),
        original
    );
    unit.reset();
    assert_eq!(render(&mut unit), original);
}

#[test]
fn gain_stages_mix_bypass_and_parallel_paths_keep_zero_technical_latency() {
    let mut unit = EffectUnit::new(Effect::Bitcrusher, RATE, 0);
    let neutral = controls([]);
    let rate_at_device = controls([
        (Param::CrusherHold, 1.),
        (Param::CrusherRate, f64::from(RATE)),
    ]);
    let gains = controls([(Param::CrusherDrive, 12.), (Param::CrusherTrim, -12.)]);
    assert_eq!(unit.latency(), 0);
    let input = [1.32, -0.795];
    assert_eq!(unit.process(input, &neutral, false), input);
    assert_eq!(unit.process(input, &rate_at_device, false), input);
    assert_eq!(unit.process([1.3, -1.], &rate_at_device, false), [1.3, -1.]);
    let restored = unit.process(input, &gains, false);
    for channel in 0..2 {
        assert!((restored[channel] - input[channel]).abs() < 1e-6);
    }

    let mut project = Project::new("Parallel");
    let mut splitter = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    splitter
        .controls
        .insert(Param::Effect, Effect::Bitcrusher.selector().unwrap() as f64);
    project.nodes.push(splitter.clone());
    let mut splitter = Splitter::for_node(&project, &splitter, RATE);
    assert_eq!(splitter.latency(), 0);
    let mut wet = controls([
        (Param::CrusherDepth, 4.),
        (Param::CrusherMix, 70.),
        (Param::CrusherHold, 1.),
        (Param::CrusherRate, 2271.75),
        (Param::CrusherDrive, 24.),
        (Param::CrusherPreFilter, 2000.),
        (Param::CrusherPostFilter, 2400.),
        (Param::CrusherJitter, 25.),
    ]);
    no_heap(|| {
        for i in 0..50_000 {
            let frame = [(i as f32 * 0.489).sin(), (i as f32 * 0.13).cos()];
            let bypass = (21_000..23_000).contains(&i);
            let standalone = unit.process(frame, &wet, bypass);
            let (a, b) = splitter.process(frame, Effect::Bitcrusher, &wet, bypass);
            if bypass {
                assert_eq!((standalone, a, b), (frame, frame, [0.; 2]));
            } else {
                for channel in 0..2 {
                    assert!(standalone[channel].is_finite() && standalone[channel].abs() <= 1.);
                    assert!((a[channel] + b[channel] - frame[channel]).abs() < 1e-6);
                }
            }
        }
    });
    wet.insert(Param::CrusherMix, 0.);
    assert_eq!(unit.process(input, &wet, false), input);
}

#[test]
fn live_callback_and_offline_match_sync_and_free_through_different_block_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = audio_player_tests::song(dir.path());
    let mut unit = Node::new(NodeKind::Effect(Effect::Bitcrusher), "Samples", 0., 0.);
    unit.controls.extend(controls([(Param::CrusherHold, 1.)]));
    let id = unit.id;
    project.connections[0].to = id;
    project
        .connections
        .push(Connection::new(&unit, Port::Out, project.master(), 0));
    project.nodes.push(unit);
    let mut session = Session::new(project).unwrap();
    let target = Target::Node(id, Param::CrusherRate);
    for (bpm, free, period) in [
        (120., false, 750),
        (60., false, 1500),
        (120., true, 480),
        (60., true, 480),
    ] {
        session.execute(Command::SetTempo(bpm)).unwrap();
        if free {
            session.execute(Command::SetValue(target, 100.)).unwrap();
        }
        let p = session.project();
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        assert_eq!(ui.update(p, &paths).unwrap(), Edit::Plan);
        ui.action(Action::Play);
        let mut frames = vec![[0.; 2]; 2 * period + 1];
        for chunk in frames.chunks_mut(71) {
            no_heap(|| audio.render(chunk));
        }
        assert!(frames[..period].iter().all(|f| *f == frames[0]));
        assert!(
            frames[period..2 * period]
                .iter()
                .all(|f| *f == frames[period])
        );
        assert_ne!(frames[0], frames[period]);
        assert_ne!(frames[2 * period], frames[period]);
        let mut offline = Offline::new(p, &paths, RATE, Time::ZERO, Time::ONE, 0.).unwrap();
        let mut output = vec![[0.; 2]; frames.len()];
        for chunk in output.chunks_mut(193) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(frames, output);
    }
}
