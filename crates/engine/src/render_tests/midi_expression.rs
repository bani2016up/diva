use super::*;
use crate::{render::Player, schedule::Sequence};

fn point(lane: ExpressionLane, time: Time, value: u16) -> ExpressionPoint {
    ExpressionPoint { lane, time, value }
}

#[test]
fn midi_expression_sustain_releases_both_notes_and_seek_stays_silent() {
    let (mut project, _, _) = reference();
    let pattern = &mut project.patterns[0];
    pattern.notes.truncate(1);
    pattern
        .notes
        .push(Note::new(67, Time::ZERO, Time::new(1, 4), 100));
    pattern.expression = vec![
        point(ExpressionLane::Sustain, Time::ZERO, 127),
        point(ExpressionLane::Sustain, Time::new(3, 8), 0),
    ];
    let mut player = Player::new(plan(&project));
    player.play();
    let mut output = vec![[0.; 2]; 96_010];
    player.read(&mut output).unwrap();
    assert_eq!(output[0], [2., -1.]);
    assert_eq!(output[24_000], [2., -1.]);
    assert_eq!(output[35_999], [2., -1.]);
    assert_eq!(output[36_000], [0.; 2]);
    assert_eq!(output[96_000], [2., -1.]);
    player.seek(Time::new(5, 16));
    let mut buffer = [[1.; 2]; 128];
    player.read(&mut buffer).unwrap();
    assert_eq!(buffer, [[0.; 2]; 128]);
    player.stop();
    player.read(&mut buffer).unwrap();
    assert_eq!(buffer, [[0.; 2]; 128]);
}

#[test]
fn midi_expression_trim_and_rate_chase_then_reset_in_exact_time() {
    let (mut project, source, _) = reference();
    project.patterns[0].expression = vec![
        point(ExpressionLane::PitchBend, Time::new(1, 8), 12_288),
        point(ExpressionLane::PitchBend, Time::new(1, 2), 4096),
    ];
    project.placements[0].offset = Time::new(1, 4);
    project.placements[0].rate = Time::bars(2);
    project.placements[0].duration = Time::new(3, 8);
    let tracks = Sequence::compile(&project).unwrap().expression;
    let states = tracks[&source].boundaries();
    let values: Vec<_> = states
        .iter()
        .filter(|x| x.lane == ExpressionLane::PitchBend)
        .map(|x| (x.at, x.value))
        .collect();
    assert_eq!(
        values,
        [
            (Time::ZERO, 12_288),
            (Time::new(1, 8), 4096),
            (Time::new(3, 8), 8192),
            (Time::new(9, 8), 12_288),
            (Time::new(3, 2), 4096),
            (Time::bars(2), 8192),
        ]
    );
}

#[test]
fn midi_expression_splitter_filters_note_pressure_and_combiner_prefers_recent_points() {
    let (mut project, first, instrument) = reference();
    let second = Node::new(NodeKind::Oscillator, "Fill", 0., 0.);
    let mut split = Node::new(NodeKind::Splitter, "Pitch split", 0., 0.);
    split.midi_split.enabled = true;
    let group = MidiGroup::new("C4", vec![PitchRange::one(60)]);
    let low = group.id;
    split.midi_split.groups.push(group);
    let mix = Node::new(NodeKind::MidiCombiner, "Combine", 0., 0.);
    let at = |num| Time::new(num, 8);
    project.patterns[0].expression = vec![
        point(ExpressionLane::Modulation, Time::ZERO, 10),
        point(ExpressionLane::NotePressure(60), at(1), 80),
        point(ExpressionLane::NotePressure(67), at(1), 90),
    ];
    let mut fill = Pattern::new("Fill", at(4));
    fill.expression = vec![
        point(ExpressionLane::Modulation, Time::ZERO, 40),
        point(ExpressionLane::Modulation, at(2), 60),
    ];
    project
        .placements
        .push(Placement::new(second.id, &fill, Time::ZERO));
    project.patterns.push(fill);
    project.connections.retain(|cable| cable.to != instrument);
    project.connections.extend([
        Connection::new(project.node(first).unwrap(), Port::Out, &split, 0),
        Connection::new(&split, Port::MidiGroup(low), &mix, 0),
        Connection::new(&second, Port::Out, &mix, 1),
        Connection::new(&mix, Port::Out, project.node(instrument).unwrap(), 0),
    ]);
    let (remainder, mix_id) = (split.id, mix.id);
    project.nodes.extend([second, split, mix]);
    let streams = Sequence::compile(&project).unwrap().expression;
    let values = |id, lane| -> Vec<_> {
        streams[&id]
            .boundaries()
            .into_iter()
            .filter(|change| change.lane == lane && change.at < Time::ONE)
            .map(|change| (change.at, change.value))
            .collect()
    };
    assert_eq!(values(low, ExpressionLane::NotePressure(60)), [(at(1), 80)]);
    assert!(values(low, ExpressionLane::NotePressure(67)).is_empty());
    assert_eq!(
        values(remainder, ExpressionLane::NotePressure(67)),
        [(at(1), 90)]
    );
    assert_eq!(
        values(mix_id, ExpressionLane::Modulation),
        [(Time::ZERO, 10), (at(2), 60), (at(4), 10),]
    );
}

#[test]
fn midi_expression_live_pedal_edit_releases_held_voice_without_retrigger() {
    use crate::live_tests::no_heap;
    let (mut project, _, _) = reference();
    project.patterns[0].expression = vec![point(ExpressionLane::Sustain, Time::ZERO, 127)];
    let mut graph = plan(&project);
    let mut out = [[0.; 2]; 128];
    graph
        .process(Window::running(0, 0), &mut out, &mut ())
        .unwrap();
    graph
        .process(Window::running(24_000, 0), &mut out, &mut ())
        .unwrap();
    assert_eq!(out, [[1., -0.5]; 128]);
    project.patterns[0].expression.clear();
    let mut next = Score::new(&project, 48_000, None).unwrap();
    no_heap(|| {
        graph
            .refresh(&mut next, 24_128, Some(Window::running(24_128, 0)))
            .unwrap();
        graph
            .process(Window::running(24_128, 0), &mut out, &mut ())
            .unwrap();
    });
    assert_eq!(out, [[0.; 2]; 128]);
}

fn cycles(audio: &[[f32; 2]]) -> usize {
    audio
        .windows(2)
        .filter(|pair| pair[0][0] <= 0. && pair[1][0] > 0.)
        .count()
}

#[test]
fn midi_expression_native_sfz_bend_modulation_and_sustain_render_held_audio() {
    let (mut project, _, instrument) = reference();
    project.patterns[0].notes.truncate(1);
    let directory = tempfile::tempdir().unwrap();
    let patch = collected(&mut project, instrument, directory.path());
    let mut text = std::fs::read_to_string(&patch).unwrap();
    text.push_str(" bend_up=1200 pitch_oncc1=1200");
    std::fs::write(&patch, text).unwrap();
    let node = node_mut(&mut project, instrument);
    node.sync.remove(&Param::Release);
    node.controls.insert(Param::Release, 6.);
    let at = |frames| Time::new(frames, 96_000);
    project.patterns[0].expression = vec![
        point(ExpressionLane::Sustain, at(0), 127),
        point(ExpressionLane::PitchBend, at(4800), 16_383),
        point(ExpressionLane::PitchBend, at(9600), 8192),
        point(ExpressionLane::Modulation, at(14_400), 127),
        point(ExpressionLane::Modulation, at(19_200), 0),
        point(ExpressionLane::Sustain, at(33_600), 0),
    ];
    let paths = PatchPaths::from([(instrument, patch)]);
    let mut audio = vec![[0.; 2]; 40_000];
    Offline::new(&project, &paths, 48_000, Time::ZERO, at(40_000), 0.)
        .unwrap()
        .read(&mut audio)
        .unwrap();
    for (frames, range) in [
        (1000..4500, 30..35),
        (6000..9500, 62..67),
        (11_000..14_000, 25..30),
        (16_000..19_000, 52..58),
        (26_000..31_000, 43..49),
    ] {
        assert!(
            range.contains(&cycles(&audio[frames.clone()])),
            "{frames:?}: {}",
            cycles(&audio[frames])
        );
    }
    assert!(audio[39_900..].iter().all(|sample| sample[0].abs() < 1e-4));
}

#[test]
fn midi_expression_sampler_pitch_changes_phase_without_restarting_the_layer() {
    let (mut project, _, instrument) = reference();
    project.patterns[0].notes.truncate(1);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Tone.wav");
    wave(&path, 1, 440., 0.5);
    let recorded = Id::new();
    let (bytes, checksum) = crate::asset_digest(&path).unwrap();
    project.assets.push(Asset {
        id: recorded,
        kind: AssetKind::Recording,
        path: format!("Assets/{recorded}/take.wav"),
        bytes,
        checksum,
        patches: Vec::new(),
    });
    let mut sampler = Node::sampler("Tone", 0., 0.);
    sampler.id = instrument;
    sampler.sync.clear();
    sampler.controls.insert(Param::Release, 0.);
    let mut layer = SampleLayer::new(recorded, 48_000);
    layer.controls.insert(Param::Sustain, 100.);
    sampler.sampler.as_mut().unwrap().layers.push(layer);
    *node_mut(&mut project, instrument) = sampler;
    let at = |frames| Time::new(frames, 96_000);
    project.patterns[0].expression = vec![
        point(ExpressionLane::Sustain, at(0), 127),
        point(ExpressionLane::PitchBend, at(8001), 16_383),
        point(ExpressionLane::PitchBend, at(16_001), 8192),
        point(ExpressionLane::Sustain, at(32_001), 0),
    ];
    let paths = PatchPaths::from([(recorded, path)]);
    let mut audio = vec![[0.; 2]; 35_000];
    Offline::new(&project, &paths, 48_000, Time::ZERO, at(35_000), 0.)
        .unwrap()
        .read(&mut audio)
        .unwrap();
    let center = cycles(&audio[500..8000]);
    let raised = cycles(&audio[8500..16_000]);
    assert!(raised > center + 5, "{raised} vs {center}");
    assert_eq!(cycles(&audio[24_500..32_000]), center);
    assert_eq!(audio[32_001..], [[0.; 2]; 2999]);
}

#[test]
fn midi_expression_loop_clears_pedal_releases_and_chases_at_its_start() {
    let (mut project, _, _) = reference();
    let at = |frame| Time::new(frame, 96_000);
    project.patterns[0].notes = vec![Note::new(60, at(600), at(120), 100)];
    project.patterns[0].expression = vec![point(ExpressionLane::Sustain, at(20), 127)];
    project.loop_range = LoopRange {
        enabled: true,
        start: at(400),
        end: at(1400),
    };
    let mut player = Player::new(plan(&project));
    player.play();
    let mut out = [[0.; 2]; 2201];
    player.read(&mut out).unwrap();
    assert_eq!(out[199], [0.; 2]);
    assert_eq!(out[200], [1., -0.5]);
    assert_eq!(out[999], [1., -0.5]);
    assert_eq!(out[1000], [0.; 2]);
    assert_eq!(out[1199], [0.; 2]);
    assert_eq!(out[1200], [1., -0.5]);
    assert_eq!(out[2199], [0.; 2]);
    assert_eq!(out[2200], [1., -0.5]);
}
