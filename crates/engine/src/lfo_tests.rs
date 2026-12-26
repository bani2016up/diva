use crate::{
    AudioStatus, Offline, PatchPaths,
    audio_player_tests::song,
    fixtures::automation,
    live::{Action, Controller},
    live_tests::no_heap,
    render::{Plan, Player},
};
use diva_domain::*;
use tempfile::tempdir;

const RATE: u32 = 48_000;

fn lfo(project: &mut Project, shape: LfoShape, shift: f64) -> Node {
    let mut node = Node::new(NodeKind::Lfo, "LFO", 0., 0.);
    node.controls.insert(Param::LfoShape, shape as u8 as f64);
    node.controls.insert(Param::LfoPhase, shift);
    project.nodes.push(node.clone());
    node
}

fn read(player: &mut Player, frames: usize, block: usize) -> Vec<[f32; 2]> {
    let mut out = vec![[0.; 2]; frames];
    for frames in out.chunks_mut(block) {
        no_heap(|| player.read(frames).unwrap());
    }
    out
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "{a} ≠ {b}");
}

#[test]
fn lfo_waveforms_and_polarities_use_the_documented_quarter_cycle_values() {
    for (shape, expected) in [
        (LfoShape::Sine, [0., 1., 0., -1.]),
        (LfoShape::Triangle, [-1., 0., 1., 0.]),
        (LfoShape::RisingSaw, [-1., -0.5, 0., 0.5]),
        (LfoShape::FallingSaw, [1., 0.5, 0., -0.5]),
        (LfoShape::Square, [1., 1., -1., -1.]),
    ] {
        for (i, sample) in expected.into_iter().enumerate() {
            let phase = i as f64 / 4.;
            close(shape.sample(phase, ModulationRange::Bipolar), sample);
            close(
                shape.sample(phase, ModulationRange::Unipolar),
                (sample + 1.) / 2.,
            );
        }
    }
}

#[test]
fn lfo_audio_clock_runs_a_quarter_at_128_bpm_and_free_rate_ignores_bpm() {
    for (bpm, cycle, free) in [
        (128., 22500, false),
        (64., 45000, false),
        (128., 24000, true),
        (64., 24000, true),
    ] {
        let mut project = Project::new("Clock");
        project.bpm = bpm;
        let lfo = lfo(&mut project, LfoShape::RisingSaw, 0.);
        if free {
            project
                .nodes
                .last_mut()
                .unwrap()
                .sync
                .remove(&Param::LfoRate);
        }
        let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
        ui.update(&project, &PatchPaths::new()).unwrap();
        ui.action(Action::Play);
        let mut out = vec![[0.; 2]; cycle + 1];
        let mut status = AudioStatus::default();
        for (offset, frames) in [(0, 1), (1, cycle / 2), (cycle / 2 + 1, cycle / 2)] {
            for block in out[offset..offset + frames].chunks_mut(713) {
                no_heap(|| audio.render(block));
            }
            ui.poll(&mut status);
            let phase = status.lfo_phases[&lfo.id];
            close(phase, ((offset + frames - 1) % cycle) as f64 / cycle as f64);
        }
    }
}

#[test]
fn lfo_routes_cutoff_and_pan_with_opposing_depths_and_automated_polarity() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let lfo = lfo(&mut project, LfoShape::Sine, 270.);
    let filter = Node::new(NodeKind::Effect(Effect::Eq), "Filter", 0., 0.);
    let low_cut = Target::Node(filter.id, Param::LowCut);
    let pan = Target::Node(project.nodes[1].id, Param::Pan);
    let cutoff = Connection::modulation(&lfo, &filter, low_cut, 0.1);
    let panning = Connection::modulation(&lfo, &project.nodes[1], pan, -0.25);
    let cutoff_id = cutoff.id;
    let panning_id = panning.id;
    project.connections[0].to = filter.id;
    project.connections.extend([
        Connection::new(&filter, Port::Out, project.master(), 0),
        cutoff,
        panning,
    ]);
    project.nodes.push(filter);
    let one_sample = Time::new(1, 96000);
    automation(
        &mut project,
        Target::Node(lfo.id, Param::LfoPolarity),
        &[(Time::ZERO, 0.), (one_sample, 1.)],
    );
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    ui.update(&project, &paths).unwrap();
    ui.action(Action::Play);
    let mut status = AudioStatus::default();
    let mut out = [[0.; 2]; 1];
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    close(status.lfo_phases[&lfo.id], 0.75);
    assert_eq!(status.modulation[&cutoff_id].source, -1.);
    assert_eq!(status.modulation[&cutoff_id].value, 38.);
    assert_eq!(status.modulation[&panning_id].value, 50.);
    no_heap(|| audio.render(&mut out));
    ui.poll(&mut status);
    let cutoff = status.modulation[&cutoff_id];
    let panning = status.modulation[&panning_id];
    assert_eq!(cutoff.range, ModulationRange::Unipolar);
    assert_eq!(panning.source, cutoff.source);
    assert!(cutoff.source < 1e-7);
    close(cutoff.value, 86. + 48. * cutoff.source);
    close(panning.value, -50. * cutoff.source);
}

#[test]
fn lfo_seek_loop_and_export_restart_at_the_offset_and_integrate_automated_rate() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let lfo = lfo(&mut project, LfoShape::RisingSaw, 90.);
    let dest = &project.nodes[1];
    let target = Target::Node(dest.id, Param::Pan);
    project
        .connections
        .push(Connection::modulation(&lfo, dest, target, -0.25));
    let rate = Target::Node(lfo.id, Param::LfoRate);
    project
        .nodes
        .last_mut()
        .unwrap()
        .sync
        .remove(&Param::LfoRate);
    automation(
        &mut project,
        rate,
        &[(Time::ZERO, 2.), (Time::new(1, 8), 18.)],
    );
    let begin = Time::new(1, 40);
    let end = Time::new(1, 20);
    let mut player = Player::new(Plan::new(&project, &paths, RATE, None).unwrap());
    player.play();
    let from_zero = read(&mut player, 4800, 19);
    player.seek(begin);
    let from_seek = read(&mut player, 2400, 51);
    assert_ne!(from_zero[2400..], from_seek);
    let advance_before_eighth = |frame: usize| {
        // Sum the rates at preceding sample boundaries, including the first after seek.
        let preceding = frame as f64;
        (2. * preceding + 16. / 12000. * (preceding * 2400. + preceding * (preceding - 1.) / 2.))
            / f64::from(RATE)
    };
    for frame in [0, 47, 343, 1539] {
        let cycle = (0.25 + advance_before_eighth(frame)) % 1.;
        let source = 2. * cycle - 1.;
        let pan = -50. * source;
        let dry = (1. + (2400 + frame) as f32 * 0.5) / 32768.;
        let expected = [
            dry * (pan.max(0.) * std::f64::consts::PI / 200.).cos() as f32,
            -dry * (pan.min(0.) * std::f64::consts::PI / 200.).cos() as f32,
        ];
        for (actual, expected) in from_seek[frame].into_iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-7,
                "sample {frame}: {actual} ≠ {expected}"
            );
        }
    }
    for block in [1, 31, 512] {
        let mut offline = Offline::new(&project, &paths, RATE, begin, end, 0.).unwrap();
        let mut out = vec![[0.; 2]; offline.frames() as usize];
        for frames in out.chunks_mut(block) {
            assert_eq!(offline.read(frames).unwrap(), frames.len());
        }
        assert_eq!(out, from_seek);
    }
    project.loop_range = LoopRange {
        enabled: true,
        start: begin,
        end,
    };
    for block in [1, 63, 512] {
        let mut player = Player::new(Plan::new(&project, &paths, RATE, None).unwrap());
        player.play();
        let repeated = read(&mut player, 3 * from_seek.len(), block);
        for pass in repeated.chunks_exact(from_seek.len()) {
            assert_eq!(pass, from_seek);
        }
    }
}

#[test]
fn lfo_free_rate_preserves_phase_and_period_when_editing_tempo_during_playback() {
    let mut project = Project::new("Clock");
    project.bpm = 128.;
    let lfo = lfo(&mut project, LfoShape::RisingSaw, 90.);
    project
        .nodes
        .last_mut()
        .unwrap()
        .sync
        .remove(&Param::LfoRate);
    let paths = PatchPaths::new();
    let (mut ui, mut audio) = Controller::channel(RATE).unwrap();
    ui.update(&project, &paths).unwrap();
    ui.action(Action::Play);
    let mut status = AudioStatus::default();
    let mut blocks = vec![[0.; 2]; 12_001];
    for block in blocks.chunks_mut(271) {
        no_heap(|| audio.render(block));
    }
    ui.poll(&mut status);
    close(status.lfo_phases[&lfo.id], 0.75);

    project.bpm = 64.;
    assert_eq!(
        ui.update(&project, &paths).unwrap(),
        crate::live::Edit::Score
    );
    for block in blocks[..12_000].chunks_mut(521) {
        no_heap(|| audio.render(block));
    }
    ui.poll(&mut status);
    close(status.lfo_phases[&lfo.id], 0.25);

    ui.action(Action::Pause);
    no_heap(|| audio.render(&mut blocks[..1]));
    ui.action(Action::Play);
    no_heap(|| audio.render(&mut blocks[..1]));
    ui.poll(&mut status);
    close(status.lfo_phases[&lfo.id], 0.25);
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn lfo_aligns_phase_with_a_delayed_control_input_during_wrap_and_export_drain() {
    let dir = tempdir().unwrap();
    let (mut project, paths) = song(dir.path());
    let lfo = lfo(&mut project, LfoShape::Square, 178.);
    let dest = &project.nodes[1];
    let pan = Target::Node(dest.id, Param::Pan);
    project
        .connections
        .push(Connection::modulation(&lfo, dest, pan, 0.25));
    let begin = Time::new(1, 40);
    let end = Time::new(1, 20);
    let mut reference = Offline::new(&project, &paths, RATE, begin, end, 0.).unwrap();
    let mut expected = vec![[0.; 2]; reference.frames() as usize];
    assert_eq!(reference.read(&mut expected).unwrap(), expected.len());

    // Retain a technical delay on the LFO's input with a zero-depth test source.
    let mut tap = project.nodes[1].clone();
    tap.id = Id::new();
    let mut clip = project.audio_placements[0].clone();
    clip.id = Id::new();
    clip.player = tap.id;
    project.audio_placements.push(clip);
    let mut delayed = Node::new(NodeKind::Effect(Effect::Hollow), "Delay", 0., 0.);
    delayed.controls.insert(Param::Bypass, 1.);
    let source = Node::new(
        NodeKind::ModulationFixture {
            audio: true,
            bipolar: false,
        },
        "Detector",
        0.,
        0.,
    );
    let shift = Target::Node(lfo.id, Param::LfoPhase);
    project.connections.extend([
        Connection::new(&tap, Port::Out, &delayed, 0),
        Connection::new(&delayed, Port::Out, &source, 0),
        Connection::modulation(&source, &lfo, shift, 0.),
    ]);
    project.nodes.extend([tap, delayed, source]);

    let mut offline = Offline::new(&project, &paths, RATE, begin, end, 0.).unwrap();
    let mut output = vec![[0.; 2]; offline.frames() as usize];
    for frames in output.chunks_mut(17) {
        assert_eq!(offline.read(frames).unwrap(), frames.len());
    }
    assert_eq!(output, expected);
    project.loop_range = LoopRange {
        enabled: true,
        start: begin,
        end,
    };
    let mut player = Player::new(Plan::new(&project, &paths, RATE, None).unwrap());
    player.play();
    let latency = crate::dsp::technical_latency(Effect::Hollow, RATE, 0);
    let output = read(&mut player, latency + 3 * expected.len(), 487);
    for pass in output[latency..].chunks_exact(expected.len()) {
        assert_eq!(pass, expected);
    }
}
