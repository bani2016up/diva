use super::*;

fn changed(effect: Effect, values: &[(&str, f64)]) -> Controls {
    let mut controls = Node::new(NodeKind::Effect(effect), effect.info().name, 0., 0.).controls;
    for &(key, value) in values {
        let key = serde_json::from_value(key.into()).unwrap();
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
            ("time", 250.),
            ("delayRightTime", 375.),
            ("delayStereo", 1.),
            ("feedback", 50.),
            ("delayMix", 25.),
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
            ("time", 20.),
            ("delayRightTime", 30.),
            ("delayStereo", 2.),
            ("feedback", 50.),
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
    for (id, prefix) in [
        ("delay", "delay"),
        ("tape-delay", "tapeDelay"),
        ("diffuse-delay", "diffuseDelay"),
        ("rhythm-delay", "rhythmDelay"),
        ("lofi-delay", "lofiDelay"),
    ] {
        let effect = serde_json::from_value(id.into()).unwrap();
        let base = if id == "delay" {
            "time".into()
        } else {
            format!("{prefix}Time")
        };
        let feedback = if id == "delay" {
            "feedback".into()
        } else {
            format!("{prefix}Feedback")
        };
        let controls = changed(effect, &[(&base, 85.), (&feedback, 55.)]);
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
