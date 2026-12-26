mod auto_filter;
mod bitcrusher;
mod chorus;
mod convolution;
mod delay;
mod flanger;
mod frequency_shifter;
mod gate;
mod guitar;
mod multiband;
mod phaser;
mod pitch_shifter;
mod reverb_spaces;
mod rhythm;
mod utility;

use crate::{
    Layout,
    dsp::{DelayLine, EffectUnit, Splitter, alignment, amplitude, balance},
    splitter_preview,
};
use diva_domain::*;

const RATE: u32 = 48_000;
impl crate::dsp::EffectValues for &Controls {
    fn value(self, key: Param) -> f64 {
        self.get(&key).copied().unwrap_or(key.spec().default)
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
    let project = Project::new("Time");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let ordinary = Splitter::for_node(&project, &node, RATE);
    assert!(!ordinary.prepared(Effect::Delay) && !ordinary.prepared(Effect::Reverb));
    node.controls
        .insert(Param::Effect, Effect::Delay.selector().unwrap() as f64);
    let mut split = Splitter::for_node(&project, &node, RATE);
    assert!(split.prepared(Effect::Delay));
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
    let project = Project::new("Cascade");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    node.controls
        .insert(Param::Effect, Effect::Saturator.selector().unwrap() as f64);
    let mut s2 = Splitter::for_node(&project, &node, RATE);
    let mut saturation = Node::new(NodeKind::Effect(Effect::Saturator), "Effect", 0., 0.).controls;
    saturation.extend([(Param::Drive, 9.), (Param::SaturatorMix, 88.)]);
    for kind in Effect::SPLITTER {
        node.controls
            .insert(Param::Effect, kind.selector().unwrap() as f64);
        let mut s1 = Splitter::for_node(&project, &node, RATE);
        let mut delay = DelayLine::new(s1.latency());
        let parameters = Node::new(NodeKind::Effect(kind), "Effect", 0., 0.).controls;
        for i in 0..32_000 {
            let x = [(i as f32 * 0.05).cos(), -(i as f32 * 0.017).sin()];
            let (a, b) = s1.process(x, kind, &parameters, false);
            let (c, d) = s2.process(b, Effect::Saturator, &saturation, false);
            let x = delay.delay(x, s1.latency());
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
            (Param::EqCutBypass, 0.),
            (Param::EqShelfBypass, 0.),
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
    let mut dynamics = diva_domain::Node::new(
        diva_domain::NodeKind::Effect(Effect::Compressor),
        "Compressor",
        0.,
        0.,
    )
    .controls;
    dynamics.extend([(Param::Threshold, -12.), (Param::Ratio, 4.)]);
    let mut y = x;
    for _ in 0..9600 {
        y = compressor.process(x, &dynamics, false);
    }
    assert!((y[0] - amplitude(-9.)).abs() < 0.002);
    assert!((y[1] + 0.35 * y[0]).abs() < 1e-6);
    assert_eq!(compressor.process(x, &dynamics, true), x);
    let mut saturation = EffectUnit::new(Effect::Saturator, RATE, 0);
    let drive = |mix| {
        let mut controls =
            Node::new(NodeKind::Effect(Effect::Saturator), "Effect", 0., 0.).controls;
        controls.extend([(Param::Drive, 18.), (Param::SaturatorMix, mix)]);
        controls
    };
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

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_flanger_sound_and_bypass_are_aligned_through_live_switches() {
    use crate::live_tests::no_heap;
    let mut p = Project::new("Split");
    let mut node = Node::new(NodeKind::Splitter, "A + B", 0., 0.);
    let id = node.id;
    p.nodes.push(node.clone());
    let ordinary = Splitter::for_node(&p, &node, RATE);
    assert_eq!(ordinary.latency(), 0);
    assert!(!ordinary.prepared(Effect::Hollow) && !ordinary.prepared(Effect::Jet));
    node.controls
        .insert(Param::Effect, Effect::Hollow.selector().unwrap() as f64);
    p.nodes[1] = node.clone();
    let mut session = Session::new(p).unwrap();
    let t = Target::Node(id, Param::Effect);
    session.execute(Command::AddCurve(t)).unwrap();
    session
        .execute(Command::SetPoint(
            t,
            Time::ONE,
            Effect::Jet.selector().unwrap() as f64,
        ))
        .unwrap();
    let mut split = Splitter::for_node(session.project(), &node, RATE);
    assert!(split.prepared(Effect::Hollow) && split.prepared(Effect::Jet));
    assert_eq!(split.latency(), 11);
    let mut jets = EffectUnit::new(Effect::Jet, RATE, 0);
    let mut hollow = EffectUnit::new(Effect::Hollow, RATE, 0);
    assert_eq!(jets.latency(), 0);
    assert_eq!(hollow.latency(), 11);
    let mut offset = DelayLine::new(11);
    let mut different = 0;
    no_heap(|| {
        for i in 0..9000 {
            let at = |n: usize| [(n as f32 * 0.025).sin(), (n as f32 * 0.064).cos()];
            let x = at(i);
            let aligned = if i < 11 { [0.; 2] } else { at(i - 11) };
            let kind = [Effect::Jet, Effect::Hollow, Effect::Eq][(i / 211) % 3];
            let bypass = i % 111 < 32;
            let (a, b) = split.process(x, kind, &node.controls, bypass);
            if bypass {
                assert_eq!(a, aligned);
                assert_eq!(b, [0.; 2]);
            }
            for channel in 0..2 {
                assert!((a[channel] + b[channel] - aligned[channel]).abs() < 1e-6);
            }
            let left = offset.delay(jets.process(x, &node.controls, false), 11);
            let right = hollow.process(x, &node.controls, bypass);
            if bypass {
                assert_eq!(right, aligned);
            } else if (left[0] - right[0]).abs() > 0.05 {
                different += 1;
            }
        }
    });
    assert!(different > 1500);
    for time in [Time::ZERO, Time::ONE] {
        let preview = splitter_preview(session.project(), id, None, time).unwrap();
        assert!(preview.matches_input && !preview.precision_loss);
        assert!(preview.b.iter().any(|x| *x != 0.));
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_new_resources_prepare_outside_the_callback_and_switch_on_existing_curves() {
    use crate::{
        PatchPaths,
        live::{Action, Controller, Edit},
        live_tests::no_heap,
    };
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    let mut p = Project::new("Resources");
    let split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let id = split.id;
    p.connections
        .push(Connection::new(&split, Port::A, p.master(), 0));
    p.nodes.push(split);
    let paths = PatchPaths::new();
    let mut s = Session::new(p).unwrap();
    let choice = Target::Node(id, Param::Effect);
    let mut render = || no_heap(|| audio.render(&mut [[0.; 2]; 128]));
    assert_eq!(ui.update(s.project(), &paths).unwrap(), Edit::Plan);
    render();
    for (value, expected) in [
        (2., Edit::Score),
        (Effect::Hollow.selector().unwrap() as f64, Edit::Plan),
    ] {
        s.execute(Command::SetValue(choice, value)).unwrap();
        assert_eq!(ui.update(s.project(), &paths).unwrap(), expected);
        render();
    }
    s.execute(Command::AddCurve(choice)).unwrap();
    s.execute(Command::SetPoint(
        choice,
        Time::new(1, 100),
        Effect::Jet.selector().unwrap() as f64,
    ))
    .unwrap();
    assert_eq!(ui.update(s.project(), &paths).unwrap(), Edit::Score);
    render();
    ui.action(Action::Play);
    for _ in 0..22 {
        render();
    }
    s.execute(Command::SetValue(
        choice,
        Effect::Jet.selector().unwrap() as f64,
    ))
    .unwrap();
    assert_eq!(ui.update(s.project(), &paths).unwrap(), Edit::Score);
    render();
    let mut status = crate::AudioStatus::default();
    ui.poll(&mut status);
    assert!(status.playing);
}

#[test]
fn registry_selectors_reject_incomplete_or_corrupt_projects_without_panicking() {
    let mut p = Project::new("Invalid index");
    p.nodes.push(Node::new(NodeKind::Splitter, "Pair", 0., 0.));
    for selection in [None, Some(-1.), Some(0.5), Some(99.), Some(f64::NAN)] {
        let mut bad = p.clone();
        let controls = &mut bad.nodes[1].controls;
        if let Some(value) = selection {
            controls.insert(Param::Effect, value);
        } else {
            controls.remove(&Param::Effect);
        }
        assert!(!crate::same_schedule(&p, &bad));
        assert!(!crate::same_schedule(&bad, &p));
        assert!(!crate::same_schedule(&bad, &bad));
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_zero_depth_preserves_each_split_output_on_switch() {
    let mut p = Project::new("Aligned");
    let mut n = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    n.controls.insert(Param::HollowDepth, 0.);
    n.controls.insert(Param::JetDepth, 0.);
    n.controls
        .insert(Param::Effect, Effect::Hollow.selector().unwrap() as f64);
    let mut curve = Curve::new(
        Target::Node(n.id, Param::Effect),
        n.controls[&Param::Effect],
    );
    curve.points.push(Point::new(
        Time::ONE,
        Effect::Jet.selector().unwrap() as f64,
    ));
    p.curves.push(curve);
    p.nodes.push(n.clone());
    let mut split = Splitter::for_node(&p, &n, RATE);
    let signal = |i: usize| [(i as f32 * 0.24).sin(), (i as f32 * 0.19).cos()];
    crate::live_tests::no_heap(|| {
        for i in 0..240 {
            let fx = if (i / 20) % 2 == 0 {
                Effect::Jet
            } else {
                Effect::Hollow
            };
            let (a, b) = split.process(signal(i), fx, &n.controls, false);
            assert_eq!(a, if i < 11 { [0.; 2] } else { signal(i - 11) }, "A at {i}");
            assert_eq!(b, [0.; 2], "B at {i}");
        }
    });
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_live_zero_latency_edits_and_unwired_controls_keep_playing() {
    use crate::{
        PatchPaths,
        live::{Action, Controller, Edit},
        live_tests::no_heap,
    };
    for audible in [true, false] {
        let mut project = Project::new("Live changes");
        let mut split = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
        let id = split.id;
        let jet = Effect::Jet.selector().unwrap() as f64;
        split.controls.insert(Param::Effect, jet);
        if audible {
            project
                .connections
                .push(Connection::new(&split, Port::A, project.master(), 0));
        }
        project.nodes.push(split);
        let mut session = Session::new(project).unwrap();
        let mut choices = vec![0., jet, 0.];
        if !audible {
            choices.push(Effect::Hollow.selector().unwrap() as f64);
        }
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        let paths = PatchPaths::new();
        ui.update(session.project(), &paths).unwrap();
        ui.action(Action::Play);
        no_heap(|| audio.render(&mut [[0.; 2]; 128]));
        for next in choices {
            session
                .execute(Command::SetValue(Target::Node(id, Param::Effect), next))
                .unwrap();
            let edit = ui.update(session.project(), &paths).unwrap();
            no_heap(|| audio.render(&mut [[0.; 2]; 128]));
            let mut status = crate::AudioStatus::default();
            ui.poll(&mut status);
            assert!(status.playing, "{edit:?}, audible {audible}, next {next}");
            assert_eq!(edit, Edit::Score);
        }
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_instances_keep_separate_comb_and_alignment_history() {
    for effect in [Effect::Jet, Effect::Hollow] {
        let node = Node::new(NodeKind::Effect(effect), "First", 0., 0.);
        let mut first = EffectUnit::new(effect, RATE, 0);
        let mut second = EffectUnit::new(effect, RATE, 0);
        let mut echoed = false;
        for i in 0..512 {
            let wet = first.process(impulse(i), &node.controls, false);
            if i > first.latency() && wet != [0.; 2] {
                echoed = true;
            }
            assert_eq!(second.process([0.; 2], &node.controls, false), [0.; 2]);
            if i == 8 {
                second.reset();
            }
        }
        assert!(echoed, "{effect:?}");
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn registry_fixture_preview_switches_bypass_and_effect_at_the_same_playback_frame() {
    use crate::SplitPreviewSettings;
    let mut project = Project::new("One boundary");
    project.bpm = 120.;
    let node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    let id = node.id;
    project.nodes.push(node);
    let mut session = Session::new(project).unwrap();
    for (param, before, after) in [
        (
            Param::Effect,
            Effect::Jet.selector().unwrap() as f64,
            Effect::Hollow.selector().unwrap() as f64,
        ),
        (Param::Bypass, 0., 1.),
    ] {
        let target = Target::Node(id, param);
        session.execute(Command::AddCurve(target)).unwrap();
        session
            .execute(Command::SetPoint(target, Time::ZERO, before))
            .unwrap();
        session
            .execute(Command::SetPoint(target, Time::ONE, after))
            .unwrap();
    }
    // A quarter frame before the point, playback rounds to the new state.
    let cursor = Time::new(383_999, 384_000);
    let capture = |rate| {
        SplitPreviewSettings::capture_at_rate(session.project(), id, None, cursor, rate)
            .unwrap()
            .render()
            .unwrap()
    };
    let stopped = capture(None);
    assert!(stopped.b.iter().any(|&v| v != 0.));
    let live = capture(Some(RATE));
    assert_ne!(stopped.input, live.input);
    assert!(live.b.iter().all(|&v| v == 0.));
    assert_eq!(live.a, live.input);
}

mod vocoder;
