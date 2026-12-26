use super::*;

fn changed(effect: Effect, values: &[(Param, f64)]) -> Controls {
    let mut controls = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.).controls;
    for &(key, value) in values {
        assert!(controls.insert(key, value).is_some());
    }
    controls
}

#[test]
fn delay_dual_times_and_wet_mix_preserve_the_dry_path() {
    let effect = Effect::Delay;
    let controls = changed(
        effect,
        &[
            (Param::Time, 250.),
            (Param::DelayRightTime, 375.),
            (Param::DelayStereo, 1.),
            (Param::Feedback, 50.),
            (Param::DelayMix, 25.),
        ],
    );
    let mut unit = EffectUnit::new(effect, RATE, 0);
    for frame in 0..36_001 {
        let expected = match frame {
            0 => [0.5625, -0.375],
            12_000 => [0.1875, 0.],
            18_000 => [0., -0.125],
            24_000 => [0.09375, 0.],
            36_000 => [0.046875, -0.0625],
            _ => [0.; 2],
        };
        assert_eq!(
            unit.process(impulse(frame), &controls, false),
            expected,
            "{frame}"
        );
    }
}

#[test]
fn delay_ping_pong_makes_a_mono_insert_alternate_between_channels() {
    let controls = changed(
        Effect::Delay,
        &[
            (Param::Time, 20.),
            (Param::DelayRightTime, 30.),
            (Param::DelayStereo, 2.),
            (Param::Feedback, 50.),
        ],
    );
    let mut unit = EffectUnit::new(Effect::Delay, RATE, 0);
    for frame in 0..5_761 {
        let input = if frame == 0 { [0.5; 2] } else { [0.; 2] };
        let expected = match frame {
            960 => [0.5, 0.],
            2_400 => [0., 0.25],
            3_360 => [0.125, 0.],
            4_800 => [0., 0.0625],
            5_760 => [0.03125, 0.],
            _ => [0.; 2],
        };
        assert_eq!(unit.process(input, &controls, false), expected, "{frame}");
    }
}

#[test]
fn delay_variants_are_distinct_at_the_same_time_and_feedback() {
    let mut traces = Vec::new();
    for effect in Effect::ALL {
        let Some(params) = effect.delay_parameters() else {
            continue;
        };
        let controls = changed(effect, &[(params.time, 85.), (params.feedback, 55.)]);
        let mut unit = EffectUnit::new(effect, RATE, 0);
        let mut trace = Vec::new();
        for frame in 0..96_000 {
            let wet = unit.process(impulse(frame), &controls, false);
            assert!(
                wet.into_iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.)
            );
            if frame < 60_000 {
                trace.push(wet);
            }
        }
        assert!(trace.iter().flatten().any(|sample| sample.abs() > 0.01));
        assert!(traces.iter().all(|prior| prior != &trace));
        traces.push(trace);
        unit.reset();
        for _ in 0..8_000 {
            assert_eq!(unit.process([0.; 2], &controls, false), [0.; 2]);
        }
    }
}

#[test]
fn delay_fade_and_repitch_retain_the_outgoing_signal_when_time_jumps() {
    for (mode, first, settled) in [(0., 0.75, 0.75), (1., 0.25, 0.75), (2., 0.25, 0.25)] {
        let mut unit = EffectUnit::new(Effect::Delay, RATE, 0);
        let mut controls = changed(
            Effect::Delay,
            &[
                (Param::Time, 20.),
                (Param::Feedback, 0.),
                (Param::DelayTransition, mode),
            ],
        );
        for frame in 0..=2500 {
            if frame == 1920 {
                controls.insert(Param::Time, 40.);
            }
            let input = if frame < 900 { [0.75; 2] } else { [0.25; 2] };
            let wet = unit.process(input, &controls, false);
            if frame == 1920 {
                assert_eq!(wet, [first; 2], "mode {mode}");
            }
            if frame == 2500 {
                assert_eq!(wet, [settled; 2], "mode {mode}");
            }
        }
    }
}

#[test]
fn delay_feedback_tone_leaves_the_first_echo_and_filters_later_repeats() {
    let controls = changed(
        Effect::Delay,
        &[
            (Param::Time, 10.),
            (Param::Feedback, 95.),
            (Param::DelayHighCut, 1200.),
        ],
    );
    let mut unit = EffectUnit::new(Effect::Delay, RATE, 0);
    for frame in 0..1020 {
        let wet = unit.process(impulse(frame), &controls, false);
        match frame {
            480 => assert_eq!(wet, impulse(0)),
            960 => assert!(wet[0] > 0. && wet[0] < 0.2),
            961 => assert!(wet[0] > 0.),
            _ => {}
        }
    }
    assert_eq!(unit.process([0.6, -0.5], &controls, true), [0.6, -0.5]);
    for _ in 0..1020 {
        assert_eq!(unit.process([0.; 2], &controls, false), [0.; 2]);
    }
}

#[test]
fn delay_modulation_and_colored_feedback_stay_bounded_in_splitter() {
    let project = Project::new("Split echoes");
    for effect in [
        Effect::Delay,
        Effect::TapeDelay,
        Effect::DiffuseDelay,
        Effect::RhythmDelay,
        Effect::LofiDelay,
    ] {
        let params = effect.delay_parameters().unwrap();
        let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        for (key, value) in [
            (Param::Effect, effect.selector().unwrap() as f64),
            (params.time, 27.),
            (params.right_time, 16.),
            (params.stereo, 2.),
            (params.feedback, 95.),
            (params.mod_depth, 100. * 5. / 12.),
            (params.mod_rate, 3.),
            (params.low_cut, 150.),
            (params.high_cut, 10_000.),
        ] {
            node.controls.insert(key, value);
        }
        let mut split = Splitter::for_node(&project, &node, RATE);
        assert!(split.prepared(effect));
        assert_eq!(split.latency(), 0);
        let mut tail_peak = 0_f32;
        crate::live_tests::no_heap(|| {
            for frame in 0..192_000 {
                let input = if frame < 8400 {
                    let t = frame as f32 / RATE as f32;
                    [(t * 800.).sin() * 0.5, (t * 910.).cos() * 0.45]
                } else {
                    [0.; 2]
                };
                let (a, b) = split.process(input, effect, &node.controls, false);
                for i in 0..2 {
                    assert!(a[i].is_finite() && a[i].abs() < 3.);
                    assert!((a[i] + b[i] - input[i]).abs() < 1e-6);
                    if frame >= 168_000 {
                        tail_peak = tail_peak.max(a[i].abs());
                    }
                }
            }
        });
        assert!(tail_peak < 0.001, "{effect:?}: {tail_peak}");
    }
}
