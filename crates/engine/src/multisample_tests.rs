//! Marked native PCM through the real MIDI graph, mixer and device-independent renderer.
use crate::{
    AudioStatus, Offline, PatchPaths, asset_digest,
    fixtures::{automation, node_mut},
    live::{Action, Controller, Edit},
    live_tests::no_heap,
    render::{Plan, Player},
};
use diva_domain::*;
use std::fs;
use tempfile::{TempDir, tempdir};

const RATE: u32 = 48_000;
const LEVEL: f32 = 1. / 128.;
fn at(frame: i64) -> Time {
    Time::new(frame, 96_000)
}

struct Kit {
    dir: TempDir,
    p: Project,
    paths: PatchPaths,
    sampler: Id,
    osc: Id,
}
impl Kit {
    fn new() -> Self {
        let mut p = Project::new("Split");
        p.bpm = 120.;
        let src = Node::new(NodeKind::Oscillator, "Piano", 0., 0.);
        let mut inst = Node::sampler("Layers", 0., 0.);
        inst.sync.clear();
        inst.controls.insert(Param::Attack, 0.);
        inst.controls.insert(Param::Release, 0.);
        let (osc, sampler) = (src.id, inst.id);
        let pattern = Pattern::new("Keys", Time::ONE);
        p.placements.push(Placement::new(osc, &pattern, Time::ZERO));
        p.patterns.push(pattern);
        p.connections.extend([
            Connection::new(&src, Port::Out, &inst, 0),
            Connection::new(&inst, Port::Out, p.master(), 0),
        ]);
        p.nodes.extend([src, inst]);
        Self {
            dir: tempdir().unwrap(),
            p,
            paths: PatchPaths::new(),
            sampler,
            osc,
        }
    }
    fn layers(&mut self) -> &mut Vec<SampleLayer> {
        &mut node_mut(&mut self.p, self.sampler)
            .sampler
            .as_mut()
            .unwrap()
            .layers
    }
    fn add(&mut self, scale: i16, rate: u32, keys: [u8; 2], velocity: [u8; 2], root: u8) -> Id {
        self.add_frames(scale, rate, 16, keys, velocity, root)
    }
    fn add_frames(
        &mut self,
        scale: i16,
        rate: u32,
        frames: u32,
        keys: [u8; 2],
        velocity: [u8; 2],
        root: u8,
    ) -> Id {
        let id = Id::new();
        let path = self.dir.path().join(format!("{id}.wav"));
        let size = frames * 4;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 4).to_le_bytes());
        wav.extend(b"\x04\0\x10\0data");
        wav.extend(size.to_le_bytes());
        for i in 0..frames {
            let v = scale * ((i % 16 + 1) as i16) * 256;
            wav.extend(v.to_le_bytes());
            wav.extend((-v).to_le_bytes());
        }
        fs::write(&path, wav).unwrap();
        let (bytes, checksum) = asset_digest(&path).unwrap();
        self.p.assets.push(Asset {
            id,
            kind: AssetKind::Recording,
            path: format!("Assets/{id}/voice.wav"),
            bytes,
            checksum,
            patches: vec![],
        });
        self.paths.insert(id, path);
        let mut l = SampleLayer::new(id, u64::from(frames));
        l.root = root;
        l.keys = keys;
        l.velocity = velocity;
        let layer = l.id;
        self.layers().push(l);
        layer
    }
    fn single(&mut self) -> Id {
        self.add(1, RATE, [0, 127], [1, 127], 60)
    }
    fn note(&mut self, pitch: u8, vel: u8, start: i64, len: i64) {
        self.p.patterns[0]
            .notes
            .push(Note::new(pitch, at(start), at(len), vel));
    }
    fn player(&self) -> Player {
        self.p.validate().unwrap();
        let mut player = Player::new(Plan::new(&self.p, &self.paths, RATE, None).unwrap());
        player.play();
        player
    }
    fn render(&self, len: usize) -> Vec<[f32; 2]> {
        let mut frames = vec![[f32::NAN; 2]; len];
        let mut player = self.player();
        no_heap(|| {
            for out in frames.chunks_mut(7) {
                player.render(out, &mut ()).unwrap();
            }
        });
        frames
    }
}

fn check(frame: [f32; 2], expected: f32) {
    let v = expected * LEVEL;
    assert!(
        (frame[0] - v).abs() < 1e-6 && (frame[1] + v).abs() < 1e-6,
        "got {frame:?}, expected [{v}, {}]",
        -v
    );
}

#[test]
fn multisample_splits_at_key_60_and_velocity_64_with_exact_note_ends() {
    let mut kit = Kit::new();
    for (i, (key, vel)) in [(59, 63), (59, 64), (60, 63), (60, 64)]
        .into_iter()
        .enumerate()
    {
        kit.add(
            i as i16 + 1,
            RATE,
            if key == 59 { [0, 59] } else { [60, 127] },
            if vel == 63 { [1, 63] } else { [64, 127] },
            key,
        );
        kit.note(key, vel, 8 * i as i64, 4);
    }
    let frames = kit.render(32);
    for (i, chunk) in frames.chunks(8).enumerate() {
        let scale = (i + 1) as f32 * if i % 2 == 0 { 63. } else { 64. } / 127.;
        for (frame, x) in chunk.iter().enumerate() {
            check(
                *x,
                if frame < 4 {
                    (frame + 1) as f32 * scale
                } else {
                    0.
                },
            );
        }
    }
}

#[test]
fn multisample_uses_the_midi_splitters_pitch_filter_for_playback_and_oscillator_audition() {
    let mut kit = Kit::new();
    kit.add(1, RATE, [0, 127], [1, 63], 60);
    kit.add(2, RATE, [0, 127], [64, 127], 60);
    let mut splitter = Node::new(NodeKind::Splitter, "Pitch groups", 0., 0.);
    let group = MidiGroup::new("Middle C", vec![PitchRange::one(60)]);
    let port = Port::MidiGroup(group.id);
    splitter.midi_split = MidiSplit {
        enabled: true,
        groups: vec![group],
    };
    kit.p.connections[0] = Connection::new(kit.p.node(kit.osc).unwrap(), Port::Out, &splitter, 0);
    kit.p.connections.push(Connection::new(
        &splitter,
        port,
        kit.p.node(kit.sampler).unwrap(),
        0,
    ));
    kit.p.nodes.push(splitter);
    kit.note(59, 127, 0, 4);
    kit.note(60, 63, 4, 4);
    kit.note(60, 64, 8, 4);
    let frames = kit.render(16);
    assert_eq!(frames[..4], [[0.; 2]; 4]);
    check(frames[4], 63. / 127.);
    check(frames[8], 2. * 64. / 127.);
    assert_eq!(frames[12..], [[0.; 2]; 4]);

    let mut player = Player::new(Plan::new(&kit.p, &kit.paths, RATE, None).unwrap());
    for (source, pitch, velocity, expected) in [
        (kit.osc, 59, 127, 0.),
        (kit.osc, 60, 63, 63. / 127.),
        (kit.osc, 60, 64, 2. * 64. / 127.),
        (kit.sampler, 59, 127, 2.),
    ] {
        let mut frame = [[0.; 2]; 1];
        no_heap(|| {
            player.audition(source, pitch, velocity);
            player.render(&mut frame, &mut ()).unwrap();
        });
        check(frame[0], expected);
    }
}

#[test]
fn multisample_transposes_from_root_interpolates_native_rate_and_obeys_region_end() {
    let mut kit = Kit::new();
    kit.add(1, 24_000, [0, 127], [1, 127], 60);
    kit.layers()[0].start = 2;
    kit.layers()[0].end = 5;
    for (i, key) in [60, 72, 84].into_iter().enumerate() {
        kit.note(key, 127, i as i64 * 8, 8);
    }
    let frames = kit.render(24);
    for (got, expected) in frames.into_iter().zip([
        3., 3.5, 4., 4.5, 5., 5., 0., 0., 3., 4., 5., 0., 0., 0., 0., 0., 3., 5., 0., 0., 0., 0.,
        0., 0.,
    ]) {
        check(got, expected);
    }
}

#[test]
fn multisample_chords_overlap_adjacent_retriggers_gaps_and_undoable_control_values() {
    let mut kit = Kit::new();
    let first = kit.add(1, RATE, [60, 60], [1, 127], 60);
    kit.add(2, RATE, [60, 61], [1, 127], 61);
    kit.note(60, 127, 0, 4);
    kit.note(60, 127, 4, 4);
    kit.note(61, 127, 0, 2);
    kit.note(90, 127, 8, 2);
    automation(
        &mut kit.p,
        Target::Layer(kit.sampler, first, Param::Tune),
        &[(at(0), 0.), (at(4), 1200.)],
    );
    automation(
        &mut kit.p,
        Target::Layer(kit.sampler, first, Param::LayerGain),
        &[(at(0), 0.), (at(4), -6.)],
    );
    let frames = kit.render(12);
    let step = 2_f32.powf(-1. / 12.);
    check(frames[0], 5.);
    check(frames[1], 2. + 2. * (1. + step) + 4.);
    check(frames[2], 3. + 2. * (1. + 2. * step));
    check(frames[5], 3. * 10_f32.powf(-6. / 20.) + 2. * (1. + step));
    assert_eq!(frames[8..], [[0.; 2]; 4]);
}

#[test]
fn multisample_forward_loop_seam_crossfade_and_large_steps_stay_inside_the_region() {
    let mut kit = Kit::new();
    kit.single();
    kit.layers()[0].loop_range = Some(SampleLoop {
        start: 1,
        end: 7,
        crossfade: 2,
    });
    kit.note(60, 127, 0, 12);
    kit.note(96, 127, 12, 4);
    let frames = kit.render(18);
    for (got, expected) in frames.into_iter().zip([
        1.,
        2.,
        3.,
        4.,
        5.,
        14. / 3.,
        13. / 3.,
        4.,
        5.,
        14. / 3.,
        13. / 3.,
        4.,
        1.,
        5.,
        5.,
        5.,
        0.,
        0.,
    ]) {
        check(got, expected);
    }
    // The overlap uses both tails even for a one-frame crossfade.
    kit.layers()[0].loop_range = Some(SampleLoop {
        start: 1,
        end: 5,
        crossfade: 1,
    });
    for (got, expected) in kit.render(7).into_iter().zip([1., 2., 3., 4., 3.5, 3., 4.]) {
        check(got, expected);
    }
    kit.layers()[0].loop_range = Some(SampleLoop {
        start: 1,
        end: 3,
        crossfade: 0,
    });
    for (got, expected) in kit.render(7).into_iter().zip([1., 2., 3., 2., 3., 2., 3.]) {
        check(got, expected);
    }
}

#[test]
fn multisample_adsr_releases_from_current_amplitude_and_stop_clears_the_voice() {
    let mut kit = Kit::new();
    kit.single();
    let node = node_mut(&mut kit.p, kit.sampler);
    node.controls.insert(Param::Attack, 4. / 48.);
    node.controls.insert(Param::Release, 4. / 48.);
    let layer = &mut kit.layers()[0];
    layer.loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    layer.sync.remove(&Param::AmpDecay);
    layer.controls.insert(Param::AmpDecay, 4. / 48.);
    layer.controls.insert(Param::Sustain, 50.);
    kit.note(60, 127, 0, 10);
    kit.note(60, 127, 16, 2);
    let frames = kit.render(24);
    let levels = [
        0., 0.25, 0.5, 0.75, 1., 0.875, 0.75, 0.625, 0.5, 0.5, 0.5, 0.375, 0.25, 0.125, 0., 0., 0.,
        0.25, 0.5, 0.375, 0.25, 0.125, 0., 0.,
    ];
    for (got, amp) in frames.into_iter().zip(levels) {
        check(got, amp);
    }
    let mut player = kit.player();
    let mut out = [[0.; 2]; 8];
    player.render(&mut out, &mut ()).unwrap();
    player.stop();
    no_heap(|| player.render(&mut out, &mut ()).unwrap());
    assert_eq!(out, [[0.; 2]; 8]);
}

#[test]
fn multisample_preparation_verifies_sources_and_rejects_out_of_file_regions() {
    let mut kit = Kit::new();
    kit.single();
    let id = kit.layers()[0].recording;
    assert!(Plan::new(&kit.p, &PatchPaths::new(), RATE, None).is_err());
    kit.layers()[0].end = 17;
    assert!(Plan::new(&kit.p, &kit.paths, RATE, None).is_err());
    kit.layers()[0].end = 16;
    kit.p.assets[0].checksum = "0".repeat(64);
    assert!(Plan::new(&kit.p, &kit.paths, RATE, None).is_err());
    assert!(kit.paths.contains_key(&id));
}

#[test]
fn multisample_live_and_export_share_timing_and_prepared_data_outlives_the_file() {
    let mut kit = Kit::new();
    kit.single();
    kit.note(60, 127, 0, 16);
    kit.note(60, 127, 34, 32);
    let mut offline = Offline::new(&kit.p, &kit.paths, RATE, at(0), at(128), 0.).unwrap();
    let mut expected = [[0.; 2]; 128];
    offline.read(&mut expected).unwrap();
    let (mut control, mut callback) = Controller::channel(RATE).unwrap();
    assert_eq!(control.update(&kit.p, &kit.paths).unwrap(), Edit::Plan);
    fs::remove_file(kit.paths.values().next().unwrap()).unwrap();
    control.action(Action::Play);
    let mut out = [[0.; 2]; 128];
    no_heap(|| callback.render(&mut out));
    assert_eq!(out, expected);
    check(out[0], 1.);
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    assert!(status.playing);
    assert!(control.update(&kit.p, &kit.paths).is_err());
}

#[test]
fn multisample_voice_pool_is_bounded_and_reset_works_without_heap_traffic() {
    let mut kit = Kit::new();
    kit.single();
    kit.layers()[0].loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    for _ in 1..64 {
        let mut copy = kit.layers()[0].clone();
        copy.id = Id::new();
        kit.layers().push(copy);
    }
    kit.note(60, 127, 0, 20);
    kit.note(64, 64, 5, 50);
    let (mut control, mut callback) = Controller::channel(RATE).unwrap();
    control.update(&kit.p, &kit.paths).unwrap();
    control.action(Action::Play);
    let mut out = [[0.; 2]; 32];
    no_heap(|| callback.render(&mut out));
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    assert_eq!(status.voices[&kit.sampler], 64);
    check(out[4], 64.);
    check(out[5], 64. * 64. / 127.);
    check(out[20], 64. * 64. / 127.);
    control.action(Action::Stop);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert_eq!(status.voices[&kit.sampler], 0);
    assert_eq!(out, [[0.; 2]; 32]);
}

#[test]
fn multisample_live_controls_preserve_current_voices_and_rebinding_changes_the_plan() {
    let mut kit = Kit::new();
    kit.single();
    kit.layers()[0].loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    kit.note(60, 127, 0, 16);
    kit.note(60, 127, 16, 16);
    let (mut control, mut callback) = Controller::channel(RATE).unwrap();
    control.update(&kit.p, &kit.paths).unwrap();
    control.action(Action::Play);
    let mut out = [[0.; 2]; 8];
    no_heap(|| callback.render(&mut out));
    kit.layers()[0].controls.insert(Param::LayerGain, -6.);
    assert_eq!(control.update(&kit.p, &kit.paths).unwrap(), Edit::Score);
    no_heap(|| callback.render(&mut out));
    check(out[0], 1.);
    no_heap(|| callback.render(&mut out));
    check(out[0], 10_f32.powf(-6. / 20.));
    kit.layers()[0].keys = [61, 127];
    assert_eq!(control.update(&kit.p, &kit.paths).unwrap(), Edit::Plan);
    control.action(Action::PlayFrom(Time::ZERO));
    no_heap(|| callback.render(&mut out));
    assert_eq!(out, [[0.; 2]; 8]);
    kit.layers()[0].keys = [0, 127];
    kit.layers()[0].end = 17;
    assert!(control.update(&kit.p, &kit.paths).is_err());
    no_heap(|| callback.render(&mut out));
    assert_eq!(out, [[0.; 2]; 8]);
}

#[test]
fn multisample_audition_routes_through_the_sampler_or_oscillator_with_velocity_and_mute() {
    let mut kit = Kit::new();
    kit.add(1, RATE, [60, 61], [1, 63], 60);
    kit.add(2, RATE, [60, 61], [64, 127], 60);
    let mut player = kit.player();
    player.stop();
    let mut out = [[0.; 2]; 4];
    for (source, v, expected) in [(kit.osc, 63, 63. / 127.), (kit.sampler, 64, 128. / 127.)] {
        no_heap(|| {
            player.audition(source, 60, v);
            player.render(&mut out, &mut ()).unwrap();
        });
        check(out[0], expected);
        player.release();
        player.render(&mut out, &mut ()).unwrap();
        assert_eq!(out, [[0.; 2]; 4]);
    }
    node_mut(&mut kit.p, kit.sampler)
        .controls
        .insert(Param::Mute, 1.);
    let mut muted = kit.player();
    muted.audition(kit.sampler, 60, 127);
    muted.render(&mut out, &mut ()).unwrap();
    assert_eq!(out, [[0.; 2]; 4]);
}

#[test]
fn multisample_reports_matching_layer_ids_including_short_hits_and_auditions() {
    let mut kit = Kit::new();
    let soft = kit.add(1, RATE, [50, 70], [1, 63], 60);
    let hard = kit.add(2, RATE, [50, 70], [64, 127], 60);
    let extra = kit.add(1, RATE, [60, 60], [1, 127], 60);
    kit.note(60, 63, 0, 1);
    kit.layers()[1].loop_range = Some(SampleLoop {
        start: 0,
        end: 10,
        crossfade: 0,
    });
    let (mut control, mut callback) = Controller::channel(RATE).unwrap();
    control.update(&kit.p, &kit.paths).unwrap();
    let mut status = AudioStatus::default();
    let mut out = [[0.; 2]; 128];
    control.action(Action::Play);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert_eq!(status.voices[&kit.sampler], 0);
    assert_eq!(status.triggered_layers, [soft, extra].into());
    for _ in 0..50 {
        no_heap(|| callback.render(&mut out));
    }
    control.poll(&mut status);
    assert!(status.triggered_layers.is_empty());
    control.action(Action::Stop);
    control.action(Action::Audition(kit.sampler, 60, 64));
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert_eq!(status.triggered_layers, [hard, extra].into());
    for _ in 0..50 {
        no_heap(|| callback.render(&mut out));
    }
    control.poll(&mut status);
    assert_eq!(status.triggered_layers, [hard].into());
    control.action(Action::Release);
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.triggered_layers.is_empty());
    control.action(Action::Audition(kit.osc, 49, 100));
    no_heap(|| callback.render(&mut out));
    control.poll(&mut status);
    assert!(status.triggered_layers.is_empty());
}

#[test]
fn multisample_direct_and_oscillator_previews_in_gaps_leave_master_measurements_running() {
    let mut kit = Kit::new();
    kit.add(1, RATE, [50, 70], [64, 127], 60);
    kit.note(60, 100, 0, 1000);
    for source in [kit.sampler, kit.osc] {
        for (pitch, velocity, held) in [(49, 100, false), (62, 63, false), (62, 64, true)] {
            let mut player = kit.player();
            player.render(&mut [[0.; 2]; 4], &mut ()).unwrap();
            no_heap(|| player.audition(source, pitch, velocity));
            assert_eq!(
                player.programme_held, held,
                "source {source}, pitch {pitch}, velocity {velocity}"
            );
        }
    }
}

#[test]
fn multisample_exact_region_end_at_fractional_native_rates_including_offsets_and_octaves() {
    for (rate, pitch, start) in [
        (32_000, 60, 0),
        (32_000, 60, 7),
        (16_000, 72, 5),
        (64_000, 48, 2),
    ] {
        let mut kit = Kit::new();
        kit.add(1, rate, [0, 127], [1, 127], 60);
        let layer = &mut kit.layers()[0];
        layer.start = start;
        layer.end = start + 2;
        kit.note(pitch, 127, 0, 8);
        let frames = kit.render(8);
        check(frames[0], start as f32 + 1.);
        check(frames[1], start as f32 + 1. + 2. / 3.);
        check(frames[2], start as f32 + 2.);
        assert_eq!(
            frames[3..],
            [[0.; 2]; 5],
            "rate {rate} pitch {pitch} start {start}"
        );
        kit.layers()[0].loop_range = Some(SampleLoop {
            start,
            end: start + 2,
            crossfade: 0,
        });
        let wrapped = kit.render(8);
        assert_eq!(wrapped[..3], wrapped[3..6]);
        check(wrapped[2], start as f32 + 1. + 2. / 3.);
    }
}

#[test]
fn multisample_one_second_at_44100_ends_after_exactly_48000_frames() {
    let mut kit = Kit::new();
    kit.add_frames(1, 44_100, 44_100, [0, 127], [1, 127], 60);
    kit.note(60, 127, 0, 48_008);
    let frames = kit.render(48_008);
    assert!(frames[47_999][0] > 0.);
    assert_eq!(frames[48_000..], [[0.; 2]; 8]);
}

fn decaying_layer() -> (Kit, Target) {
    let mut kit = Kit::new();
    let id = kit.single();
    let target = Target::Layer(kit.sampler, id, Param::AmpDecay);
    let layer = &mut kit.layers()[0];
    layer.controls.insert(Param::Sustain, 0.);
    layer.loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    kit.note(60, 127, 0, 6_000);
    kit.note(60, 127, 6_000, 6_000);
    (kit, target)
}

#[test]
fn multisample_live_decay_sync_only_edit_keeps_the_held_voice_and_updates_the_next_note() {
    let (kit, decay) = decaying_layer();
    let (mut control, mut callback) = Controller::channel(RATE).unwrap();
    control.update(&kit.p, &kit.paths).unwrap();
    control.action(Action::Play);
    let mut frames = vec![[0.; 2]; 7_000];
    no_heap(|| callback.render(&mut frames[..128]));
    let mut session = Session::new(kit.p).unwrap();
    session
        .execute(Command::SetDivision(
            decay,
            Division::try_from([1, 128]).unwrap(),
        ))
        .unwrap();
    assert_eq!(
        control.update(session.project(), &kit.paths).unwrap(),
        Edit::Score
    );
    for block in frames[128..].chunks_mut(128) {
        no_heap(|| callback.render(block));
    }
    // The original 3/64 lasts 4,500 frames. The new 1/128 lasts 750.
    check(frames[2_250], 0.5);
    check(frames[4_500], 0.);
    check(frames[6_000], 1.);
    check(frames[6_375], 0.5);
    check(frames[6_750], 0.);
    let mut status = AudioStatus::default();
    control.poll(&mut status);
    assert!(status.playing);
}

#[test]
fn multisample_decay_automation_resolves_steps_on_attack_and_free_ms_ignore_tempo() {
    let (mut kit, decay) = decaying_layer();
    let mut session = Session::new(kit.p).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::AddCurve(decay),
            Command::SetPoint(decay, at(6_000), 1. / 128.),
        ]))
        .unwrap();
    kit.p = session.project().clone();
    assert_eq!(
        crate::control_value_at(&kit.p, decay, at(5_999), Some(RATE)),
        Some(3. / 64.)
    );
    assert_eq!(
        crate::control_value_at(&kit.p, decay, at(6_000), Some(RATE)),
        Some(1. / 128.)
    );
    let frames = kit.render(7_000);
    check(frames[2_250], 0.5);
    check(frames[6_375], 0.5);
    session.execute(Command::SetTempo(60.)).unwrap();
    kit.p = session.project().clone();
    let slower = kit.render(14_000);
    check(slower[4_500], 0.5);
    check(slower[12_750], 0.5);
    session.execute(Command::SetValue(decay, 3.125)).unwrap();
    for tempo in [60., 120.] {
        kit.p = session.project().clone();
        kit.p.bpm = tempo;
        let free = kit.render(151);
        check(free[75], 0.5);
        check(free[150], 0.);
    }
}

fn repeated_sampler_chord(layers: usize, loop_frames: i64) -> Kit {
    let mut kit = Kit::new();
    kit.single();
    let mut zone = kit.layers()[0].clone();
    for _ in 1..layers {
        zone.id = Id::new();
        kit.layers().push(zone.clone());
    }
    for pitch in 60..68 {
        kit.note(pitch, 63, 0, 1000);
    }
    kit.p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: at(loop_frames),
    };
    kit
}

#[test]
fn multisample_short_loop_limits_repeated_layer_starts_and_preserves_a_running_plan() {
    for layers in [32, 64] {
        let mut kit = repeated_sampler_chord(layers, 16);
        let (mut control, mut callback) = Controller::channel(RATE).unwrap();
        control.update(&kit.p, &kit.paths).unwrap();
        control.action(Action::Play);
        let mut frames = [[0.; 2]; 128];
        no_heap(|| callback.render(&mut frames));
        kit.p.loop_range.end = at(1);
        assert!(
            matches!(
                crate::validate_schedule(&kit.p, RATE),
                Err(crate::EngineError::LoopOverload)
            ),
            "{layers} layers"
        );
        assert!(matches!(
            control.update(&kit.p, &kit.paths),
            Err(crate::EngineError::LoopOverload)
        ));
        no_heap(|| callback.render(&mut frames));
        assert!(frames.iter().flatten().any(|v| *v != 0.));
        let mut status = AudioStatus::default();
        control.poll(&mut status);
        assert!(status.playing);
        let mut offline = Offline::new(&kit.p, &kit.paths, RATE, at(0), at(128), 0.).unwrap();
        assert_eq!(offline.read(&mut frames).unwrap(), frames.len());
        kit.p.loop_range.enabled = false;
        crate::validate_schedule(&kit.p, RATE).unwrap();
    }
}

#[test]
fn multisample_short_loop_cost_uses_only_triggered_zones_in_the_live_path() {
    let mut kit = repeated_sampler_chord(64, 1);
    for layer in &mut kit.layers()[8..] {
        layer.velocity = [64, 127];
    }
    crate::validate_schedule(&kit.p, RATE).unwrap();
    node_mut(&mut kit.p, kit.osc)
        .controls
        .insert(Param::VelocityScale, 110.);
    assert!(matches!(
        crate::validate_schedule(&kit.p, RATE),
        Err(crate::EngineError::LoopOverload)
    ));
    for layer in &mut kit.layers()[8..] {
        layer.keys = [0, 59];
    }
    crate::validate_schedule(&kit.p, RATE).unwrap();
    for layer in kit.layers() {
        layer.keys = [0, 127];
    }
    kit.p.loop_range.start = at(1);
    kit.p.loop_range.end = at(2);
    crate::validate_schedule(&kit.p, RATE).unwrap();
    kit.p.loop_range.start = at(0);
    kit.p.loop_range.end = at(1);
    kit.p.connections.pop();
    crate::validate_schedule(&kit.p, RATE).unwrap();
}

#[test]
fn multisample_pending_hits_survive_slow_device_polls_once_and_clear_on_transport_changes() {
    let mut kit = Kit::new();
    let soft = kit.add(1, 8_000, [0, 127], [1, 63], 60);
    let loud = kit.add(2, 8_000, [0, 127], [64, 127], 60);
    let (mut control, mut callback) = Controller::channel(8_000).unwrap();
    control.update(&kit.p, &kit.paths).unwrap();
    let mut status = AudioStatus::default();
    let mut block = [[0.; 2]; 128];
    for (source, velocity) in [(kit.sampler, 63), (kit.osc, 64)] {
        control.action(Action::Audition(source, 60, velocity));
        for _ in 0..8 {
            no_heap(|| callback.render(&mut block));
        }
    }
    control.poll(&mut status);
    assert_eq!(status.voices[&kit.sampler], 0);
    assert_eq!(status.triggered_layers, [soft, loud].into());
    control.poll(&mut status);
    assert!(status.triggered_layers.is_empty());
    for boundary in [
        Action::Stop,
        Action::Pause,
        Action::Seek(Time::ONE),
        Action::PlayFrom(Time::ZERO),
    ] {
        control.action(Action::Audition(kit.sampler, 60, 63));
        no_heap(|| callback.render(&mut block));
        control.action(boundary);
        control.poll(&mut status);
        assert!(
            status.triggered_layers.is_empty(),
            "a queued reset must hide old activity"
        );
        control.action(Action::Audition(kit.sampler, 60, 64));
        no_heap(|| callback.render(&mut block));
        control.poll(&mut status);
        assert_eq!(
            status.triggered_layers,
            [loud].into(),
            "a new hit in the reset callback must survive"
        );
    }
}

#[test]
fn multisample_pending_song_hit_outlives_the_hold_but_does_not_repeat_or_cross_a_seek() {
    let mut kit = Kit::new();
    let hit = kit.single();
    kit.note(60, 127, 0, 4);
    let (mut control, mut callback) = Controller::channel(RATE).unwrap();
    control.update(&kit.p, &kit.paths).unwrap();
    let mut status = AudioStatus::default();
    let mut block = [[0.; 2]; 128];
    control.action(Action::Play);
    for _ in 0..60 {
        no_heap(|| callback.render(&mut block));
    }
    control.poll(&mut status);
    assert_eq!(status.triggered_layers, [hit].into());
    control.poll(&mut status);
    assert!(status.triggered_layers.is_empty());
    control.action(Action::PlayFrom(Time::ZERO));
    no_heap(|| callback.render(&mut block));
    control.action(Action::Seek(Time::ONE));
    no_heap(|| callback.render(&mut block));
    control.poll(&mut status);
    assert!(status.triggered_layers.is_empty());
}

fn half_frame_envelope() -> Kit {
    let mut kit = Kit::new();
    kit.p.bpm = 144.;
    kit.add(4, 44_100, [0, 127], [1, 127], 60);
    let eighth = Division::try_from([1, 8]).unwrap();
    let node = node_mut(&mut kit.p, kit.sampler);
    node.sync.insert(Param::Attack, eighth);
    node.sync.insert(Param::Release, eighth);
    let layer = &mut kit.layers()[0];
    layer.sync.insert(Param::AmpDecay, eighth);
    layer.loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    kit.p.patterns[0]
        .notes
        .push(Note::new(60, Time::ZERO, Time::new(1, 4), 127));
    kit
}

#[test]
fn multisample_attack_and_audition_round_half_frames_up_like_layer_decay() {
    let mut kit = half_frame_envelope();
    kit.layers()[0].controls.insert(Param::Sustain, 0.);
    for audition in [false, true] {
        let mut player = Player::new(Plan::new(&kit.p, &kit.paths, 44_100, None).unwrap());
        if audition {
            player.audition(kit.sampler, 60, 127);
        } else {
            player.play();
        }
        let mut frames = vec![[0.; 2]; 9_190];
        no_heap(|| player.render(&mut frames, &mut ()).unwrap());
        check(frames[9_187], 4. * (9_187. / 9_188.));
        check(frames[9_188], 4.);
        check(frames[9_189], 4. * (1. - 1. / 9_188.));
    }
}

#[test]
fn multisample_release_rounds_half_frames_up_like_layer_decay() {
    let kit = half_frame_envelope();
    let mut player = Player::new(Plan::new(&kit.p, &kit.paths, 44_100, None).unwrap());
    player.play();
    let mut frames = vec![[0.; 2]; 18_375 + 9_189];
    no_heap(|| player.render(&mut frames, &mut ()).unwrap());
    check(frames[18_375], 4.);
    check(frames[18_375 + 9_187], 4. * (1. - 9_187. / 9_188.));
    assert_eq!(frames[18_375 + 9_188], [0.; 2]);
}

#[test]
#[ignore = "manual release-mode callback calibration"]
fn measure_sampler_short_loop() {
    use std::time::Instant;
    for (period, counts) in [
        (1, &[1, 8, 12, 16, 24, 32, 64][..]),
        (2, &[16, 24, 32, 64][..]),
        (4, &[32, 64][..]),
        (8, &[64][..]),
        (16, &[64][..]),
    ] {
        for &count in counts {
            let kit = repeated_sampler_chord(count, period);
            let (mut control, mut callback) = Controller::channel(RATE).unwrap();
            if let Err(e) = control.update(&kit.p, &kit.paths) {
                println!("{period:02} frames {count:02} layers rejected {e}");
                continue;
            }
            control.action(Action::Play);
            let mut out = [[0.; 2]; 128];
            for _ in 0..3 {
                no_heap(|| callback.render(&mut out));
            }
            let mut timings = [0u128; 31];
            for t in &mut timings {
                let start = Instant::now();
                no_heap(|| callback.render(&mut out));
                *t = start.elapsed().as_micros();
                assert!(out[0][0] > 0.);
            }
            timings.sort();
            println!(
                "{period:02} frames {count:02} layers elapsed us p50 {} p95 {} max {}",
                timings[15], timings[29], timings[30]
            );
        }
    }
}

#[test]
fn multisample_voice_stealing_prefers_releases_then_the_oldest_held_voice() {
    let mut kit = Kit::new();
    kit.single();
    node_mut(&mut kit.p, kit.sampler)
        .controls
        .insert(Param::Release, 5. / 48.);
    let layer = &mut kit.layers()[0];
    layer.keys = [60, 60];
    layer.loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    for _ in 1..64 {
        let mut next = kit.layers()[0].clone();
        next.id = Id::new();
        kit.layers().push(next);
    }
    // A brighter layer makes the stolen voice identifiable in the output.
    let bright = kit.layers().last_mut().unwrap();
    bright.keys = [61, 63];
    bright
        .controls
        .insert(Param::LayerGain, 20. * 2_f64.log10());
    kit.note(60, 127, 0, 10);
    kit.note(61, 127, 1, 1);
    kit.note(62, 127, 3, 8);
    kit.note(63, 127, 4, 8);
    let output = kit.render(18);
    check(output[0], 63.);
    check(output[1], 65.);
    check(output[3], 65.); // 63 held plus a fresh attack. Pitch 61 has gone.
    check(output[4], 66.); // Both bright voices survive. One of the oldest 63 is gone.
    check(output[10], 66.);
    check(output[11], 62. * 0.8 + 4.);
    check(output[17], 0.);
}

#[test]
fn multisample_shared_pcm_keeps_each_instruments_region_voices_and_mix_independent() {
    let mut kit = Kit::new();
    kit.single();
    let first = node_mut(&mut kit.p, kit.sampler);
    first.controls.insert(Param::Volume, -6.);
    first.controls.insert(Param::Pan, -100.);
    let low = &mut first.sampler.as_mut().unwrap().layers[0];
    low.keys = [60, 60];
    low.loop_range = Some(SampleLoop {
        start: 0,
        end: 1,
        crossfade: 0,
    });
    let mut right = first.clone();
    right.id = Id::new();
    right.name = "Right".into();
    right.controls.insert(Param::Volume, -30.);
    right.controls.insert(Param::Pan, 100.);
    let high = &mut right.sampler.as_mut().unwrap().layers[0];
    high.id = Id::new();
    high.keys = [61, 61];
    high.start = 2;
    high.loop_range = Some(SampleLoop {
        start: 2,
        end: 3,
        crossfade: 0,
    });
    let input = Connection::new(kit.p.node(kit.osc).unwrap(), Port::Out, &right, 0);
    let mut pre = Connection::new(&right, Port::Out, kit.p.master(), 0);
    pre.controls.insert(Param::Tap, 1.);
    kit.p.connections[1].controls.insert(Param::Send, -6.);
    kit.p.connections.extend([input, pre]);
    kit.p.nodes.push(right);
    kit.note(60, 127, 0, 6);
    kit.note(61, 127, 2, 8);
    let first_pass = kit.render(12);
    kit.layers()[0].loop_range = Some(SampleLoop {
        start: 0,
        end: 2,
        crossfade: 0,
    });
    let second_pass = kit.render(12);
    let left = LEVEL * 10_f32.powf(-12. / 20.);
    for (i, (a, b)) in first_pass.into_iter().zip(second_pass).enumerate() {
        let l = if i < 6 { left } else { 0. };
        let r = if (2..10).contains(&i) {
            -3. * LEVEL
        } else {
            0.
        };
        assert!((a[0] - l).abs() < 1e-6 && (a[1] - r).abs() < 1e-6);
        assert!((b[0] - l * (1 + i % 2) as f32).abs() < 1e-6 && (b[1] - r).abs() < 1e-6);
    }
}

#[test]
fn multisample_reads_native_frames_through_utility_alongside_warped_audio() {
    let mut kit = Kit::new();
    kit.add_frames(1, RATE, 8192, [0, 127], [1, 127], 60);
    kit.note(60, 127, 0, 8);
    node_mut(&mut kit.p, kit.sampler)
        .controls
        .insert(Param::Pan, -100.);
    let mut utility = Node::new(NodeKind::Effect(Effect::Utility), "Invert sampler", 0., 0.);
    utility.controls.insert(Param::UtilityInvertLeft, 1.);
    kit.p.connections[1] =
        Connection::new(kit.p.node(kit.sampler).unwrap(), Port::Out, &utility, 0);
    kit.p
        .connections
        .push(Connection::new(&utility, Port::Out, kit.p.master(), 0));
    kit.p.nodes.push(utility);
    let recording = kit.layers()[0].recording;
    let mut audio_player = Node::new(NodeKind::AudioPlayer, "Warped layer source", 0., 0.);
    audio_player.recordings.push(recording);
    audio_player.controls.insert(Param::Pan, 100.);
    audio_player.audio_warps.insert(
        recording,
        AudioWarp {
            enabled: true,
            source_bpm: 96.,
            first_beat: 2,
        },
    );
    kit.p.audio_placements.push(AudioPlacement::new(
        audio_player.id,
        recording,
        Time::ZERO,
        at(32),
    ));
    kit.p
        .connections
        .push(Connection::new(&audio_player, Port::Out, kit.p.master(), 0));
    kit.p.nodes.push(audio_player);

    let frames = kit.render(32);
    for (i, frame) in frames[..8].iter().enumerate() {
        assert!((frame[0] + LEVEL * (i + 1) as f32).abs() < 1e-6);
    }
    // Hard pan uses cosine, so the warped path leaves roundoff on the left.
    assert!(frames[8..].iter().all(|frame| frame[0].abs() < 1e-6));
    assert!(frames.iter().any(|frame| frame[1] != 0.));
}
