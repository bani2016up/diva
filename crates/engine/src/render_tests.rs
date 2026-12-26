use crate::{
    EngineError, Instrument, Layout, Offline, PatchPaths,
    clock::Clock,
    dsp::amplitude,
    fixtures::*,
    render::{Observer, Parameters, Plan, Score, Window},
};
use diva_domain::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct TestVoice {
    held: [u64; 2],
    last_pitch: u8,
}
impl Instrument for TestVoice {
    fn layout(&self) -> Layout {
        Layout::Stereo
    }
    fn note_on(&mut self, pitch: u8, _velocity: u8, _attack: f32, _release: f32) {
        self.held[(pitch / 64) as usize] |= 1 << (pitch % 64);
        self.last_pitch = pitch;
    }
    fn note_off(&mut self, pitch: u8) {
        self.held[(pitch / 64) as usize] &= !(1 << (pitch % 64))
    }
    fn active_voices(&self) -> u32 {
        self.held.iter().map(|n| n.count_ones()).sum()
    }
    fn reset(&mut self) {
        self.held = [0; 2];
    }
    fn render(&mut self, out: &mut [[f32; 2]]) {
        let v = self.active_voices() as f32;
        out.fill([v, -0.5 * v]);
    }
}
pub(super) fn plan(p: &Project) -> Plan {
    plan_at_rate(p, 48_000)
}
pub(super) fn plan_at_rate(p: &Project, rate: u32) -> Plan {
    Plan::with_factory(p, rate, None, |_| Ok(Some(Box::<TestVoice>::default()))).unwrap()
}
fn sample(p: &Project) -> [f32; 2] {
    let mut buffer = [[0.; 2]; 1];
    plan(p)
        .process(Window::running(0, 0), &mut buffer, &mut ())
        .unwrap();
    buffer[0]
}

#[derive(Default)]
struct Probe {
    sends: BTreeMap<Id, Vec<[f32; 2]>>,
    voices: BTreeMap<Id, u32>,
}
impl Observer for Probe {
    fn cable(&mut self, id: Id, frames: &[[f32; 2]]) {
        self.sends.entry(id).or_default().extend(frames)
    }
    fn voices(&mut self, id: Id, n: u32) {
        self.voices.insert(id, n);
    }
}

#[test]
fn shared_effect_processes_one_sum_per_frame_and_disconnected_branches_are_pruned() {
    let (mut p, osc, first) = reference();
    let second = Node::new(NodeKind::Instrument, "Other", 0., 0.);
    let disconnected = Node::new(NodeKind::Instrument, "No output", 0., 0.);
    let mut fx = Node::new(NodeKind::Effect(Effect::Saturator), "Shared", 0., 0.);
    fx.controls.insert(Param::Drive, 0.);
    fx.controls.insert(Param::SaturatorMix, 100.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(osc).unwrap(), Port::Out, &second, 0),
        Connection::new(p.node(first).unwrap(), Port::Out, &fx, 0),
        Connection::new(&second, Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    let second_id = second.id;
    p.nodes.extend([second, fx, disconnected]);
    let mut loaded = Vec::new();
    let mut graph = Plan::with_factory(&p, 48_000, None, |node| {
        loaded.push(node.id);
        Ok(Some(Box::<TestVoice>::default()))
    })
    .unwrap();
    assert_eq!(loaded.len(), 2);
    assert!(loaded.contains(&first) && loaded.contains(&second_id));
    let mut out = [[0.; 2]; 128];
    let mut probe = Probe::default();
    graph
        .process(Window::running(0, 0), &mut out, &mut probe)
        .unwrap();
    assert_eq!(probe.voices[&first], 1);
    assert_eq!(probe.sends.len(), 3);
    for [l, r] in out {
        assert!((l - 2f32.tanh()).abs() < 1e-6);
        assert!((r + 1f32.tanh()).abs() < 1e-6);
    }
    p.connections.remove(3);
    assert_eq!(sample(&p), [1f32.tanh(), (-0.5f32).tanh()]);
    let mut after = p.clone();
    after.nodes[1].x += 210.;
    assert_eq!(sample(&after), sample(&p));
}

#[test]
fn pre_post_sends_share_pan_respect_solo_and_sum_exactly_once_in_blender() {
    let (mut p, _, instrument) = reference();
    let blend = Node::new(NodeKind::Blender, "Mix", 0., 0.);
    let post = p.connections[1].id;
    let mut pre = Connection::new(p.node(instrument).unwrap(), Port::Out, &blend, 0);
    pre.controls.insert(Param::Tap, 1.);
    pre.controls.insert(Param::Send, -12.);
    let pre_id = pre.id;
    p.connections
        .extend([pre, Connection::new(&blend, Port::Out, p.master(), 0)]);
    p.nodes.push(blend);
    node_mut(&mut p, instrument)
        .controls
        .insert(Param::Volume, -6.);
    node_mut(&mut p, instrument)
        .controls
        .insert(Param::Pan, 100.);
    let mut graph = plan(&p);
    let mut out = [[0.; 2]; 128];
    let mut probe = Probe::default();
    graph
        .process(Window::running(0, 0), &mut out, &mut probe)
        .unwrap();
    let expected = -0.5 * (amplitude(-12.) + amplitude(-6.));
    assert!(out[0][0].abs() < 1e-6 && (out[0][1] - expected).abs() < 1e-6);
    assert!((probe.sends[&post][0][1] + 0.5 * amplitude(-6.)).abs() < 1e-6);
    assert!((probe.sends[&pre_id][0][1] + 0.5 * amplitude(-12.)).abs() < 1e-6);
    let mut other = Node::new(NodeKind::Instrument, "Solo without output", 0., 0.);
    other.controls.insert(Param::Solo, 1.);
    p.nodes.push(other);
    assert_eq!(sample(&p), [0.; 2]);
    node_mut(&mut p, instrument)
        .controls
        .insert(Param::Solo, 1.);
    assert_eq!(sample(&p), out[0]);
    node_mut(&mut p, instrument)
        .controls
        .insert(Param::Mute, 1.);
    assert_eq!(sample(&p), [0.; 2]);
}

#[test]
fn unattenuated_fan_out_and_recombined_splitter_recover_both_channels() {
    let (mut p, _, inst) = reference();
    let mut split = Node::new(NodeKind::Splitter, "Split", 0., 0.);
    split.controls.insert(Param::Effect, 2.);
    split.sync.remove(&Param::Time);
    split.controls.insert(Param::Time, 40.);
    let mix = Node::new(NodeKind::Blender, "Blend", 0., 0.);
    p.connections.extend([
        Connection::new(p.node(inst).unwrap(), Port::Out, &split, 0),
        Connection::new(&split, Port::A, &mix, 0),
        Connection::new(&split, Port::B, &mix, 0),
        Connection::new(&mix, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([split, mix]);
    let mut graph = plan(&p);
    for frame in (0..4096).step_by(128) {
        let mut out = [[0.; 2]; 128];
        graph
            .process(Window::running(frame, 0), &mut out, &mut ())
            .unwrap();
        assert!(
            out.iter()
                .all(|[l, r]| (l - 2.).abs() < 1e-6 && (r + 1.).abs() < 1e-6)
        );
    }
}

#[test]
fn parameters_keep_full_precision_step_at_exact_frames_and_ramp_only_manual_gain_changes() {
    let (mut p, _, id) = reference();
    let volume = Target::Node(id, Param::Volume);
    let mute = Target::Node(id, Param::Mute);
    p.length = Time::bars(16);
    automation(
        &mut p,
        volume,
        &[(Time::bars(8), -16.), (Time::bars(12), 0.)],
    );
    automation(&mut p, mute, &[(Time::ZERO, 0.), (Time::new(1, 3), 1.)]);
    let clock = Clock::new(&p, 48_000).unwrap();
    let params = Parameters::node(&p, p.node(id).unwrap(), clock).unwrap();
    assert_eq!(params.at(Param::Volume, 960_000), -8.);
    assert_eq!(params.at(Param::Volume, 774_000), -15.75);
    assert_eq!(params.at(Param::Mute, 31_999), 0.);
    assert_eq!(params.at(Param::Mute, 32_000), 1.);
    let mut override_project = p.clone();
    override_project.curves[0].override_value = Some(0.);
    let mut manual = Parameters::node(&override_project, p.node(id).unwrap(), clock).unwrap();
    let window = Window::running(960_000, 0);
    manual.transition(&params, 960_000, window, 48_000);
    let old = amplitude(-8.);
    assert!((manual.gain(Param::Volume, window, 120) - (old + 1.) * 0.5).abs() < 1e-6);
    assert_eq!(manual.gain(Param::Volume, window, 240), 1.);
    let mut resumed = Parameters::node(&p, p.node(id).unwrap(), clock).unwrap();
    let window = Window::running(965_000, 0);
    resumed.transition(&manual, 965_000, window, 48_000);
    assert_eq!(resumed.gain(Param::Volume, window, 0), 1.);
    assert_eq!(
        resumed.gain(Param::Volume, window, 240),
        params.gain(Param::Volume, window, 240)
    );
}

#[test]
fn stepped_tap_and_mute_and_continuous_volume_apply_inside_the_same_block() {
    let (mut p, _, inst) = reference();
    let edge = p.connections[1].id;
    automation(
        &mut p,
        Target::Node(inst, Param::Volume),
        &[(Time::ZERO, -12.), (Time::new(96, 96_000), 0.)],
    );
    automation(
        &mut p,
        Target::Connection(edge, Param::Tap),
        &[(Time::ZERO, 0.), (Time::new(60, 96_000), 1.)],
    );
    automation(
        &mut p,
        Target::Node(inst, Param::Mute),
        &[(Time::ZERO, 0.), (Time::new(95, 96_000), 1.)],
    );
    let mut graph = plan(&p);
    let mut out = [[0.; 2]; 128];
    graph
        .process(Window::running(0, 0), &mut out, &mut ())
        .unwrap();
    assert_eq!(out[0][0], amplitude(-12.));
    assert_eq!(out[48][0], amplitude(-6.));
    assert!(out[59][0] < 1.);
    assert_eq!(out[60][0], 1.);
    assert_eq!(out[94][0], 1.);
    assert_eq!(out[95], [0.; 2]);
}

#[test]
fn held_notes_survive_matching_revisions_and_removed_or_retuned_notes_end_immediately() {
    let (mut p, _, _) = reference();
    let mut graph = plan(&p);
    let mut out = [[0.; 2]; 128];
    graph
        .process(Window::running(0, 0), &mut out, &mut ())
        .unwrap();
    p.patterns[0].notes[0].duration = Time::new(200, 96_000);
    let mut score = Score::new(&p, 48_000, None).unwrap();
    graph
        .refresh(&mut score, 128, Some(Window::running(128, 0)))
        .unwrap();
    graph
        .process(Window::running(128, 0), &mut out, &mut ())
        .unwrap();
    assert_eq!(out[71], [1., -0.5]);
    assert_eq!(out[72], [0.; 2]);
    p.patterns[0].notes[0].duration = Time::new(1, 4);
    graph
        .refresh(
            &mut Score::new(&p, 48_000, None).unwrap(),
            256,
            Some(Window::running(256, 0)),
        )
        .unwrap();
    graph
        .process(Window::running(256, 0), &mut out, &mut ())
        .unwrap();
    assert!(out.iter().all(|f| *f == [0.; 2]));
    graph
        .process(Window::running(48_000, 0), &mut out, &mut ())
        .unwrap();
    assert_eq!(out[0], [1., -0.5]);
    p.patterns[0].notes[1].pitch = 66;
    graph
        .refresh(
            &mut Score::new(&p, 48_000, None).unwrap(),
            48_128,
            Some(Window::running(48_128, 0)),
        )
        .unwrap();
    graph
        .process(Window::running(48_128, 0), &mut out, &mut ())
        .unwrap();
    assert_eq!(out[0], [0.; 2]);
}

#[test]
fn offline_renderer_uses_sfizz_and_the_same_graph_for_master_bounds_tail_and_peak() {
    let (mut p, _, inst) = reference();
    let dir = tempfile::tempdir().unwrap();
    let path = collected(&mut p, inst, dir.path());
    let paths = PatchPaths::from([(inst, path)]);
    let mut render = Offline::new(&p, &paths, 48_000, Time::ZERO, p.length, 0.5).unwrap();
    assert_eq!(render.frames(), 216_000);
    let mut audio = vec![[f32::NAN; 2]; 216_000];
    for block in audio.chunks_mut(511) {
        assert_eq!(render.read(block).unwrap(), block.len());
    }
    assert_eq!(render.read(&mut [[0.; 2]; 5]).unwrap(), 0);
    assert!(audio.iter().flatten().all(|v| v.is_finite()));
    let peak = audio.iter().flatten().map(|v| v.abs()).fold(0., f32::max);
    assert_eq!(render.peak(), peak);
    assert!(peak > 0.02);
    assert!(audio[0][0].abs() > 0.01);
    assert!(audio[96_000][0].abs() > 0.01);
    assert!(audio[192_000..194_000].iter().any(|a| a[0].abs() > 0.001));
    p.loop_range.enabled = true;
    let mut span = Offline::new(&p, &paths, 48_000, Time::new(3, 4), Time::ONE, 0.).unwrap();
    let mut silence = vec![[0.5; 2]; 24_000];
    assert_eq!(span.read(&mut silence).unwrap(), 24_000);
    assert!(silence.iter().flatten().all(|v| *v == 0.));
    let mut onset = Offline::new(&p, &paths, 48_000, Time::ONE, p.length, 0.).unwrap();
    onset.read(&mut silence).unwrap();
    assert!(silence[0][0].abs() > 0.01);
}

#[test]
fn export_excludes_unresolved_resources_and_handles_unassigned_instruments_as_silence() {
    let (mut p, _, inst) = reference();
    let mut render =
        Offline::new(&p, &PatchPaths::new(), 44_100, Time::ZERO, p.length, 0.).unwrap();
    let mut frames = [[1.; 2]; 8];
    render.read(&mut frames).unwrap();
    assert_eq!(frames, [[0.; 2]; 8]);
    let dir = tempfile::tempdir().unwrap();
    let path = collected(&mut p, inst, dir.path());
    assert!(matches!(
        Offline::new(&p, &PatchPaths::new(), 48_000, Time::ZERO, p.length, 0.),
        Err(EngineError::Dependency(_))
    ));
    p.requirements.push(Requirement {
        kind: "VST3".into(),
        name: "Missing".into(),
        product_id: "unknown".into(),
        vendor: "Vendor".into(),
        version: "1".into(),
        nodes: vec![inst],
        state: None,
    });
    assert!(matches!(
        Offline::new(
            &p,
            &PatchPaths::from([(inst, path)]),
            48_000,
            Time::ZERO,
            p.length,
            0.
        ),
        Err(EngineError::Dependency(_))
    ));
}

fn merged_events(second_start: Time) -> (Project, Id, Id) {
    let (mut p, first, inst) = reference();
    p.placements.truncate(1);
    p.patterns[0].notes.truncate(1);
    p.patterns[0].notes[0].duration = Time::new(192, 96_000);
    let b = Node::new(NodeKind::Oscillator, "Second", 0., 0.);
    let join = Node::new(NodeKind::MidiCombiner, "Overlap", 0., 0.);
    let mut pattern = Pattern::new("Second", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, second_start, Time::new(256, 96_000), 77));
    p.placements
        .push(Placement::new(b.id, &pattern, Time::ZERO));
    p.patterns.push(pattern);
    p.connections[0].to = join.id;
    p.connections.extend([
        Connection::new(&b, Port::Out, &join, 1),
        Connection::new(&join, Port::Out, p.node(inst).unwrap(), 0),
    ]);
    let id = b.id;
    p.nodes.extend([b, join]);
    (p, first, id)
}

#[test]
fn live_mute_ends_only_its_contribution_and_unmute_never_recreates_an_attack() {
    let (mut p, first, second) = merged_events(Time::new(64, 96_000));
    let mut graph = plan(&p);
    let mut out = [[0.; 2]; 128];
    graph
        .process(Window::running(0, 0), &mut out, &mut ())
        .unwrap();
    assert!(out.iter().all(|v| v[0] == 1.));
    node_mut(&mut p, first).controls.insert(Param::Mute, 1.);
    graph
        .refresh(
            &mut Score::new(&p, 48_000, None).unwrap(),
            128,
            Some(Window::running(128, 0)),
        )
        .unwrap();
    graph
        .process(Window::running(128, 0), &mut out, &mut ())
        .unwrap();
    assert!(out.iter().all(|v| v[0] == 1.));
    node_mut(&mut p, second).controls.insert(Param::Mute, 1.);
    graph
        .refresh(
            &mut Score::new(&p, 48_000, None).unwrap(),
            256,
            Some(Window::running(256, 0)),
        )
        .unwrap();
    graph
        .process(Window::running(256, 0), &mut out[..8], &mut ())
        .unwrap();
    assert_eq!(out[0][0], 0.);
    node_mut(&mut p, second).controls.insert(Param::Mute, 0.);
    graph
        .refresh(
            &mut Score::new(&p, 48_000, None).unwrap(),
            264,
            Some(Window::running(264, 0)),
        )
        .unwrap();
    graph
        .process(Window::running(264, 0), &mut out, &mut ())
        .unwrap();
    assert!(out.iter().all(|frame| frame[0] == 0.));
}

#[test]
fn fractional_intersection_must_not_retrigger_after_rounding_the_overlap_to_one_boundary() {
    #[derive(Default)]
    struct Count(usize, bool);
    impl Instrument for Count {
        fn layout(&self) -> Layout {
            Layout::Stereo
        }
        fn note_on(&mut self, _: u8, _: u8, _: f32, _: f32) {
            self.0 += 1;
            self.1 = true;
        }
        fn note_off(&mut self, _: u8) {
            self.1 = false;
        }
        fn active_voices(&self) -> u32 {
            u32::from(self.1)
        }
        fn reset(&mut self) {
            self.1 = false;
        }
        fn render(&mut self, frames: &mut [[f32; 2]]) {
            frames.fill([if self.1 { self.0 as f32 } else { 0. }; 2]);
        }
    }
    for (onset, attacks) in [
        (Time::new(1919, 960_000), 1.),
        (Time::new(1920, 960_000), 2.),
    ] {
        let (p, _, _) = merged_events(onset);
        let mut graph =
            Plan::with_factory(&p, 48_000, None, |_| Ok(Some(Box::<Count>::default()))).unwrap();
        let mut out = [[0.; 2]; 128];
        graph
            .process(Window::running(0, 0), &mut out, &mut ())
            .unwrap();
        graph
            .process(Window::running(128, 0), &mut out, &mut ())
            .unwrap();
        assert_eq!(out[64][0], attacks, "{onset:?}");
    }
}

#[test]
fn prepared_instruments_move_by_identity_on_rewire_with_no_second_construction() {
    use crate::render::Player;
    let (mut p, _, inst) = reference();
    let mut fx = Node::new(NodeKind::Effect(Effect::Delay), "Echo", 0., 0.);
    fx.sync.remove(&Param::Time);
    fx.controls.insert(Param::Time, 40.);
    p.connections.pop();
    p.connections.extend([
        Connection::new(p.node(inst).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::Out, p.master(), 0),
    ]);
    let echo = fx.id;
    p.nodes.push(fx);
    let graph = plan(&p);
    let previous = graph.slots();
    assert!(previous.contains_key(&inst) && previous.contains_key(&echo));
    let mut running = Player::new(graph);
    running.play();
    let mut out = [[0.; 2]; 2048];
    running.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[1920][0], 1.);
    p.connections.push(Connection::new(
        p.node(inst).unwrap(),
        Port::Out,
        p.master(),
        0,
    ));
    p.nodes.reverse();
    let next = Plan::with_slots(&p, 48_000, None, &previous, |_| {
        panic!("reloaded compatible source")
    })
    .unwrap();
    let mut prepared = Player::new(next);
    running.replace(&mut prepared);
    assert!(!running.playing);
    running.play();
    running.render(&mut out, &mut ()).unwrap();
    assert_eq!(
        out, [[0.; 2]; 2048],
        "processor retained an old gate or echo"
    );
    running.seek(Time::ZERO);
    running.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[0][0], 1.);
    assert_eq!(out[1920][0], 2.);
}

fn overlapping_chain() -> (Project, Id, Id) {
    let (mut project, first, _) = merged_events(Time::new(1, 4));
    let join = project.connections[0].to;
    project.patterns[0].notes[0].duration = Time::new(1, 2);
    project.patterns[0]
        .notes
        .push(Note::new(60, Time::new(1, 2), Time::new(1, 2), 100));
    project.patterns[1].notes[0].duration = Time::new(1, 2);
    (project, first, join)
}

#[test]
fn merged_chain_keeps_real_continuations_after_unmuting_an_earlier_onset() {
    use crate::render::Player;
    let (mut project, first, join) = overlapping_chain();
    node_mut(&mut project, first)
        .controls
        .insert(Param::Mute, 1.);
    let mut player = Player::new(plan(&project));
    player.seek(Time::new(1, 8));
    player.play();
    let mut sound = vec![[0.; 2]; 60_001];
    player.render(&mut sound[..24_000], &mut ()).unwrap();
    assert_eq!(sound[11_999][0], 0.);
    assert_eq!(sound[12_000][0], 1.);
    node_mut(&mut project, first)
        .controls
        .insert(Param::Mute, 0.);
    player
        .refresh(&mut Score::new(&project, 48_000, None).unwrap())
        .unwrap();
    player.render(&mut sound[..60_000], &mut ()).unwrap();
    assert_eq!(player.midi().snapshot()[&join].len(), 1);
    assert_eq!(
        sound[..60_000].iter().position(|f| f[0] != 1.),
        None,
        "lost the held pitch after the first contribution ended"
    );
    player.render(&mut sound[60_000..], &mut ()).unwrap();
    assert_eq!(sound[60_000][0], 0.);
    assert!(player.midi().snapshot()[&join].is_empty());
}

#[test]
fn merged_chain_display_ignores_a_retroactively_moved_unplayed_note() {
    use crate::render::Player;
    let (mut project, _, join) = overlapping_chain();
    let mut player = Player::new(plan(&project));
    player.play();
    let mut sound = vec![[0.; 2]; 12_000];
    player.render(&mut sound, &mut ()).unwrap();
    assert_eq!(player.midi().snapshot()[&join].len(), 1);
    project.patterns[0].notes.clear();
    project.patterns[1].notes[0].start = Time::new(1, 16);
    player
        .refresh(&mut Score::new(&project, 48_000, None).unwrap())
        .unwrap();
    player.render(&mut sound, &mut ()).unwrap();
    assert!(sound.iter().all(|f| *f == [0.; 2]));
    assert!(player.midi().snapshot()[&join].is_empty());
}

#[test]
fn merged_chain_after_seek_does_not_invent_a_missing_first_attack() {
    use crate::render::Player;
    let (project, _, join) = overlapping_chain();
    let mut player = Player::new(plan(&project));
    player.seek(Time::new(1, 8));
    player.play();
    let mut sound = vec![[0.; 2]; 72_000];
    player.render(&mut sound, &mut ()).unwrap();
    assert!(sound.iter().all(|f| *f == [0.; 2]));
    assert!(player.midi().snapshot()[&join].is_empty());
}

#[test]
fn merged_chain_of_subframe_notes_clears_the_first_displayed_attack_on_final_release() {
    use crate::render::Player;
    let (mut project, osc, _) = reference();
    let step = Time::new(1, 1_000_000);
    project.patterns[0].notes = vec![
        Note::new(60, Time::ZERO, step, 100),
        Note::new(60, step, step, 75),
    ];
    let mut player = Player::new(plan(&project));
    player.play();
    let mut out = [[0.; 2]; 1];
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[0][0], 1.);
    assert_eq!(player.midi().snapshot()[&osc].len(), 1);
    player.render(&mut out, &mut ()).unwrap();
    assert_eq!(out[0][0], 0.);
    assert!(player.midi().snapshot()[&osc].is_empty());
}

#[test]
fn legacy_shelf_reference_and_repeated_bands_reach_both_render_paths() {
    let mut outputs = Vec::new();
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        let (mut p, _, instrument) = reference();
        let mut fx = Node::new(kind, "Filter", 0., 0.);
        fx.controls.insert(Param::LowCut, 86.);
        fx.controls.insert(Param::HighShelf, 3.);
        let port = if kind == NodeKind::Splitter {
            Port::A
        } else {
            Port::Out
        };
        p.connections.pop();
        p.connections.extend([
            Connection::new(p.node(instrument).unwrap(), Port::Out, &fx, 0),
            Connection::new(&fx, port, p.master(), 0),
        ]);
        let target = Target::Node(fx.id, Param::HighShelf);
        p.nodes.push(fx);
        automation(
            &mut p,
            target,
            &[(Time::ZERO, 3.), (Time::new(1, 12000), -3.)],
        );
        let mut legacy = serde_json::to_value(&p).unwrap();
        legacy["nodes"][3]["controls"]
            .as_object_mut()
            .unwrap()
            .remove("shelfFrequency");
        let render = |data: &serde_json::Value| {
            let project: Project = serde_json::from_value(data.clone()).unwrap();
            let mut frames = [[0.; 2]; 8];
            plan(&project)
                .process(Window::running(0, 0), &mut frames, &mut ())
                .unwrap();
            frames.map(|frame| frame[0])
        };
        let original = render(&legacy);
        // Recorded from the original two-control processor with this exact curve.
        let expected = [
            1.2975202, 1.0185666, 0.86666876, 0.8047451, 0.79123956, 0.7965522, 0.8044441,
            0.8082503,
        ];
        for (frame, reference) in original.into_iter().zip(expected) {
            assert!((frame - reference).abs() < 1e-6);
        }
        legacy["nodes"][3]["bands"] = serde_json::json!([
            {"id": Id::new(), "controls": {"frequency": 200., "gain": 4.}},
            {"id": Id::new(), "controls": {"frequency": 2000., "gain": -7.}}
        ]);
        let bands = render(&legacy);
        assert_ne!(original, bands, "band gains must reach the processor");
        outputs.push(bands);
    }
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn a_reordered_band_keeps_its_own_automation_lane_and_override() {
    use crate::dsp::EffectValues;
    let (mut p, _, _) = reference();
    let mut fx = Node::new(NodeKind::Splitter, "Filter", 0., 0.);
    let id = fx.id;
    let band = EqBand::default();
    let gain = Target::Band(id, band.id, Param::Gain);
    let mut other = EqBand::default();
    other.controls.insert(Param::Gain, -3.);
    fx.bands.extend([band, other]);
    p.nodes.push(fx);
    automation(&mut p, gain, &[(Time::ZERO, 0.), (Time::ONE, 9.)]);
    let clock = Clock::new(&p, 48000).unwrap();
    let read = |p: &Project| {
        let lanes = Parameters::node(p, p.node(id).unwrap(), clock).unwrap();
        let values = lanes.effect_values(Window::running(48000, 0), 0);
        [0, 1].map(|i| values.band(i, Param::Gain))
    };
    assert_eq!(read(&p), [4.5, -3.]);
    node_mut(&mut p, id).bands.swap(0, 1);
    assert_eq!(read(&p), [-3., 4.5]);
    p.curves[0].override_value = Some(2.);
    assert_eq!(read(&p), [-3., 2.]);
}

#[test]
fn effect_samples_are_block_independent_with_an_identical_input() {
    // TestVoice supplies the same stereo step regardless of the host's read size.
    let (mut project, _, instrument) = reference();
    let mut fx = Node::new(NodeKind::Splitter, "Shelves", 0., 0.);
    let id = fx.id;
    let mut a = EqBand::default();
    let mut b = EqBand::default();
    a.controls.insert(Param::Frequency, 80.);
    b.controls.insert(Param::Frequency, 2000.);
    b.controls.insert(Param::Gain, 6.);
    let gain = Target::Band(id, a.id, Param::Gain);
    fx.bands.extend([b, a]);
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, Port::A, project.master(), 0),
    ]);
    project.nodes.push(fx);
    let at = |sample| Time::new(sample, 96_000);
    automation(&mut project, gain, &[(at(0), -7.), (at(253), 6.)]);
    automation(
        &mut project,
        Target::Node(id, Param::ShelfFrequency),
        &[(at(0), 7000.), (at(65), 140.)],
    );
    automation(
        &mut project,
        Target::Node(id, Param::Effect),
        &[(at(0), 0.), (at(70), 4.), (at(131), 0.)],
    );
    let render = |size| {
        let mut plan = plan(&project);
        let mut output = [[0.; 2]; 400];
        for (i, chunk) in output.chunks_mut(size).enumerate() {
            plan.process(Window::running((i * size) as u64, 0), chunk, &mut ())
                .unwrap();
        }
        output
    };
    let expected = render(1);
    assert_ne!(expected[69], expected[70]);
    for size in [7, 31, 64, 127, 128] {
        assert_eq!(render(size), expected);
    }
}

pub(super) fn shelf_project(kind: NodeKind, band: bool, hz: f64, db: f64) -> (Project, Id, Target) {
    let (mut project, _, instrument) = reference();
    let mut fx = Node::new(kind, "Shelves", 0., 0.);
    let target = if band {
        fx.controls.insert(Param::HighShelf, 0.);
        let mut band = EqBand::default();
        band.controls.insert(Param::Frequency, hz);
        band.controls.insert(Param::Gain, db);
        let target = Target::Band(fx.id, band.id, Param::Frequency);
        fx.bands.push(band);
        target
    } else {
        fx.controls.insert(Param::ShelfFrequency, hz);
        fx.controls.insert(Param::HighShelf, db);
        Target::Node(fx.id, Param::ShelfFrequency)
    };
    let port = if kind == NodeKind::Splitter {
        Port::A
    } else {
        Port::Out
    };
    project.connections.pop();
    project.connections.extend([
        Connection::new(project.node(instrument).unwrap(), Port::Out, &fx, 0),
        Connection::new(&fx, port, project.master(), 0),
    ]);
    project.nodes.push(fx);
    (project, instrument, target)
}

fn check_rapid_shelf_tuning(repeated: bool) {
    let (mut project, instrument, target) =
        shelf_project(NodeKind::Effect(Effect::Eq), repeated, 5000., 3.);
    let dir = tempfile::tempdir().unwrap();
    let path = collected(&mut project, instrument, dir.path());
    let paths = PatchPaths::from([(instrument, path)]);
    // One 5 kHz sample every 10 ms. The shelf otherwise stays at 20 Hz.
    let points: Vec<_> = (0..40)
        .flat_map(|i| {
            let start = 480 * i;
            [(start, 5000.), (start + 1, 20.), (start + 479, 20.)]
        })
        .map(|(frame, hz)| (Time::new(frame, 96_000), hz))
        .collect();
    let peak = |project: &Project| {
        let mut render =
            Offline::new(project, &paths, 48_000, Time::ZERO, Time::new(1, 2), 0.).unwrap();
        let mut buffer = [[0.; 2]; 128];
        while render.read(&mut buffer).unwrap() > 0 {}
        render.peak()
    };
    let original = peak(&project);
    for pulses in [2, 40] {
        let mut automated = project.clone();
        automation(&mut automated, target, &points[..3 * pulses - 1]);
        let actual = peak(&automated);
        // Moving the +3 dB shelf below the 440 Hz tone should boost it modestly.
        assert!(
            (1.05..2.).contains(&(actual / original)),
            "{pulses} pulses changed the peak from {original} to {actual}"
        );
    }
}

#[test]
fn rapid_shelf_frequency_automation_stays_bounded() {
    check_rapid_shelf_tuning(false);
}

#[test]
fn rapid_band_frequency_automation_stays_bounded() {
    check_rapid_shelf_tuning(true);
}

fn shelf_response(project: &Project, rate: u32) -> [f32; 16] {
    let mut graph = Plan::with_factory(project, rate, None, |_| {
        Ok(Some(Box::<TestVoice>::default()))
    })
    .unwrap();
    let mut out = [[0.; 2]; 16];
    graph
        .process(Window::running(0, 0), &mut out, &mut ())
        .unwrap();
    out.map(|frame| frame[0])
}

#[test]
fn device_at_32_khz_resolves_manual_and_automated_shelves_up_to_10_khz() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        for band in [false, true] {
            let [low, middle, high] = [8000., 9000., 10000.].map(|hz| {
                let (project, _, _) = shelf_project(kind, band, hz, 9.);
                shelf_response(&project, 32_000)
            });
            assert!(low[0] > middle[0] && middle[0] > high[0]);
            let (mut project, _, target) = shelf_project(kind, band, 10000., 9.);
            automation(
                &mut project,
                target,
                &[(Time::ZERO, 8000.), (Time::new(8, 64_000), 10000.)],
            );
            let sweep = shelf_response(&project, 32_000);
            assert_eq!(sweep[0], low[0]);
            assert_ne!(sweep[1], low[1]);
            assert!(sweep.into_iter().all(f32::is_finite));
        }
    }
}

#[test]
fn synthetic_shelf_limit_is_separate_from_device_tuning_even_at_8_khz() {
    for band in [false, true] {
        let [low, high, maximum] = [2000., 3000., 10000.].map(|hz| {
            let (project, _, target) = shelf_project(NodeKind::Splitter, band, hz, 9.);
            let plot = crate::splitter_preview(&project, target.owner(), None, Time::ZERO).unwrap();
            (plot.a, shelf_response(&project, 8000))
        });
        assert!(low.0 == high.0 && low.0 == maximum.0);
        assert_ne!(low.1, high.1);
        assert!(maximum.1.into_iter().all(f32::is_finite));
    }
}

#[test]
fn legacy_shelf_samples_and_continuous_tuning_survive_low_device_rates() {
    let kind = NodeKind::Effect(Effect::Eq);
    let (project, _, _) = shelf_project(kind, false, 5000., 9.);
    let mut legacy = serde_json::to_value(project).unwrap();
    legacy["nodes"][3]["controls"]
        .as_object_mut()
        .unwrap()
        .remove("shelfFrequency");
    let project: Project = serde_json::from_value(legacy).unwrap();
    // Captured before separating the preview and device tuning limits.
    for (rate, expected) in [
        (8000, [1.6005063, 0.48440903, 0.72110844, 0.7367022]),
        (16000, [1.6391882, 0.5743093, 0.8419703, 0.89506054]),
        (32000, [1.9859686, 0.8994805, 0.69824487, 0.81628036]),
    ] {
        let samples = shelf_response(&project, rate);
        for (sample, reference) in samples.iter().zip(expected) {
            assert!((sample - reference).abs() < 1e-6);
        }
        let [below, above] = [4999., 5001.].map(|hz| {
            let (edited, _, _) = shelf_project(kind, false, hz, 9.);
            shelf_response(&edited, rate)[0]
        });
        assert!(below > samples[0] && samples[0] > above && below - above < 0.001);
    }
}

#[test]
fn shelf_automation_near_nyquist_stays_finite_at_low_device_rates() {
    for rate in [8000, 16000, 20000] {
        let points: Vec<_> = (0..16)
            .map(|i| {
                let hz = if i % 2 == 0 { 10000. } else { 20. };
                (Time::new(i, i64::from(rate) * 2), hz)
            })
            .collect();
        for band in [false, true] {
            let (mut project, _, target) = shelf_project(NodeKind::Splitter, band, 5000., 9.);
            automation(&mut project, target, &points);
            assert!(
                shelf_response(&project, rate)
                    .iter()
                    .all(|v| v.is_finite() && v.abs() < 8.)
            );
        }
    }
}

fn check_live_band_gain(kind: NodeKind, release: bool, audition: bool) {
    use crate::{live_tests::no_heap, render::Player};
    let (mut project, instrument, frequency) = shelf_project(kind, true, 20., 0.);
    let fx = node_mut(&mut project, frequency.owner());
    let gain = Target::Band(fx.id, fx.bands[0].id, Param::Gain);
    // Balance TestVoice's [1, -0.5] to [0.25, -0.5].
    node_mut(&mut project, instrument)
        .controls
        .insert(Param::Pan, 0.25f64.acos() * 200. / std::f64::consts::PI);
    if release {
        automation(&mut project, gain, &[(Time::ZERO, 9.), (Time::ONE, 9.)]);
        project.curves[0].override_value = Some(0.);
    }
    let mut live = Player::new(plan(&project));
    if audition {
        live.audition(project.connections[0].from, 60, 100);
    } else {
        live.play();
    }
    let mut actual = [[0.; 2]; 257];
    live.render(&mut actual[..16], &mut ()).unwrap();
    if release {
        project.curves[0].override_value = None;
    } else {
        node_mut(&mut project, gain.owner()).bands[0]
            .controls
            .insert(Param::Gain, 9.);
    }
    let mut next = Score::new(&project, 48_000, None).unwrap();
    let mut slower = project.clone();
    slower.bpm = 80.;
    let mut tempo = Score::new(&slower, 48_000, None).unwrap();
    no_heap(|| {
        live.refresh(&mut next).unwrap();
        live.render(&mut actual[16..96], &mut ()).unwrap();
        live.refresh(&mut tempo).unwrap();
        live.render(&mut actual[96..], &mut ()).unwrap();
    });
    if audition {
        assert_eq!(live.cursor, 0);
    }

    // An explicit point per sample independently specifies a linear amplitude
    // transition. The shelf's response includes its previous filter history.
    let points: Vec<_> = (0..=240)
        .map(|i| {
            let amplitude = 1. + (10f64.powf(9. / 20.) - 1.) * i as f64 / 240.;
            (Time::new(16 + i, 96_000), (20. * amplitude.log10()).min(9.))
        })
        .collect();
    project.curves.clear();
    automation(&mut project, gain, &points);
    let mut scheduled = Player::new(plan(&project));
    scheduled.play();
    let mut expected = [[0.; 2]; 257];
    scheduled.render(&mut expected, &mut ()).unwrap();
    for (i, (frame, reference)) in actual.into_iter().zip(expected).enumerate() {
        for channel in 0..2 {
            assert!(
                (frame[channel] - reference[channel]).abs() < 1e-6,
                "{kind:?} release={release}, frame {i}: {frame:?} vs {reference:?}"
            );
        }
    }
}

#[test]
fn live_eq_band_gain_ramps_for_manual_edits() {
    check_live_band_gain(NodeKind::Effect(Effect::Eq), false, false);
}

#[test]
fn live_eq_band_gain_ramps_when_releasing_an_override() {
    check_live_band_gain(NodeKind::Effect(Effect::Eq), true, false);
}

#[test]
fn live_splitter_band_gain_ramps_for_manual_edits() {
    check_live_band_gain(NodeKind::Splitter, false, false);
}

#[test]
fn live_splitter_band_gain_ramps_when_releasing_an_override() {
    check_live_band_gain(NodeKind::Splitter, true, false);
}

#[test]
fn band_gain_ramps_while_the_audition_cursor_is_frozen() {
    check_live_band_gain(NodeKind::Splitter, true, true);
}

#[test]
fn band_gain_ramp_follows_the_band_id_across_prepared_lane_order() {
    use crate::dsp::EffectValues;
    let (mut project, _, target) = shelf_project(NodeKind::Splitter, true, 20., 0.);
    let id = target.owner();
    let mut other = EqBand::default();
    other.controls.insert(Param::Gain, -9.);
    node_mut(&mut project, id).bands.push(other);
    let clock = Clock::new(&project, 48_000).unwrap();
    let compile = |p: &Project| Parameters::node(p, p.node(id).unwrap(), clock).unwrap();
    let old = compile(&project);
    let node = node_mut(&mut project, id);
    node.bands.swap(0, 1);
    node.bands[1].controls.insert(Param::Gain, 9.);
    let mut next = compile(&project);
    crate::live_tests::no_heap(|| next.transition(&old, 0, Window::running(0, 0), 48_000));
    for elapsed in [0, 1, 120, 239, 240, 241] {
        let values = next.effect_values(Window::running(0, 0), elapsed);
        assert_eq!(values.band(0, Param::Gain), -9.);
        let expected = 1. + (amplitude(9.) - 1.) * (elapsed.min(240) as f32 / 240.);
        assert!((amplitude(values.band(1, Param::Gain)) - expected).abs() < 1e-6);
    }
    node_mut(&mut project, id).bands[1]
        .controls
        .insert(Param::Gain, -9.);
    let mut retargeted = compile(&project);
    retargeted.transition(&next, 120, Window::running(120, 0), 48_000);
    let halfway = (1. + amplitude(9.)) * 0.5;
    let read = |lanes: &Parameters| {
        lanes
            .effect_values(Window::running(120, 0), 0)
            .band(1, Param::Gain)
    };
    assert!((amplitude(read(&retargeted)) - halfway).abs() < 1e-6);
    retargeted.reset();
    assert_eq!(read(&retargeted), -9.);
}

#[test]
fn band_gain_release_joins_the_running_curve_at_the_device_rate() {
    use crate::dsp::EffectValues;
    let (mut project, _, target) = shelf_project(NodeKind::Effect(Effect::Eq), true, 500., 0.);
    let id = target.owner();
    let gain = Target::Band(id, project.node(id).unwrap().bands[0].id, Param::Gain);
    // At 120 BPM these points are ten milliseconds apart.
    automation(
        &mut project,
        gain,
        &[(Time::ZERO, -9.), (Time::new(1, 200), 9.)],
    );
    let mut overridden = project.clone();
    overridden.curves[0].override_value = Some(6.);
    for (rate, duration) in [(44_100, 221), (48_000, 240), (96_000, 480)] {
        let clock = Clock::new(&project, rate).unwrap();
        let compile = |p: &Project| Parameters::node(p, p.node(id).unwrap(), clock).unwrap();
        let old = compile(&overridden);
        let mut next = compile(&project);
        let window = Window::running(0, 0);
        next.transition(&old, 0, window, rate);
        let db = |i| next.effect_values(window, i).band(0, Param::Gain);
        let reference = |i: usize| -9. + 18. * i as f64 / (rate / 100) as f64;
        let end = amplitude(reference(duration));
        let penultimate =
            amplitude(6.) + (end - amplitude(6.)) * ((duration - 1) as f32 / duration as f32);
        assert!((amplitude(db(duration - 1)) - penultimate).abs() < 1e-6);
        for i in [duration, duration + 1, duration + 2] {
            assert!((db(i) - reference(i)).abs() < 1e-12);
        }
    }
}

fn check_play_during_band_release(kind: NodeKind) {
    use crate::{live_tests::no_heap, render::Player};
    let (mut project, _, frequency) = shelf_project(kind, true, 20., 0.);
    let fx = project.node(frequency.owner()).unwrap();
    let gain = Target::Band(fx.id, fx.bands[0].id, Param::Gain);
    let at = |frame| Time::new(frame, 96_000);
    automation(&mut project, gain, &[(at(0), -9.), (at(160), 9.)]);
    project.curves[0].override_value = Some(0.);
    let mut live = Player::new(plan(&project));
    live.audition(project.connections[0].from, 61, 100);
    let mut actual = [[0.; 2]; 257];
    live.render(&mut actual[..16], &mut ()).unwrap();
    project.curves[0].override_value = None;
    let mut released = Score::new(&project, 48_000, None).unwrap();
    no_heap(|| {
        live.refresh(&mut released).unwrap();
        live.render(&mut actual[16..96], &mut ()).unwrap();
        assert_eq!(live.cursor, 0);
        live.play();
        live.render(&mut actual[96..], &mut ()).unwrap();
    });

    // Match the audition voice and the additional scheduled voice at Play.
    // The first 80 frames head toward -9 dB, then 160 frames reach +9 dB.
    project.patterns[0]
        .notes
        .push(Note::new(61, at(96), Time::new(1, 4), 100));
    let middle = 1. + (amplitude(-9.) - 1.) * (80. / 240.);
    let points: Vec<_> = (0..=240)
        .map(|i| {
            let level = if i < 80 {
                1. + (amplitude(-9.) - 1.) * (i as f32 / 240.)
            } else {
                middle + (amplitude(9.) - middle) * ((i - 80) as f32 / 160.)
            };
            (at(16 + i), (20. * f64::from(level).log10()).min(9.))
        })
        .collect();
    project.curves.clear();
    automation(&mut project, gain, &points);
    let mut reference = Player::new(plan(&project));
    reference.play();
    let mut expected = [[0.; 2]; 257];
    reference.render(&mut expected, &mut ()).unwrap();
    for (i, (frame, reference)) in actual.into_iter().zip(expected).enumerate() {
        for channel in 0..2 {
            assert!(
                (frame[channel] - reference[channel]).abs() < 1e-6,
                "{kind:?} frame {i}: {frame:?} vs {reference:?}"
            );
        }
    }
}

#[test]
fn play_during_eq_band_release_retargets_the_remaining_ramp() {
    check_play_during_band_release(NodeKind::Effect(Effect::Eq));
}

#[test]
fn play_during_splitter_band_release_retargets_the_remaining_ramp() {
    check_play_during_band_release(NodeKind::Splitter);
}

fn check_add_curve_during_band_edit(kind: NodeKind) {
    use crate::{live_tests::no_heap, render::Player};
    let (project, _, frequency) = shelf_project(kind, true, 20., 0.);
    let fx = project.node(frequency.owner()).unwrap();
    let gain = Target::Band(fx.id, fx.bands[0].id, Param::Gain);
    let render = |add_curve| {
        let mut session = Session::new(project.clone()).unwrap();
        let mut live = Player::new(plan(&project));
        live.play();
        let mut sound = [[0.; 2]; 257];
        live.render(&mut sound[..16], &mut ()).unwrap();
        session.execute(Command::SetValue(gain, 9.)).unwrap();
        let mut direct = Score::new(session.project(), 48_000, None).unwrap();
        live.refresh(&mut direct).unwrap();
        live.render(&mut sound[16..32], &mut ()).unwrap();
        if add_curve {
            session.execute(Command::AddCurve(gain)).unwrap();
            let mut curve = Score::new(session.project(), 48_000, None).unwrap();
            no_heap(|| live.refresh(&mut curve).unwrap());
        }
        no_heap(|| live.render(&mut sound[32..], &mut ()).unwrap());
        sound
    };
    for (i, (actual, expected)) in render(true).into_iter().zip(render(false)).enumerate() {
        for channel in 0..2 {
            assert!(
                (actual[channel] - expected[channel]).abs() < 1e-6,
                "{kind:?} frame {i}: {actual:?} vs {expected:?}"
            );
        }
    }
}

#[test]
fn adding_a_curve_during_an_eq_band_edit_preserves_the_remaining_ramp() {
    check_add_curve_during_band_edit(NodeKind::Effect(Effect::Eq));
}

#[test]
fn adding_a_curve_during_a_splitter_band_edit_preserves_the_remaining_ramp() {
    check_add_curve_during_band_edit(NodeKind::Splitter);
}

#[test]
fn linking_a_populated_band_curve_keeps_scheduled_points_at_their_frames() {
    use crate::dsp::EffectValues;
    let (mut project, _, frequency) = shelf_project(NodeKind::Effect(Effect::Eq), true, 20., 0.);
    let id = frequency.owner();
    let gain = Target::Band(id, project.node(id).unwrap().bands[0].id, Param::Gain);
    let clock = Clock::new(&project, 48_000).unwrap();
    let compile = |p: &Project| Parameters::node(p, p.node(id).unwrap(), clock).unwrap();
    let original = compile(&project);
    node_mut(&mut project, id).bands[0]
        .controls
        .insert(Param::Gain, 9.);
    let mut manual = compile(&project);
    manual.transition(&original, 0, Window::running(0, 0), 48_000);
    automation(
        &mut project,
        gain,
        &[(Time::ZERO, 9.), (Time::new(17, 96_000), -9.)],
    );
    let mut linked = compile(&project);
    let window = Window::running(16, 0);
    linked.transition(&manual, 16, window, 48_000);
    assert_eq!(linked.effect_values(window, 1).band(0, Param::Gain), -9.);
}

fn check_points_after_linking_gain(kind: NodeKind, release: bool) {
    use crate::{dsp::EffectValues, live_tests::no_heap};
    let (project, _, frequency) = shelf_project(kind, true, 20., 0.);
    let id = frequency.owner();
    let gain = Target::Band(id, project.node(id).unwrap().bands[0].id, Param::Gain);
    let clock = Clock::new(&project, 48_000).unwrap();
    let compile =
        |s: &Session| Parameters::node(s.project(), s.project().node(id).unwrap(), clock).unwrap();
    let at = |i| Time::new(i, 96_000);
    let mut session = Session::new(project).unwrap();
    if release {
        session.execute(Command::SetValue(gain, 9.)).unwrap();
        session.execute(Command::AddCurve(gain)).unwrap();
        session.execute(Command::SetValue(gain, 0.)).unwrap();
    }
    let old = compile(&session);
    let command = if release {
        Command::ResumeAutomation(Some(gain))
    } else {
        Command::SetValue(gain, 9.)
    };
    session.execute(command).unwrap();
    let mut ramp = compile(&session);
    ramp.transition(&old, 0, Window::running(0, 0), 48_000);

    // From frame 16 both projects have the same curve and audible level.
    // Only the reason for the transition differs.
    if !release {
        session.execute(Command::AddCurve(gain)).unwrap();
    }
    let mut linked = compile(&session);
    linked.transition(&ramp, 16, Window::running(16, 0), 48_000);
    let mut refreshed = compile(&session);
    refreshed.transition(&linked, 24, Window::running(24, 0), 48_000);
    session
        .execute(Command::SetPoint(gain, at(33), -9.))
        .unwrap();
    session
        .execute(Command::SetPoint(gain, at(34), 9.))
        .unwrap();
    if release {
        session
            .execute(Command::SetPoint(gain, at(240), -3.))
            .unwrap();
    }
    let window = Window::running(32, 0);
    for previous in [&linked, &refreshed] {
        let mut edited = compile(&session);
        no_heap(|| edited.transition(previous, 32, window, 48_000));
        let db = |i| edited.effect_values(window, i).band(0, Param::Gain);
        if release {
            let from = 1. + (amplitude(9.) - 1.) * (32. / 240.);
            for i in 0..208 {
                let expected = from + (amplitude(-3.) - from) * (i as f32 / 208.);
                assert!(
                    (amplitude(db(i)) - expected).abs() < 1e-6,
                    "{kind:?} frame {}: {} vs {expected}",
                    i + 32,
                    amplitude(db(i))
                );
            }
            assert_eq!(db(208), -3.);
        } else {
            assert_eq!([db(1), db(2)], [-9., 9.], "{kind:?}");
            let mut combined = compile(&session);
            combined.transition(&ramp, 32, window, 48_000);
            for i in 0..=208 {
                assert_eq!(
                    db(i),
                    combined.effect_values(window, i).band(0, Param::Gain)
                );
            }
        }
    }
}

#[test]
fn populated_eq_curve_takes_over_from_the_linked_manual_ramp() {
    check_points_after_linking_gain(NodeKind::Effect(Effect::Eq), false);
}

#[test]
fn populated_splitter_curve_takes_over_from_the_linked_manual_ramp() {
    check_points_after_linking_gain(NodeKind::Splitter, false);
}

#[test]
fn populated_curve_preserves_a_return_from_an_actual_override() {
    for kind in [NodeKind::Effect(Effect::Eq), NodeKind::Splitter] {
        check_points_after_linking_gain(kind, true);
    }
}

#[test]
fn moving_the_initial_point_off_time_zero_takes_effect_even_if_it_rounds_to_frame_zero() {
    use crate::dsp::EffectValues;
    let (project, _, frequency) = shelf_project(NodeKind::Effect(Effect::Eq), true, 20., 0.);
    let id = frequency.owner();
    let gain = Target::Band(id, project.node(id).unwrap().bands[0].id, Param::Gain);
    let time = Time::new(1, 300_000);
    for (rate, frame) in [(96_000, 1), (48_000, 0)] {
        let clock = Clock::new(&project, rate).unwrap();
        assert_eq!(clock.at(time).unwrap(), frame);
        let compile = |s: &Session| {
            Parameters::node(s.project(), s.project().node(id).unwrap(), clock).unwrap()
        };
        let mut session = Session::new(project.clone()).unwrap();
        let initial = compile(&session);
        session.execute(Command::SetValue(gain, 9.)).unwrap();
        session.execute(Command::AddCurve(gain)).unwrap();
        let mut linked = compile(&session);
        linked.transition(&initial, 0, Window::running(0, 0), rate);
        let point = session.project().curves[0].points[0].id;
        session
            .execute(Command::MovePoint(gain, point, time, 9.))
            .unwrap();
        let mut moved = compile(&session);
        let window = Window::running(16, 0);
        moved.transition(&linked, 16, window, rate);
        assert_eq!(
            moved.effect_values(window, 0).band(0, Param::Gain),
            9.,
            "{rate} Hz"
        );
    }
}

#[test]
fn vertical_jump_selects_the_outgoing_mix_at_the_exact_sample() {
    let (mut p, _, _) = reference();
    let fx = Node::new(NodeKind::Effect(Effect::Reverb), "Room", 600., 0.);
    let target = Target::Node(fx.id, Param::ReverbMix);
    p.nodes.push(fx.clone());
    automation(
        &mut p,
        target,
        &[(Time::ZERO, 100.), (Time::ONE, 50.), (Time::ONE, 0.)],
    );
    p.validate().unwrap();
    let clock = Clock::new(&p, 48_000).unwrap();
    let params = Parameters::node(&p, &fx, clock).unwrap();
    for frame in [0, 48_000, 95_999, 96_000, 96_001, 192_000, 96_000, 48_000] {
        let expected = if frame < 96_000 {
            100. - 50. * frame as f64 / 96_000.
        } else {
            0.
        };
        let at = Time::new(frame as i64, 96_000);
        assert!((params.at(Param::ReverbMix, frame) - expected).abs() < 1e-10);
        assert!((p.value(target, at).unwrap() - expected).abs() < 1e-10);
    }
}

#[test]
fn vertical_jump_repeats_sample_accurately_on_loop_and_seek_at_different_block_sizes() {
    let (mut p, _, _) = reference();
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(5, 4),
    };
    let gain = Target::Node(p.master().id, Param::Volume);
    automation(
        &mut p,
        gain,
        &[(Time::ZERO, 0.), (Time::ONE, -6.), (Time::ONE, -24.)],
    );
    p.validate().unwrap();
    for size in [63, 512, 2048] {
        let mut player = crate::render::Player::new(plan(&p));
        player.play();
        let mut out = vec![[0.; 2]; 216_002];
        for block in out.chunks_mut(size) {
            player.render(block, &mut ()).unwrap();
        }
        for start in [0, 120_000] {
            assert!((out[start + 95_999][0] - amplitude(-6. * 95_999. / 96_000.)).abs() < 1e-6);
            assert!((out[start + 96_000][0] - amplitude(-24.)).abs() < 1e-6);
        }
        player.seek(Time::ONE);
        player.render(&mut out[..size], &mut ()).unwrap();
        assert!((out[0][0] - amplitude(-24.)).abs() < 1e-6);
    }
}

#[test]
fn returning_to_a_gain_curve_never_smears_a_scheduled_vertical_jump() {
    for send in [false, true] {
        let (mut p, _, instrument) = reference();
        let connection = &p.connections[1];
        let target = if send {
            Target::Connection(connection.id, Param::Send)
        } else {
            Target::Node(instrument, Param::Volume)
        };
        let key = target.param();
        automation(
            &mut p,
            target,
            &[(Time::ZERO, 0.), (Time::ONE, 0.), (Time::ONE, -20.)],
        );
        p.validate().unwrap();
        let clock = Clock::new(&p, 48_000).unwrap();
        let parameters = |project: &Project| {
            if send {
                Parameters::connection(project, &project.connections[1], clock).unwrap()
            } else {
                Parameters::node(project, project.node(instrument).unwrap(), clock).unwrap()
            }
        };
        for level in [0., -6.] {
            let mut over = p.clone();
            over.curves[0].override_value = Some(level);
            let manual = parameters(&over);
            for before in [240, 120, 1, 0] {
                let frame = 96_000 - before;
                let window = Window::running(frame, 0);
                let mut resumed = parameters(&p);
                resumed.transition(&manual, frame, window, 48_000);
                for i in 0..=241 {
                    let expected = if i < before {
                        amplitude(level) + (1. - amplitude(level)) * i as f32 / before as f32
                    } else {
                        amplitude(-20.)
                    };
                    let actual = resumed.gain(key, window, i as usize);
                    assert!(
                        (actual - expected).abs() < 1e-6,
                        "{key:?}, override {level}, release {before} frames before jump, frame {}: {actual} vs {expected}",
                        frame + i
                    );
                }
            }
        }
    }
}

#[test]
fn returning_at_two_distinct_times_that_round_to_one_frame_still_ramps() {
    let (mut p, _, id) = reference();
    let target = Target::Node(id, Param::Volume);
    automation(
        &mut p,
        target,
        &[
            (Time::ZERO, 0.),
            (Time::ONE, 0.),
            (Time::new(1_000_001, 1_000_000), 0.),
        ],
    );
    p.validate().unwrap();
    let clock = Clock::new(&p, 48_000).unwrap();
    let mut automatic = Parameters::node(&p, p.node(id).unwrap(), clock).unwrap();
    p.curves[0].override_value = Some(-20.);
    let manual = Parameters::node(&p, p.node(id).unwrap(), clock).unwrap();
    let window = Window::running(96_000, 0);
    automatic.transition(&manual, 96_000, window, 48_000);
    for (i, want) in [(0, 0.1), (120, 0.55), (240, 1.)] {
        assert!((automatic.gain(Param::Volume, window, i) - want).abs() < 1e-6);
    }
}

#[test]
fn bend_segment_live_seek_and_jump_use_identical_sample_time_in_each_callback_size() {
    let (mut p, _, _) = reference();
    // Seeking clears held notes. Put a fresh onset on every tested seek target.
    p.patterns[0].notes = (0..5)
        .map(|step| Note::new(60, Time::new(step, 200), Time::new(1, 200), 100))
        .collect();
    let t = Target::Node(p.master().id, Param::Volume);
    let at = Time::new(1, 100);
    automation(
        &mut p,
        t,
        &[
            (Time::ZERO, 0.),
            (at, -10.),
            (at, -30.),
            (Time::new(1, 50), 0.),
        ],
    );
    p.curves[0].points[0].bend = -0.5;
    p.curves[0].points[2].bend = 0.5;
    p.validate().unwrap();
    for size in [31, 128, 511] {
        let mut player = crate::render::Player::new(plan(&p));
        player.play();
        let mut out = vec![[0.; 2]; 1921];
        for block in out.chunks_mut(size) {
            crate::live_tests::no_heap(|| player.render(block, &mut ()).unwrap());
        }
        for (frame, x) in out.iter().enumerate() {
            let time = Time::new(frame as i64, 96000);
            let expected = p.value(t, time).unwrap();
            assert!(
                (x[0] - amplitude(expected)).abs() < 1e-6,
                "{frame}: {}",
                x[0]
            );
        }
        for (frame, db) in [(0, 0.), (480, -3.), (960, -30.), (1440, -9.), (1920, 0.)] {
            player.seek(Time::new(frame, 96000));
            player.render(&mut out[..size], &mut ()).unwrap();
            assert!((out[0][0] - amplitude(db)).abs() < 1e-6);
        }
    }
}

#[test]
fn bend_segment_timing_readout_matches_the_render_lane_and_override() {
    let (mut p, _, inst) = reference();
    let t = Target::Node(inst, Param::Release);
    node_mut(&mut p, inst).sync.remove(&Param::Release);
    let initial = p.base(t).unwrap();
    automation(&mut p, t, &[(Time::ZERO, initial), (Time::ONE, 100.)]);
    p.curves[0].points[0].bend = 1.;
    let cursor = Time::new(1, 2);
    for o in [None, Some(300.)] {
        p.curves[0].override_value = o;
        p.validate().unwrap();
        let expected = o.unwrap_or(initial + (100. - initial) * 0.9);
        let params =
            Parameters::node(&p, p.node(inst).unwrap(), Clock::new(&p, 48_000).unwrap()).unwrap();
        for v in [
            crate::control_value_at(&p, t, cursor, None).unwrap(),
            crate::control_value_at(&p, t, cursor, Some(48_000)).unwrap(),
            params.at(Param::Release, 48_000),
        ] {
            assert!((v - expected).abs() < 1e-9, "{v} vs {expected}");
        }
    }
}

#[test]
fn bend_segment_pan_readout_uses_exact_rounded_frames_during_playback() {
    let (mut p, _, inst) = reference();
    p.bpm = 124.;
    let t = Target::Node(inst, Param::Pan);
    automation(&mut p, t, &[(Time::new(7, 8), -100.), (Time::ONE, 100.)]);
    p.curves[0].points[0].bend = 1.;
    p.validate().unwrap();
    let clock = Clock::new(&p, 48000).unwrap();
    let params = Parameters::node(&p, p.node(inst).unwrap(), clock).unwrap();
    for frame in [81289, 81290, 81291, 90001, 92902, 92903] {
        let tm = Time::new((clock.bars(frame) * 1e9).round() as i64, 1_000_000_000);
        let value = crate::control_value_at(&p, t, tm, Some(48000));
        assert_eq!(value, Some(params.at(Param::Pan, frame)));
        assert_eq!(
            crate::control_value_at(&p, t, tm, None),
            p.control_value(t, tm)
        );
    }
}

#[test]
fn bend_segment_frame_on_a_linear_successor_reads_the_exact_endpoint() {
    for jump in [false, true] {
        let (mut p, _, _) = reference();
        p.bpm = 240.;
        let fx = Node::new(NodeKind::Effect(Effect::Eq), "Shelf", 0., 0.);
        let t = Target::Node(fx.id, Param::ShelfFrequency);
        p.nodes.push(fx);
        let point = Time::new(1, 8);
        let mut values = vec![
            (Time::ZERO, 10_000.),
            (point, 20.),
            (Time::new(1, 4), 10_000.),
        ];
        if jump {
            values.insert(1, (point, 500.));
        }
        automation(&mut p, t, &values);
        p.curves[0].points[0].bend = 1.;
        p.validate().unwrap();
        let tm = Time::new(125011338, 1000000000);
        let clock = Clock::new(&p, 44100).unwrap();
        assert_eq!(clock.at(tm).unwrap(), 5513);
        let params = Parameters::node(&p, p.nodes.last().unwrap(), clock).unwrap();
        let actual = params.at(Param::ShelfFrequency, 5513);
        assert_eq!(actual, 20.);
        assert_eq!(
            crate::control_value_at(&p, t, tm, Some(44100)),
            Some(actual)
        );
        assert_eq!(
            crate::control_value_at(&p, t, tm, None),
            p.control_value(t, tm)
        );
    }
}

#[test]
fn bend_segment_scheduled_midi_uses_the_same_velocity_as_audition_at_a_fractional_frame() {
    let (mut p, osc, _) = reference();
    p.bpm = 240.;
    p.patterns[0].notes[0].start = Time::new(1, 16);
    let t = Target::Node(osc, Param::VelocityScale);
    automation(&mut p, t, &[(Time::ZERO, 5.), (Time::new(1, 8), 120.)]);
    p.curves[0].points[0].bend = 0.5;
    p.validate().unwrap();
    let clock = Clock::new(&p, 44100).unwrap();
    let params = Parameters::node(&p, p.node(osc).unwrap(), clock).unwrap();
    let preview = crate::schedule::scale_velocity(100, params.at(Param::VelocityScale, 2756));
    assert_eq!(preview, 85);
    let mut player = crate::render::Player::new(plan_at_rate(&p, 44100));
    player.play();
    player.render(&mut [[0.; 2]; 2757], &mut ()).unwrap();
    assert_eq!(player.midi().snapshot()[&osc][0].velocity, preview);
}

#[test]
fn bend_segment_elsewhere_does_not_move_a_velocity_jump_across_an_earlier_attack() {
    let (mut p, osc, _) = reference();
    p.bpm = 240.;
    p.patterns[0].notes[0].start = Time::new(1, 4);
    let t = Target::Node(osc, Param::VelocityScale);
    let at = Time::new(48001, 192000);
    automation(
        &mut p,
        t,
        &[
            (Time::ZERO, 20.),
            (at, 20.),
            (at, 120.),
            (Time::new(1, 2), 120.),
            (Time::new(3, 4), 30.),
        ],
    );
    for (bend, hidden) in [(0., 0.), (0.7, 0.), (0., 0.7)] {
        p.curves[0].points[0].bend = hidden;
        p.curves[0].points[3].bend = bend;
        p.validate().unwrap();
        let mut player = crate::render::Player::new(plan_at_rate(&p, 48000));
        player.play();
        let mut output = vec![[0.; 2]; 12001];
        for chunk in output.chunks_mut(128) {
            player.render(chunk, &mut ()).unwrap();
        }
        assert_eq!(
            player.midi().snapshot()[&osc][0].velocity,
            20,
            "later bend {bend}, hidden bend {hidden}"
        );
    }
}

#[test]
fn bend_segment_velocity_readout_uses_the_musical_side_of_a_jump_on_a_flat_attack() {
    let (mut p, osc, _) = reference();
    p.bpm = 240.;
    let t = Target::Node(osc, Param::VelocityScale);
    let at = Time::new(48001, 192000);
    automation(&mut p, t, &[(Time::ZERO, 20.), (at, 20.), (at, 120.)]);
    for bend in [0., 0.7] {
        p.curves[0].points[0].bend = bend;
        p.validate().unwrap();
        assert_eq!(
            crate::control_value_at(&p, t, Time::new(1, 4), Some(48000)),
            Some(20.)
        );
        assert_eq!(crate::control_value_at(&p, t, at, Some(48000)), Some(120.));
    }
}

mod arpeggiator;
mod midi_expression;
mod midi_splitter;

#[test]
fn automation_passage_live_duplicate_keeps_the_bend_and_the_drop_on_the_same_relative_samples() {
    let (mut p, _, _) = reference();
    let target = Target::Node(p.master().id, Param::Volume);
    let step = Time::new(1, 32);
    automation(
        &mut p,
        target,
        &[
            (Time::ZERO, 0.),
            (step, -12.),
            (step, -24.),
            (Time::new(1, 16), -6.),
        ],
    );
    p.curves[0].points[0].bend = -0.9;
    p.curves[0].points[2].bend = 0.25;
    let clip = p.curves[0]
        .copy_passage(Time::ZERO, Time::new(1, 16))
        .unwrap();
    let mut s = Session::new(p).unwrap();
    s.execute(Command::PastePassage(target, Time::new(1, 16), clip))
        .unwrap();
    for size in [63, 256, 1024] {
        let mut player = crate::render::Player::new(plan(s.project()));
        player.play();
        let mut out = vec![[0.; 2]; 12001];
        for block in out.chunks_mut(size) {
            crate::live_tests::no_heap(|| player.render(block, &mut ()).unwrap());
        }
        assert!(out[2999][0] > out[3000][0] * 3.);
        assert!((out[3000][0] - amplitude(-24.)).abs() < 1e-6);
        assert!(out[..6000] == out[6000..12000]);
        assert!((out[12000][0] - amplitude(-6.)).abs() < 1e-6);
    }
}

#[test]
fn automation_passage_clipping_preserves_untouched_fractional_frames_on_both_sides() {
    for bend in [0., 1., -0.8] {
        let (mut p, _, _) = reference();
        let target = Target::Node(p.master().id, Param::Volume);
        let t = |n| Time::new(n, 192000);
        automation(
            &mut p,
            target,
            &[
                (t(191996), -30.),
                (t(192001), 6.),
                (t(192195), -12.),
                (t(192202), -3.),
            ],
        );
        p.curves[0].points[0].bend = bend;
        p.curves[0].points[2].bend = bend;
        let old = p.clone();
        let span = p.curves[0].copy_passage(Time::ZERO, t(196)).unwrap();
        let mut s = Session::new(p).unwrap();
        s.execute(Command::PastePassage(target, Time::ONE, span))
            .unwrap();
        let data = serde_json::to_vec(s.project()).unwrap();
        let new: Project = serde_json::from_slice(&data).unwrap();
        new.validate().unwrap();
        for rate in [44100, 48000] {
            let clock = Clock::new(&old, rate).unwrap();
            let original = Parameters::node(&old, old.master(), clock).unwrap();
            let pasted = Parameters::node(&new, new.master(), clock).unwrap();
            let left = clock.at(Time::ONE).unwrap();
            let right = clock.at(t(192196)).unwrap();
            for frame in (left - 4..left).chain(right..right + 5) {
                let expected = original.at(Param::Volume, frame);
                assert_eq!(
                    pasted.at(Param::Volume, frame),
                    expected,
                    "rate {rate} frame {frame} bend {bend}"
                );
                let tick = Time::new((clock.bars(frame) * 1e9).round() as i64, 1_000_000_000);
                assert_eq!(
                    crate::control_value_at(&new, target, tick, Some(rate)),
                    Some(expected)
                );
            }
        }
        assert!(s.undo());
        assert_eq!(s.project(), &old);
    }
}

#[test]
fn automation_passage_four_bar_duplicate_renders_both_transitions_after_reopen() {
    let (mut p, osc, _) = reference();
    p.length = Time::bars(8);
    p.loop_range.end = p.length;
    for bar in 2..8 {
        p.placements
            .push(Placement::new(osc, &p.patterns[0], Time::bars(bar)));
    }
    let target = Target::Node(p.master().id, Param::Volume);
    let step = Time::new(1, 8);
    let four = Time::bars(4);
    automation(
        &mut p,
        target,
        &[(Time::ZERO, 0.), (step, -12.), (step, -24.), (four, -6.)],
    );
    p.curves[0].points[0].bend = -0.9;
    p.curves[0].points[2].bend = 0.25;
    let clip = p.curves[0].copy_passage(Time::ZERO, four).unwrap();
    let mut s = Session::new(p).unwrap();
    s.execute(Command::PastePassage(target, four, clip))
        .unwrap();
    let reopened: Project =
        serde_json::from_slice(&serde_json::to_vec(s.project()).unwrap()).unwrap();
    reopened.validate().unwrap();
    for size in [63, 256, 1024] {
        let mut player = crate::render::Player::new(plan(&reopened));
        player.play();
        let mut out = vec![[0.; 2]; 768000];
        for block in out.chunks_mut(size) {
            crate::live_tests::no_heap(|| player.render(block, &mut ()).unwrap());
        }
        assert!(out[11999][0] > out[12000][0] * 3.);
        assert!((out[12000][0] - amplitude(-24.)).abs() < 1e-6);
        assert!(out[..384000] == out[384000..]);
    }
}

#[test]
fn automation_write_live_render_releases_on_the_same_sample_for_every_buffer_size() {
    let (p, _, _) = reference();
    let t = Target::Node(p.master().id, Param::Volume);
    let stamp = |frame| crate::CaptureStamp {
        frame,
        elapsed: frame,
        run: 10,
        rate: 48000,
    };
    let mut take = crate::AutomationTake::begin(&p, t, stamp(123), -6.).unwrap();
    take.push(stamp(379), -18.).unwrap();
    let mut s = Session::new(p).unwrap();
    s.execute(take.finish(stamp(701)).unwrap()).unwrap();
    for block in [1, 63, 256, 1024] {
        let mut player = crate::render::Player::new(plan(s.project()));
        player.play();
        let mut data = [[0.; 2]; 1000];
        for part in data.chunks_mut(block) {
            crate::live_tests::no_heap(|| player.render(part, &mut ()).unwrap());
        }
        for (frame, sample) in data.iter().enumerate() {
            let gain = match frame {
                123..379 => -6. - 12. * (frame - 123) as f64 / 256.,
                379..701 => -18.,
                _ => 0.,
            };
            assert!(
                (sample[0] - amplitude(gain)).abs() < 1e-6,
                "{frame}: {sample:?} vs {gain}"
            );
        }
    }
}

mod compressor;
mod gate;

mod vocoder;
