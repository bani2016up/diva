use super::{EffectUnit, RATE, Splitter};
use crate::{
    Offline,
    audio_player_tests::song,
    dsp::Frame,
    live::{Action, Controller},
    live_tests::no_heap,
};
use diva_domain::*;
use std::f64::consts::{PI, TAU};

fn controls() -> Controls {
    Node::new(NodeKind::Effect(Effect::Phaser), "Phaser", 0., 0.).controls
}

fn tone(i: usize, hz: f64) -> f32 {
    (TAU * hz * i as f64 / f64::from(RATE)).sin() as f32
}

fn impulse(parameters: &Controls, frames: usize) -> Vec<f32> {
    let mut unit = EffectUnit::new(Effect::Phaser, RATE, 0);
    (0..frames)
        .map(|i| unit.process([f32::from(u8::from(i == 0)), 0.], parameters, false)[0])
        .collect()
}

fn magnitude(samples: &[f32], hz: f64) -> f64 {
    let [re, im] = samples
        .iter()
        .enumerate()
        .fold([0.; 2], |[re, im], (i, &x)| {
            let (sin, cos) = (TAU * hz * i as f64 / f64::from(RATE)).sin_cos();
            [re + f64::from(x) * cos, im + f64::from(x) * sin]
        });
    re.hypot(im)
}

#[test]
fn phaser_all_pass_magnitude_and_notch_count_match_four_and_twelve_stages() {
    let rate = f64::from(RATE);
    let at_phase = |turns: f64| {
        let warped = (PI * 1000. / rate).tan() * (PI * turns).tan();
        rate * warped.atan() / PI
    };
    let mut parameters = controls();
    parameters.extend([(Param::PhaserCenter, 1000.), (Param::PhaserSweep, 1.)]);
    for (choice, stages) in [(0., 4), (2., 12)] {
        parameters.insert(Param::PhaserStages, choice);
        parameters.insert(Param::PhaserBlend, 100.);
        let wet = impulse(&parameters, 8192);
        for hz in [0., 80., 440., 1000., 2400., 5000., 13000., 23000.] {
            assert!(
                (magnitude(&wet, hz) - 1.).abs() < 3e-5,
                "{stages} stages at {hz} Hz"
            );
        }

        parameters.insert(Param::PhaserBlend, 50.);
        let mixed = impulse(&parameters, 8192);
        for i in 0..stages / 2 {
            let notch = at_phase((f64::from(i) + 0.5) / f64::from(stages));
            let peak = at_phase(f64::from(i) / f64::from(stages));
            assert!(
                magnitude(&mixed, notch) < 3e-5,
                "{stages} stages at {notch} Hz"
            );
            assert!((magnitude(&mixed, peak) - 1.).abs() < 3e-5);
        }
        assert!((magnitude(&mixed, 1000.) - 1.).abs() < 3e-5);
    }
    let deep_notch = at_phase(0.5 / 12.);
    parameters.insert(Param::PhaserStages, 0.);
    assert!(magnitude(&impulse(&parameters, 8192), deep_notch) > 0.8);
}

#[test]
fn phaser_feedback_changes_character_and_the_editor_matches_the_measured_response() {
    let mut parameters = controls();
    parameters.extend([
        (Param::PhaserSweep, 1.),
        (Param::PhaserPosition, 29.),
        (Param::PhaserStages, 1.),
        (Param::PhaserBlend, 54.),
    ]);
    let mut magnitude_at_500 = Vec::new();
    for feedback in [-80., 80.] {
        parameters.insert(Param::PhaserFeedback, feedback);
        let response = crate::PhaserResponse::new(RATE, -0.42, |key| parameters[&key]);
        // At high feedback the low resonances need a longer analysis window.
        let measured = impulse(&parameters, 32768);
        for hz in [80., 250., 500., 2000., 6000.] {
            let expected = response.magnitude(hz);
            let measured = magnitude(&measured, hz);
            assert!(
                (expected - measured).abs() < 3e-5,
                "{feedback} at {hz} Hz: {expected} vs {measured}"
            );
        }
        magnitude_at_500.push(magnitude(&measured, 500.));
    }
    assert!((magnitude_at_500[0] - magnitude_at_500[1]).abs() > 0.03);
}

#[test]
fn phaser_stereo_is_half_a_cycle_apart_at_180_degrees() {
    let mut unit = EffectUnit::new(Effect::Phaser, RATE, 0);
    let mut parameters = controls();
    parameters.extend([(Param::PhaserRate, 1.), (Param::PhaserStereo, 180.)]);
    let offset = RATE as usize / 2;
    let input = |i| 0.35 * tone(i, 442.) + 0.19 * tone(i, 1176.);
    let out: Vec<_> = (0..4 * offset)
        .map(|i| unit.process([input(i); 2], &parameters, false))
        .collect();
    let mut spread: f32 = 0.;
    for i in 2 * offset..3 * offset {
        let [left, right] = out[i];
        spread = spread.max((left - right).abs());
        assert!((right - out[i + offset][0]).abs() < 1e-5, "sample {i}");
    }
    assert!(spread > 0.15);
}

#[test]
fn phaser_transitions_are_smooth_under_stepped_controls() {
    let mut old = controls();
    old.insert(Param::PhaserSweep, 1.);
    let mut next = old.clone();
    next.extend([
        (Param::PhaserStages, 2.),
        (Param::PhaserPosition, 100.),
        (Param::PhaserCenter, 2600.),
        (Param::PhaserFeedback, -80.),
        (Param::PhaserBlend, 80.),
    ]);
    let mut changed = EffectUnit::new(Effect::Phaser, RATE, 0);
    let mut reference = EffectUnit::new(Effect::Phaser, RATE, 0);
    let process = |unit: &mut EffectUnit, i, parameters| {
        unit.process([0.24 * tone(i, 1720.), 0.], parameters, false)
    };
    for i in 0..4800 {
        assert_eq!(
            process(&mut changed, i, &old),
            process(&mut reference, i, &old)
        );
    }
    let step = process(&mut changed, 4800, &next);
    let same = process(&mut reference, 4800, &old);
    assert!((step[0] - same[0]).abs() < 0.008, "{step:?} {same:?}");
    let mut spread: f32 = 0.;
    for i in 4801..9600 {
        let a = process(&mut changed, i, &next);
        let b = process(&mut reference, i, &old);
        assert_eq!(a[1], 0.);
        spread = spread.max((a[0] - b[0]).abs());
    }
    assert!(spread > 0.1);
}

#[test]
fn phaser_splitter_reconstructs_and_feedback_decays_at_both_polarities() {
    let project = Project::new("Phaser stress");
    let mut node = Node::new(NodeKind::Splitter, "Pair", 0., 0.);
    node.controls
        .insert(Param::Effect, Effect::Phaser.selector().unwrap() as f64);
    let mut split = Splitter::for_node(&project, &node, RATE);
    assert_eq!(split.latency(), 0);
    let mut unit = EffectUnit::new(Effect::Phaser, RATE, 0);
    assert_eq!(unit.latency(), 0);
    let mut parameters = controls();
    parameters.extend([
        (Param::PhaserCenter, 80.),
        (Param::PhaserSpan, 6.),
        (Param::PhaserStereo, -180.),
        (Param::PhaserRate, 128.),
        (Param::PhaserBlend, 80.),
    ]);
    for feedback in [-80., 80.] {
        parameters.insert(Param::PhaserFeedback, feedback);
        unit.reset();
        split.reset();
        no_heap(|| {
            for i in 0..120_000 {
                let x = if i < 24_000 {
                    [0.35 * tone(i, 371.) + 0.22 * tone(i, 7731.), 0.]
                } else {
                    [0.; 2]
                };
                *parameters.get_mut(&Param::PhaserStages).unwrap() = ((i / 317) % 3) as f64;
                let bypass = (4300..5200).contains(&i);
                let (a, b) = split.process(x, Effect::Phaser, &parameters, bypass);
                assert_eq!(a, unit.process(x, &parameters, bypass));
                assert_eq!(a[1], 0.);
                assert!(a[0].abs() < 2., "{i} {feedback} {a:?}");
                assert!((a[0] + b[0] - x[0]).abs() < 2e-7);
                if bypass {
                    assert_eq!((a, b), (x, [0.; 2]));
                }
                if i > 119_000 {
                    assert!(a[0].abs() < 1e-6, "{i} {feedback} {a:?}");
                }
            }
        });
    }
}

fn offline(project: &Project, paths: &crate::PatchPaths) -> [Frame; 7000] {
    let mut offline = Offline::new(project, paths, RATE, Time::ZERO, Time::new(1, 8), 0.).unwrap();
    let mut out = [[0.; 2]; 7000];
    assert_eq!(offline.read(&mut out).unwrap(), out.len());
    out
}

fn project(dir: &std::path::Path) -> (Project, crate::PatchPaths, Id) {
    let (mut project, paths) = song(dir);
    let source = project.connections.pop().unwrap().from;
    let phaser = Node::new(NodeKind::Effect(Effect::Phaser), "Phaser", 0., 0.);
    let id = phaser.id;
    project.connections.extend([
        Connection::new(project.node(source).unwrap(), Port::Out, &phaser, 0),
        Connection::new(&phaser, Port::Out, project.master(), 0),
    ]);
    project.nodes.push(phaser);
    (project, paths, id)
}

#[test]
fn phaser_synced_playback_matches_free_equivalent_and_offline_across_tempos() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths, id) = project(dir.path());
    let rate = Target::Node(id, Param::PhaserRate);
    let mut prior = None;
    for bpm in [60., 120.] {
        project.bpm = bpm;
        let expected = offline(&project, &paths);
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        ui.update(&project, &paths).unwrap();
        ui.action(Action::Play);
        let mut heard = [[0.; 2]; 7000];
        for chunk in heard.chunks_mut(119) {
            no_heap(|| audio.render(chunk));
        }
        assert_eq!(heard, expected);
        if let Some(prior) = prior {
            assert_ne!(heard, prior);
        }
        prior = Some(heard);

        let mut session = Session::new(project.clone()).unwrap();
        session
            .execute(Command::SetValue(rate, bpm / 240.))
            .unwrap();
        assert_eq!(offline(session.project(), &paths), expected);
    }
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn phaser_position_modulation_sweeps_without_audible_source_leakage() {
    let dir = tempfile::tempdir().unwrap();
    let (mut project, paths, id) = project(dir.path());
    let destination = project.nodes.last_mut().unwrap();
    destination.controls.insert(Param::PhaserSweep, 1.);
    let target = Target::Node(id, Param::PhaserPosition);
    let base = offline(&project, &paths);
    let mut modulator = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: true,
        },
        "Control only",
        0.,
        0.,
    );
    modulator.controls.insert(Param::FixtureLevel, 0.75);
    let destination = project.node(id).unwrap();
    project.connections.push(Connection::modulation(
        &modulator,
        destination,
        target,
        -0.5,
    ));
    project.nodes.push(modulator);
    let shifted = offline(&project, &paths);
    assert_ne!(shifted, base);
    project.connections.retain(|route| route.target.is_none());
    project
        .nodes
        .iter_mut()
        .find(|node| node.id == id)
        .unwrap()
        .controls
        .insert(Param::PhaserPosition, 12.5);
    assert_eq!(offline(&project, &paths), shifted);
}
