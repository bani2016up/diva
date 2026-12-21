use crate::{
    Layout,
    dsp::{DelayLine, EffectUnit, Splitter, alignment, amplitude, balance},
    splitter_preview,
};
use diva_domain::*;

const RATE: u32 = 48_000;
impl crate::dsp::EffectValues for &Controls {
    fn value(self, key: Param) -> f64 {
        self[&key]
    }
    fn band(self, _index: usize, _key: Param) -> f64 {
        unreachable!("these fixtures have no extra bands")
    }
}

fn impulse(i: usize) -> [f32; 2] {
    if i == 0 { [0.75, -0.5] } else { [0.; 2] }
}

#[test]
fn mono_pan_and_stereo_balance_keep_unity_headroom() {
    assert_eq!(balance([2., -3.], Layout::Stereo, 0.), [2., -3.]);
    let center = balance([1., 1.], Layout::Mono, 0.);
    for sample in center {
        assert!((sample - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6)
    }
    for layout in [Layout::Mono, Layout::Stereo] {
        let l = balance([1.; 2], layout, -100.);
        let r = balance([1.; 2], layout, 100.);
        assert!((l[0] - 1.).abs() < 1e-6 && l[1].abs() < 1e-6);
        assert!((r[1] - 1.).abs() < 1e-6 && r[0].abs() < 1e-6);
    }
    assert_eq!(amplitude(0.), 1.);
    assert!((amplitude(6.) - 1.9952623).abs() < 1e-6);
}

#[test]
fn wet_delay_and_signed_remainder_cancel_at_unity_with_reset_on_switch() {
    let mut split = Splitter::new(RATE, 0);
    let delay = Controls::from([(Param::Time, 40.), (Param::Feedback, 50.)]);
    for i in 0..6000 {
        let x = impulse(i);
        let (a, b) = split.process(x, Effect::Delay, &delay, false);
        if i == 0 {
            assert_eq!(a, [0.; 2]);
            assert_eq!(b, x)
        }
        if i == 1920 {
            assert_eq!(a, impulse(0));
            assert_eq!(b, [-0.75, 0.5])
        }
        if i == 3840 {
            assert_eq!(a, [0.375, -0.25])
        }
        for c in 0..2 {
            assert!((a[c] + b[c] - x[c]).abs() < 1e-6)
        }
    }
    let paused = split.process(impulse(0), Effect::Eq, &Controls::new(), true);
    assert_eq!(paused, (impulse(0), [0.; 2]));
    for _ in 0..4096 {
        assert_eq!(
            split.process([0.; 2], Effect::Delay, &delay, false),
            ([0.; 2], [0.; 2])
        );
    }
}

#[test]
fn each_splitter_preset_and_a_two_stage_chain_recover_the_input() {
    let mut s1 = Splitter::new(RATE, 0);
    let mut s2 = Splitter::new(RATE, 0);
    let saturation = Controls::from([(Param::Drive, 9.), (Param::SaturatorMix, 88.)]);
    for kind in Effect::ALL {
        let parameters = Node::new(NodeKind::Effect(kind), "Effect", 0., 0.).controls;
        for i in 0..32_000 {
            let x = [(i as f32 * 0.05).cos(), -(i as f32 * 0.017).sin()];
            let (a, b) = s1.process(x, kind, &parameters, false);
            let (c, d) = s2.process(b, Effect::Saturator, &saturation, false);
            for channel in 0..2 {
                let recovered = a[channel] + (c[channel] + d[channel]);
                assert!((recovered - x[channel]).abs() < 5e-7, "{kind:?} {i}");
            }
        }
    }
}

#[test]
fn align_shorter_paths_for_lookahead_and_never_erase_musical_echoes() {
    let (latency, delays) = alignment(&[0, 240, 96]);
    assert_eq!((latency, delays), (240, vec![240, 0, 144]));
    let mut short = DelayLine::<[f32; 2]>::new(240);
    let mut late = DelayLine::<[f32; 2]>::new(240);
    let mut effect = EffectUnit::new(Effect::Delay, RATE, 0);
    let delay = Controls::from([(Param::Time, 40.), (Param::Feedback, 0.)]);
    assert_eq!(effect.latency(), 0);
    for i in 0..2400 {
        let x = impulse(i);
        let wet = effect.process(x, &delay, false);
        let a = late.delay(wet, 240);
        let aligned = short.delay(x, 240);
        let b = [aligned[0] - a[0], aligned[1] - a[1]];
        if i == 2160 {
            assert_eq!(a, impulse(0));
            assert_eq!(b, [-0.75, 0.5]);
        }
        let recovered = [a[0] + b[0], a[1] + b[1]];
        assert_eq!(recovered, if i == 240 { impulse(0) } else { [0.; 2] });
    }
    short.reset();
    assert_eq!(short.delay([1.; 2], 240), [0.; 2]);
    assert_eq!(short.delay([2.; 2], 0), [2.; 2]);
}

#[test]
fn eq_cuts_low_frequencies_and_boosts_the_high_shelf() {
    fn rms(hz: f32, shelf: f64) -> f32 {
        let mut unit = EffectUnit::new(Effect::Eq, RATE, 0);
        let eq = Controls::from([
            (Param::LowCut, 180.),
            (Param::HighShelf, shelf),
            (Param::ShelfFrequency, 5000.),
        ]);
        let mut power = 0.;
        for i in 0..24_000 {
            let frame = unit.process(
                [(std::f32::consts::TAU * hz * i as f32 / 48_000.).sin(), 0.],
                &eq,
                false,
            );
            assert_eq!(frame[1], 0.);
            if i >= 12_000 {
                power += frame[0] * frame[0]
            }
        }
        (power / 12_000.).sqrt()
    }
    assert!(rms(45., 0.) < 0.08);
    assert!((rms(1500., 0.) - 0.707).abs() < 0.01);
    assert!(rms(14000., 6.) > 1.3);
}

#[test]
fn reverberation_is_stereo_wet_only_at_full_mix_and_decays_with_the_control() {
    fn tail(seconds: f64) -> f32 {
        let mut fx = EffectUnit::new(Effect::Reverb, RATE, 0);
        let mut room = Controls::from([(Param::Decay, seconds), (Param::ReverbMix, 100.)]);
        let mut late = 0.;
        let mut early = 0.;
        assert_eq!(fx.process([1., 0.], &room, false), [0.; 2]);
        for i in 1..36_000 {
            let [l, r] = fx.process([0.; 2], &room, false);
            if i < 12_000 {
                early += r * r;
            }
            if i > 24_000 {
                late += l * l + r * r;
            }
        }
        assert!(early > 0.00001, "{early}");
        fx.reset();
        for _ in 0..4096 {
            assert_eq!(fx.process([0.; 2], &room, false), [0.; 2]);
        }
        room.insert(Param::ReverbMix, 0.);
        assert_eq!(fx.process([0.75, -0.5], &room, false), [0.75, -0.5]);
        late
    }
    assert!(tail(3.0) > 10. * tail(0.25));
}

#[test]
fn linked_compressor_preserves_stereo_ratio_and_saturator_blends_in_parallel() {
    let x = [1.0, -0.35];
    let mut compressor = EffectUnit::new(Effect::Compressor, RATE, 0);
    let dynamics = Controls::from([(Param::Threshold, -12.), (Param::Ratio, 4.)]);
    let mut y = x;
    for _ in 0..9600 {
        y = compressor.process(x, &dynamics, false);
    }
    assert!((y[0] - amplitude(-9.)).abs() < 0.002);
    assert!((y[1] + 0.35 * y[0]).abs() < 1e-6);
    assert_eq!(compressor.process(x, &dynamics, true), x);
    let mut saturation = EffectUnit::new(Effect::Saturator, RATE, 0);
    let drive = |mix| Controls::from([(Param::Drive, 18.), (Param::SaturatorMix, mix)]);
    assert_eq!(saturation.process(x, &drive(0.), false), x);
    assert_eq!(saturation.process(x, &drive(100.), true), x);
    let wet = saturation.process(x, &drive(100.), false);
    assert!(wet[0] <= 1. && wet[1] < -0.9);
    let half = saturation.process(x, &drive(50.), false);
    assert!((half[1] - (x[1] + wet[1]) * 0.5).abs() < 1e-6);
}

#[test]
fn synthetic_comparison_uses_the_two_direct_send_gains_exactly_once() {
    let mut p = Project::new("Preview");
    let split = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    let blend = Node::new(NodeKind::Blender, "Blend", 0., 0.);
    let (s, b) = (split.id, blend.id);
    p.connections.extend([
        Connection::new(&split, Port::B, &blend, 0),
        Connection::new(&split, Port::A, &blend, 0),
    ]);
    p.nodes.extend([split, blend]);
    let flat = splitter_preview(&p, s, Some(b), Time::ZERO).unwrap();
    assert_eq!(flat.input.len(), 12_000);
    assert!(flat.matches_input && flat.difference < 1e-10);
    p.connections[0].controls.insert(Param::Send, -12.);
    let edited = splitter_preview(&p, s, Some(b), Time::ZERO).unwrap();
    assert!(!edited.matches_input && edited.difference > 0.01);
    for i in 0..edited.input.len() {
        assert!((edited.sum[i] - edited.a[i] - amplitude(-12.) * edited.b[i]).abs() < 1e-6);
    }
}

fn boosted_splitter(bands: usize) -> (Project, Id, Id) {
    let mut project = Project::new("Preview");
    let mut split = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    let blend = Node::new(NodeKind::Blender, "Blend", 0., 0.);
    let (s, b) = (split.id, blend.id);
    project.connections.extend([
        Connection::new(&split, Port::A, &blend, 0),
        Connection::new(&split, Port::B, &blend, 0),
    ]);
    for _ in 0..bands {
        let mut band = EqBand::default();
        band.controls.insert(Param::Frequency, 20.);
        band.controls.insert(Param::Gain, 9.);
        split.bands.push(band);
    }
    project.nodes.extend([split, blend]);
    (project, s, b)
}

#[test]
fn comparison_rejects_non_finite_samples_before_reporting_a_match() {
    let (project, split, blend) = boosted_splitter(100);
    for pair in [None, Some(blend)] {
        let error = splitter_preview(&project, split, pair, Time::ZERO).unwrap_err();
        assert!(matches!(error, crate::EngineError::NonFinitePreview));
    }
}

#[test]
fn comparison_rejects_unequal_sends_that_overflow_the_f32_sum() {
    let (mut project, split, blend) = boosted_splitter(86);
    let branch = splitter_preview(&project, split, None, Time::ZERO).unwrap();
    assert!(branch.a.iter().chain(&branch.b).all(|x| x.is_finite()));
    project.connections[0].controls.insert(Param::Send, 12.);
    project.connections[1].controls.insert(Param::Send, -48.);
    assert!(matches!(
        splitter_preview(&project, split, Some(blend), Time::ZERO),
        Err(crate::EngineError::NonFinitePreview)
    ));
}

#[test]
fn comparison_detects_finite_cancellation_in_the_actual_splitter_outputs() {
    for bands in [16, 17, 86] {
        let (project, split, blend) = boosted_splitter(bands);
        for pair in [None, Some(blend)] {
            let plot = splitter_preview(&project, split, pair, Time::ZERO).unwrap();
            assert!(plot.sum.iter().all(|sample| sample.is_finite()));
            assert!(
                plot.sum
                    .iter()
                    .zip(&plot.input)
                    .any(|(&sum, &input)| sum == 0. && input != 0.)
            );
            for i in 0..plot.input.len() {
                assert_eq!(plot.sum[i], plot.a[i] + plot.b[i]);
            }
            // With 16 bands only the f32 comparison detects the loss.
            assert_eq!(plot.difference < 1e-10, bands == 16);
            assert!(plot.precision_loss && !plot.matches_input, "{bands} bands");
        }
    }
}

#[test]
fn comparison_rejects_overflow_of_equal_sends_even_if_the_double_sum_cancels() {
    let (mut project, split, blend) = boosted_splitter(86);
    for edge in &mut project.connections {
        edge.controls.insert(Param::Send, 12.);
    }
    assert!(matches!(
        splitter_preview(&project, split, Some(blend), Time::ZERO),
        Err(crate::EngineError::NonFinitePreview)
    ));
}

#[test]
fn comparison_plots_the_actual_weighted_samples_for_ordinary_bands() {
    let (mut project, split, blend) = boosted_splitter(2);
    let unity = splitter_preview(&project, split, Some(blend), Time::ZERO).unwrap();
    assert!(unity.matches_input && !unity.precision_loss);
    project.connections[0].controls.insert(Param::Send, -6.);
    project.connections[1].controls.insert(Param::Send, -12.);
    let edited = splitter_preview(&project, split, Some(blend), Time::ZERO).unwrap();
    assert!(!edited.matches_input && !edited.precision_loss);
    for i in 0..edited.input.len() {
        assert_eq!(
            edited.sum[i],
            amplitude(-6.) * edited.a[i] + amplitude(-12.) * edited.b[i]
        );
    }
}

#[test]
fn comparison_checks_both_precision_thresholds_without_capping_gain() {
    for bands in [4, 5] {
        let (project, split, blend) = boosted_splitter(bands);
        let plot = splitter_preview(&project, split, Some(blend), Time::ZERO).unwrap();
        let max_error = plot
            .a
            .iter()
            .zip(&plot.b)
            .zip(&plot.input)
            .map(|((a, b), input)| (a + b - input).abs())
            .fold(0., f32::max);
        assert!(plot.difference < 1e-10);
        assert_eq!(plot.sample_difference, max_error);
        assert_eq!(max_error < 1e-6, bands == 4);
        assert_eq!(plot.matches_input, max_error < 1e-6);
    }
    // A very small Send edit rounds to unity in f32 but changes the reference sum.
    let (mut project, split, blend) = boosted_splitter(0);
    project.connections[0].controls.insert(Param::Send, 1e-7);
    let plot = splitter_preview(&project, split, Some(blend), Time::ZERO).unwrap();
    assert_eq!(amplitude(1e-7), 1.);
    assert!(plot.difference >= 1e-10 && plot.sample_difference < 1e-6);
    assert!(!plot.matches_input && !plot.precision_loss);
}
