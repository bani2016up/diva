use super::*;
use crate::{
    Offline, fixtures,
    live::{Action, Controller},
    live_tests::no_heap,
};
use std::f64::consts::TAU;

fn variant(voice: bool) -> Effect {
    let identity = if voice {
        "vocal-pitch-shifter"
    } else {
        "pitch-shifter"
    };
    Effect::ALL
        .into_iter()
        .find(|effect| effect.info().id == identity)
        .unwrap_or_else(|| panic!("Library processor {identity} is missing"))
}

fn settings(effect: Effect, semitones: f64, cents: f64, preserve: bool) -> Controls {
    let mut node = Node::new(NodeKind::Effect(effect), "", 0., 0.);
    for &key in effect.params() {
        let v = match key.spec().name {
            "Semitones" => semitones,
            "Cents" => cents,
            "Wet" => 100.,
            "Formants" => f64::from(preserve),
            name => panic!("unexpected pitch control {name}"),
        };
        node.controls.insert(key, v);
    }
    node.controls
}

fn tone(hz: f64, frame: usize, rate: u32) -> f32 {
    (hz * frame as f64 * TAU / f64::from(rate)).sin() as f32
}

fn amplitude(samples: &[[f32; 2]], hz: f64, rate: u32, channel: usize) -> f64 {
    let [mut sine, mut cosine] = [0.; 2];
    let step = hz * TAU / f64::from(rate);
    for (i, sample) in samples.iter().enumerate() {
        let (s, c) = (i as f64 * step).sin_cos();
        sine += f64::from(sample[channel]) * s;
        cosine += f64::from(sample[channel]) * c;
    }
    2. * sine.hypot(cosine) / samples.len() as f64
}

fn render(rate: u32, effect: Effect, params: &Controls, input: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut effect = EffectUnit::new(effect, rate, 0);
    let latency = effect.latency();
    assert!(latency > 0);
    let mut output = vec![[0.; 2]; input.len()];
    no_heap(|| {
        for i in 0..input.len() + latency {
            let frame = effect.process(input.get(i).copied().unwrap_or_default(), params, false);
            if i >= latency {
                output[i - latency] = frame;
            }
        }
    });
    output
}

#[test]
fn pitch_shifter_octave_tones_and_cents_preserve_independent_stereo_channels() {
    for rate in [44_100, RATE] {
        let input: Vec<_> = (0..rate as usize)
            .map(|i| [tone(200., i, rate) * 0.3, tone(400., i, rate) * 0.25])
            .collect();
        for voice in [false, true] {
            let effect = variant(voice);
            let output = render(rate, effect, &settings(effect, 12., 0., voice), &input);
            assert_eq!(output.len(), input.len());
            let steady = &output[rate as usize / 5..rate as usize * 4 / 5];
            for (channel, frequency) in [400., 800.].into_iter().enumerate() {
                let peak = amplitude(steady, frequency, rate, channel);
                assert!(peak > 0.13, "{rate} Hz, {effect:?}, {frequency} Hz: {peak}");
                for unwanted in [frequency / 2., frequency - 8., frequency + 8.] {
                    assert!(amplitude(steady, unwanted, rate, channel) < peak * 0.10);
                }
            }
        }
        let effect = variant(false);
        let output = render(rate, effect, &settings(effect, 7., 30., false), &input);
        let f = 200. * 2_f64.powf(7.3 / 12.);
        let steady = &output[rate as usize / 5..rate as usize * 4 / 5];
        assert!(amplitude(steady, f, rate, 0) > 0.15);
        assert!(amplitude(steady, 200. * 2_f64.powf(7. / 12.), rate, 0) < 0.03);
    }
}

// A fixed vowel transfer function applied to an original harmonic source.
// The strongest resonance is near 720 Hz on a 120 Hz fundamental.
fn vowel(i: usize) -> f32 {
    let mut sample = 0.;
    for harmonic in 1..=34 {
        let f = 120. * f64::from(harmonic);
        let envelope = 0.89 * (-0.5 * ((f - 720.) / 155.).powi(2)).exp()
            + 0.34 * (-0.5 * ((f - 2160.) / 250.).powi(2)).exp()
            + 0.075 * (-f / 3200.).exp();
        sample += envelope as f32 * tone(f, i, RATE) * 0.1;
    }
    sample
}

#[test]
fn pitch_shifter_vocal_mode_keeps_the_vowel_envelope_while_shifting_harmonics() {
    let input: Vec<_> = (0..RATE as usize).map(|i| [vowel(i); 2]).collect();
    let general = variant(false);
    let voice = variant(true);
    let normal = render(RATE, general, &settings(general, 12., 0., false), &input);
    let shifted = render(RATE, voice, &settings(voice, 12., 0., false), &input);
    assert_eq!(
        normal, shifted,
        "the Formants toggle isolates envelope correction"
    );
    let fixed = render(RATE, voice, &settings(voice, 12., 0., true), &input);
    let read = |s: &[[f32; 2]], f| amplitude(&s[9600..38_400], f, RATE, 0);
    assert!(read(&input, 720.) > read(&input, 1440.) * 6.);
    assert!(read(&shifted, 1440.) > read(&shifted, 720.) * 5.);
    assert!(read(&fixed, 720.) > read(&fixed, 1440.) * 1.5);
    assert!(read(&fixed, 240.) > read(&fixed, 120.) * 2.);
    assert!(read(&fixed, 720.) > 0.03);
    let shifted_second = read(&shifted, 2160.) / read(&shifted, 1920.);
    let fixed_second = read(&fixed, 2160.) / read(&fixed, 1920.);
    assert!(
        fixed_second > shifted_second * 2.,
        "second formant relative to its neighbor: Shift {shifted_second:.3}, Preserve {fixed_second:.3}",
    );
    eprintln!(
        "720 / 1440 Hz: dry {:.3}, Shift {:.3}, Preserve {:.3}; 2160 / 1920 Hz: Shift {shifted_second:.3}, Preserve {fixed_second:.3}",
        read(&input, 720.) / read(&input, 1440.),
        read(&shifted, 720.) / read(&shifted, 1440.),
        read(&fixed, 720.) / read(&fixed, 1440.),
    );
}

#[test]
fn pitch_shifter_splitter_alignment_bypass_and_fast_pitch_changes_preserve_stereo() {
    let mut project = Project::new("Parallel pitch");
    for effect in [variant(false), variant(true)] {
        let mut node = Node::new(NodeKind::Splitter, "", 0., 0.);
        node.controls
            .insert(Param::Effect, effect.selector().unwrap() as f64);
        project.nodes.push(node.clone());
        let mut split = Splitter::for_node(&project, &node, RATE);
        let mut standalone = EffectUnit::new(effect, RATE, 0);
        let mut delayed = DelayLine::new(standalone.latency());
        assert_eq!(standalone.latency(), split.latency());
        let params = settings(effect, -12., 0., true);
        let raised = settings(effect, 12., 45., true);
        no_heap(|| {
            for i in 0..28_000 {
                let bypass = (14_000..19_000).contains(&i);
                let x = 0.3 * tone(220., i, RATE);
                let input = [x, -x];
                let key = if (i / 271) % 2 == 0 { &params } else { &raised };
                let aligned = delayed.delay(input, standalone.latency());
                let (a, b) = split.process(input, effect, key, bypass);
                let manual = standalone.process(input, key, bypass);
                assert_eq!(a, manual);
                assert_eq!(a[0], -a[1]);
                if bypass {
                    assert_eq!((a, b), (aligned, [0.; 2]));
                }
                for ch in 0..2 {
                    assert!(a[ch].is_finite() && a[ch].abs() < 1.);
                    assert!((aligned[ch] - (a[ch] + b[ch])).abs() < 1e-6);
                }
            }
        });
    }
}

#[test]
fn pitch_shifter_live_and_offline_align_parallel_paths_and_preserve_range() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = crate::audio_player_tests::song(dir.path());
    let source = project.connections[0].from;
    let effect = variant(false);
    let mut node = Node::new(NodeKind::Effect(effect), "Shift", 0., 0.);
    node.controls = settings(effect, 12., 0., false);
    let pitch = effect.params()[0];
    let dry = *effect
        .params()
        .iter()
        .find(|p| p.spec().name == "Wet")
        .unwrap();
    let id = node.id;
    project.connections.extend([
        Connection::new(project.node(source).unwrap(), Port::Out, &node, 0),
        Connection::new(&node, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(node);
    fixtures::automation(
        &mut project,
        Target::Node(id, pitch),
        &[
            (Time::ZERO, 12.),
            (Time::new(1, 4), -7.),
            (Time::new(1, 2), 5.),
        ],
    );
    for &param in effect.params() {
        assert!(
            project
                .modulation_targets(id)
                .any(|target| target == Target::Node(id, param))
        );
    }
    let render_offline = |p: &Project| {
        let mut offline = Offline::new(p, &paths, RATE, Time::ZERO, Time::new(1, 2), 0.).unwrap();
        assert_eq!(offline.frames(), 48_000);
        let mut output = vec![[0.; 2]; offline.frames() as usize];
        for chunk in output.chunks_mut(193) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(offline.read(&mut [[0.; 2]; 1]).unwrap(), 0);
        output
    };
    let nonzero = render_offline(&project);
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    ui.update(&project, &paths).unwrap();
    ui.action(Action::Play);
    let latency = EffectUnit::new(effect, RATE, 0).latency();
    let mut live = vec![[0.; 2]; nonzero.len() + latency];
    for chunk in live.chunks_mut(71) {
        no_heap(|| audio.render(chunk));
    }
    assert!(live[..latency].iter().all(|&frame| frame == [0.; 2]));
    for (i, (&played, rendered)) in live[latency..].iter().zip(nonzero.iter()).enumerate() {
        assert_eq!(played, *rendered, "at frame {i}");
    }

    fixtures::node_mut(&mut project, id)
        .controls
        .insert(dry, 0.);
    let parallel = render_offline(&project);
    assert_ne!(parallel, nonzero);
    fixtures::node_mut(&mut project, id)
        .controls
        .insert(Param::Bypass, 1.);
    assert_eq!(render_offline(&project), parallel);
    project.connections.retain(|c| c.to != id && c.from != id);
    let direct = render_offline(&project);
    for (x, y) in direct.into_iter().zip(parallel) {
        assert_eq!(x.map(|v| v * 2.), y);
    }
}

#[test]
fn pitch_shifter_keeps_the_wet_window_primed_at_a_loop_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let (mut original, paths) = crate::audio_player_tests::song(dir.path());
    let asset = &mut original.assets[0];
    let path = &paths[&asset.id];
    fixtures::wave(path, 2, 200., 0.3);
    (asset.bytes, asset.checksum) = crate::asset_digest(path).unwrap();
    original.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 16),
    };
    let source = original.connections[0].from;
    let effect = variant(false);
    let latency = EffectUnit::new(effect, RATE, 0).latency();
    for split in [false, true] {
        let mut project = original.clone();
        let kind = if split {
            NodeKind::Splitter
        } else {
            NodeKind::Effect(effect)
        };
        let mut node = Node::new(kind, "Shift", 0., 0.);
        node.controls.extend(settings(effect, 12., 0., false));
        if split {
            node.controls
                .insert(Param::Effect, effect.selector().unwrap() as f64);
        }
        project.connections = vec![
            Connection::new(project.node(source).unwrap(), Port::Out, &node, 0),
            Connection::new(
                &node,
                if split { Port::A } else { Port::Out },
                project.master(),
                0,
            ),
        ];
        project.nodes.push(node);
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        ui.update(&project, &paths).unwrap();
        ui.action(Action::Play);
        let pass = 6000;
        let mut live = vec![[0.; 2]; 3 * pass + latency];
        for chunk in live.chunks_mut(71) {
            no_heap(|| audio.render(chunk));
        }
        for i in [pass, 2 * pass] {
            let wet = &live[latency + i + 120..latency + i + 1320];
            assert!(
                amplitude(wet, 400., RATE, 0) > 0.18,
                "Splitter {split} at frame {i}"
            );
            assert!(
                amplitude(wet, 200., RATE, 0) < 0.025,
                "Splitter {split} at frame {i}"
            );
        }
    }
}

#[test]
fn pitch_shifter_keeps_three_close_chord_partials_tuned_and_panned() {
    let source = [196., 246.94, 293.66];
    let gains = [[0.14, 0.14], [0.15, 0.07], [0.07, 0.15]];
    let input: Vec<_> = (0..RATE as usize)
        .map(|i| {
            let partials = source.map(|hz| tone(hz, i, RATE) + 0.32 * tone(hz * 2., i, RATE));
            std::array::from_fn(|ch| {
                partials
                    .iter()
                    .zip(gains)
                    .map(|(v, gain)| v * gain[ch])
                    .sum()
            })
        })
        .collect();
    let effect = variant(false);
    let output = render(RATE, effect, &settings(effect, 7., 0., false), &input);
    let steady = &output[12_000..36_000];
    for (&hz, expected) in source.iter().zip(gains) {
        let shifted = hz * 2_f64.powf(7. / 12.);
        let measured = [0, 1].map(|ch| amplitude(steady, shifted, RATE, ch));
        for (value, gain) in measured.into_iter().zip(expected) {
            assert!(value > 0.60 * f64::from(gain), "{shifted} Hz: {measured:?}");
        }
        let expected_ratio = f64::from(expected[0] / expected[1]);
        assert!(
            (measured[0] / measured[1] / expected_ratio - 1.).abs() < 0.18,
            "{shifted} Hz: stereo ratio from {measured:?}, expected {expected_ratio}"
        );
    }
}
