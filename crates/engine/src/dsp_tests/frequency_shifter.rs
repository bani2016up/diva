use super::*;
use crate::{dsp::Frame, live_tests::no_heap};
use std::f64::consts::TAU;

const KIND: Effect = Effect::FrequencyShifter;

fn settings(hz: f64, fine: f64, stereo: f64, feedback: f64, mix: f64) -> Controls {
    Controls::from([
        (Param::ShiftHz, hz),
        (Param::ShiftFine, fine),
        (Param::ShiftStereo, stereo),
        (Param::ShiftFeedback, feedback),
        (Param::ShiftMix, mix),
    ])
}

fn phase(frame: usize, hz: f64, rate: u32) -> f64 {
    TAU * frame as f64 * hz / f64::from(rate)
}

fn component(signal: &[Frame], channel: usize, hz: f64, rate: u32) -> f64 {
    let projections = signal
        .iter()
        .enumerate()
        .fold([0.; 2], |[s, c], (i, frame)| {
            let (sin, cos) = phase(i, hz, rate).sin_cos();
            let x = f64::from(frame[channel]);
            [s + sin * x, c + cos * x]
        });
    2. * projections[0].hypot(projections[1]) / signal.len() as f64
}

#[test]
fn frequency_shifter_moves_two_partials_by_the_same_signed_offset() {
    for rate in [44_100, 48_000] {
        let frames = rate as usize;
        for shift in [-50., 50.] {
            let controls = settings(shift, 0., 0., 0., 100.);
            let mut effect = EffectUnit::new(KIND, rate, 0);
            let mut shifted = Vec::with_capacity(frames);
            for i in 0..frames + frames / 10 {
                let x = 0.3 * (phase(i, 200., rate).sin() + phase(i, 400., rate).sin());
                let y = effect.process([x as f32; 2], &controls, false);
                assert_eq!(y[0], y[1]);
                if i >= frames / 10 {
                    shifted.push(y);
                }
            }
            for hz in [200., 400.] {
                let wanted = component(&shifted, 0, hz + shift, rate);
                let image = component(&shifted, 0, hz - shift, rate);
                let rejection = 20. * (wanted / image).log10();
                println!("{rate} Hz, {shift:+} Hz, {hz} Hz: {rejection:.1} dB");
                assert!((wanted - 0.3).abs() < 0.001, "{rate} Hz at {hz}: {wanted}");
                assert!(rejection > 65., "{rate} Hz at {hz}: {rejection:.1} dB");
            }
        }
    }
}

#[test]
fn frequency_shifter_stereo_spread_and_fine_offset_are_independent() {
    let controls = settings(54., -3.5, 21., 0., 100.);
    let mut effect = EffectUnit::new(KIND, RATE, 0);
    let shifted: Vec<_> = (0..100_000)
        .map(|i| effect.process([phase(i, 400., RATE).sin() as f32, 0.], &controls, false))
        .skip(4000)
        .collect();
    assert!(shifted.iter().all(|frame| frame[1] == 0.));
    assert!(component(&shifted, 0, 440., RATE) > 0.999);

    effect.reset();
    let shifted: Vec<_> = (0..100_000)
        .map(|i| effect.process([0., phase(i, 400., RATE).sin() as f32], &controls, false))
        .skip(4000)
        .collect();
    assert!(shifted.iter().all(|frame| frame[0] == 0.));
    assert!(component(&shifted, 1, 461., RATE) > 0.999);
}

#[test]
fn frequency_shifter_folds_at_dc_and_nyquist() {
    let nyquist = f64::from(RATE) / 2.;
    for (source, shift, expected) in [(200., -500., 300.), (nyquist - 200., 500., nyquist - 300.)] {
        let controls = settings(shift, 0., 0., 0., 100.);
        let mut unit = EffectUnit::new(KIND, RATE, 0);
        let output: Vec<_> = (0..52_000)
            .map(|i| unit.process([phase(i, source, RATE).sin() as f32; 2], &controls, false))
            .skip(4000)
            .collect();
        assert!(component(&output, 0, expected, RATE) > 0.999);
    }
}

fn percussion(frame: usize) -> Frame {
    if frame >= 48_000 {
        return [0.; 2];
    }
    let elapsed = frame % 8000;
    let envelope = (-(elapsed as f32) / 1300.).exp();
    [
        0.45 * envelope * phase(elapsed + 7, 235., RATE).sin() as f32,
        0.30 * envelope * phase(elapsed + 5, 845., RATE).sin() as f32,
    ]
}

#[test]
fn frequency_shifter_zero_bypass_and_splitter_keep_parallel_alignment() {
    let mut project = Project::new("Parallel percussion");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    node.controls
        .insert(Param::Effect, KIND.selector().unwrap() as f64);
    project.nodes.push(node.clone());
    let mut split = Splitter::for_node(&project, &node, RATE);
    let mut zero = EffectUnit::new(KIND, RATE, 0);
    let mut distorted = EffectUnit::new(KIND, RATE, 0);
    let zero_params = settings(0., 0., 0., 0., 100.);
    let mut wet_params = settings(180., 0., 41., 85., 100.);
    let latency = split.latency();
    assert!(latency > 0 && latency < RATE as usize / 50);
    assert_eq!(latency, zero.latency());
    let shift_hz = Param::ShiftHz;
    let mut modified = false;
    no_heap(|| {
        for i in 0..96_000 {
            let input = percussion(i);
            let aligned = i.checked_sub(latency).map_or([0.; 2], percussion);
            let bypass = (5000..6227).contains(&i);
            *wet_params.get_mut(&shift_hz).unwrap() = 180. * phase(i, 2., RATE).cos();
            let neutral = zero.process(input, &zero_params, false);
            let shifted = distorted.process(input, &wet_params, bypass);
            let (a, b) = split.process(input, KIND, &wet_params, bypass);
            assert_eq!(neutral, aligned, "{i}");
            assert_eq!(a, shifted, "{i}");
            if bypass {
                assert_eq!((a, b), (aligned, [0.; 2]));
            } else {
                modified |= (a[0] - aligned[0]).abs() > 0.15;
            }
            for channel in 0..2 {
                assert!(a[channel].is_finite() && a[channel].abs() <= 2.);
                assert!((a[channel] + b[channel] - aligned[channel]).abs() < 2e-7);
                if i > 92_000 {
                    assert!(a[channel].abs() < 1e-4);
                }
            }
        }
    });
    assert!(modified);
}

#[test]
fn frequency_shifter_integrates_a_slow_bipolar_offset_without_phase_discontinuity() {
    let mut unit = EffectUnit::new(KIND, RATE, 0);
    let mut controls = settings(0., 0., 0., 0., 100.);
    let mut carrier = 0.;
    let latency = unit.latency();
    let end = RATE as usize * 7 / 4;
    for frame in 0..end {
        let hz = 11. * phase(frame, 0.5, RATE).sin();
        *controls.get_mut(&Param::ShiftHz).unwrap() = hz;
        let x = phase(frame, 400., RATE).sin() as f32 * 0.5;
        let y = unit.process([x; 2], &controls, false)[0];
        if frame > 4000 {
            let expected = 0.5 * (phase(frame - latency, 400., RATE) + carrier).sin();
            assert!((f64::from(y) - expected).abs() < 0.0002, "frame {frame}");
        }
        carrier += TAU * hz / f64::from(RATE);
    }

    *controls.get_mut(&Param::ShiftHz).unwrap() = 0.;
    for frame in end..end + 1000 {
        let x = phase(frame, 400., RATE).sin() as f32 * 0.5;
        let y = unit.process([x; 2], &controls, false)[0];
        if frame > end + RATE as usize / 200 {
            let dry = phase(frame - latency, 400., RATE).sin() as f32 * 0.5;
            assert_eq!(y, dry);
        }
    }
}

#[test]
fn frequency_shifter_live_callback_matches_offline_musical_automation() {
    use crate::{
        Offline,
        audio_player_tests::song,
        live::{Action, Controller},
    };

    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let source = project.connections.pop().unwrap().from;
    let node = Node::new(NodeKind::Effect(KIND), KIND.info().name, 0., 0.);
    let target = Target::Node(node.id, Param::ShiftHz);
    project.connections.extend([
        Connection::new(project.node(source).unwrap(), Port::Out, &node, 0),
        Connection::new(&node, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(node.clone());
    for &param in KIND.params() {
        let control = Target::Node(node.id, param);
        assert!(project.modulation_targets(node.id).any(|p| p == control));
        assert!(param.timing().is_none());
    }
    let mut session = Session::new(project).unwrap();
    let end = Time::new(1, 4);
    session
        .execute(Command::Compound(vec![
            Command::AddCurve(target),
            Command::SetPoint(target, Time::ZERO, -50.),
            Command::SetPoint(target, end, 50.),
            Command::SetValue(Target::Node(node.id, Param::ShiftFeedback), 32.),
        ]))
        .unwrap();
    let latency = EffectUnit::new(KIND, RATE, 0).latency();
    for (bpm, len) in [(120., 24_000), (60., 48_000)] {
        session.execute(Command::SetTempo(bpm)).unwrap();
        let p = session.project();
        let midpoint = crate::control_value_at(p, target, Time::new(1, 8), Some(RATE));
        assert_eq!(midpoint, Some(0.));
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        ui.update(p, &paths).unwrap();
        ui.action(Action::Play);
        let mut live = vec![[f32::NAN; 2]; len + latency];
        for chunk in live.chunks_mut(71) {
            no_heap(|| audio.render(chunk));
        }
        let mut offline = Offline::new(p, &paths, RATE, Time::ZERO, end, 0.).unwrap();
        assert_eq!(offline.frames(), len as u64);
        let mut rendered = vec![[0.; 2]; len];
        for chunk in rendered.chunks_mut(193) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        // The end boundary explicitly releases voices during offline export.
        // Compare the portion where both renderers still run from the score.
        assert_eq!(&live[latency..len], &rendered[..len - latency]);
        assert!(rendered.iter().flatten().any(|x| x.abs() > 0.08));
    }
}

#[test]
fn frequency_shifter_returning_to_zero_stereo_restores_mono() {
    let mut unit = EffectUnit::new(KIND, RATE, 0);
    let mut controls = settings(50., 0., 10., 0., 100.);
    let split_frames = RATE as usize / 20;
    for frame in 0..split_frames {
        let input = phase(frame, 400., RATE).sin() as f32 * 0.3;
        unit.process([input; 2], &controls, false);
    }
    // A 10 Hz difference accumulates half a cycle in 50 ms.
    controls.insert(Param::ShiftStereo, 0.);
    for frame in split_frames..split_frames * 2 {
        let input = phase(frame, 400., RATE).sin() as f32 * 0.3;
        let [left, right] = unit.process([input; 2], &controls, false);
        if frame > split_frames + RATE as usize / 200 {
            assert_eq!(left, right, "frame {frame}");
        }
    }
}

#[test]
fn frequency_shifter_keeps_quadrature_and_phase_aligned_when_the_song_wraps() {
    use crate::{
        audio_player_tests::song,
        fixtures,
        live::{Action, Controller},
    };

    let dir = tempfile::tempdir().unwrap();
    let (mut original, paths) = song(dir.path());
    let asset = &mut original.assets[0];
    let path = &paths[&asset.id];
    // Exactly 25 cycles fit in each 3,000-frame pass. Repeat the same
    // PCM to avoid rounding differences in the source oscillator.
    fixtures::wave(path, 2, 400., 0.3);
    let mut wav = std::fs::read(path).unwrap();
    for pass in 1..4 {
        wav.copy_within(44..44 + 3_000 * 4, 44 + pass * 3_000 * 4);
    }
    std::fs::write(path, wav).unwrap();
    (asset.bytes, asset.checksum) = crate::asset_digest(path).unwrap();
    let source = original.connections[0].from;
    for split in [false, true] {
        let mut project = original.clone();
        let kind = if split {
            NodeKind::Splitter
        } else {
            NodeKind::Effect(KIND)
        };
        let mut node = Node::new(kind, "Shift", 0., 0.);
        node.controls.extend(settings(50., 0., 0., 0., 100.));
        if split {
            node.controls
                .insert(Param::Effect, KIND.selector().unwrap() as f64);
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
        let render = |project: &Project| {
            let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
            ui.update(project, &paths).unwrap();
            ui.action(Action::Play);
            let mut out = vec![[0.; 2]; 10_000];
            for chunk in out.chunks_mut(71) {
                no_heap(|| audio.render(chunk));
            }
            out
        };
        let continuous = render(&project);
        assert!(component(&continuous[1_500..], 0, 450., RATE) > 0.25);
        project.loop_range = LoopRange {
            enabled: true,
            start: Time::ZERO,
            end: Time::new(1, 32),
        };
        let looped = render(&project);
        for (frame, (actual, expected)) in looped.iter().zip(continuous).enumerate() {
            assert_eq!(*actual, expected, "Splitter {split}, frame {frame}");
        }
    }
}
