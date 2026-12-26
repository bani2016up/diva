use crate::{
    Offline, PatchPaths, asset_digest,
    live::{Action, Controller, Edit},
    live_tests::no_heap,
    render::{Plan, Player},
};
use diva_domain::*;
use std::path::Path;
use tempfile::tempdir;

const RATE: u32 = 48_000;
const LATENCY: usize = 128;

fn recording(
    dir: &Path,
    p: &mut Project,
    paths: &mut PatchPaths,
    name: &str,
    rate: u32,
    stereo: bool,
    frames: &[[i16; 2]],
) -> Id {
    let path = dir.join(format!("{name}.wav"));
    let channels = if stereo { 2u16 } else { 1 };
    let stride = channels * 2;
    let size = frames.len() as u32 * u32::from(stride);
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(stride)).to_le_bytes());
    wav.extend(stride.to_le_bytes());
    wav.extend(b"\x10\0data");
    wav.extend(size.to_le_bytes());
    for frame in frames {
        for sample in &frame[..usize::from(channels)] {
            wav.extend(sample.to_le_bytes());
        }
    }
    std::fs::write(&path, wav).unwrap();
    let (bytes, checksum) = asset_digest(&path).unwrap();
    let id = Id::new();
    p.assets.push(Asset {
        id,
        kind: AssetKind::Recording,
        path: format!("Assets/{id}/{name}.wav"),
        bytes,
        checksum,
        patches: vec![],
    });
    paths.insert(id, path);
    id
}

fn fixture(dir: &Path, ir_rate: u32, stereo: bool, ir: &[[i16; 2]]) -> (Project, PatchPaths) {
    let mut p = Project::new("Convolution fixture");
    p.bpm = 120.;
    let mut paths = PatchPaths::new();
    // Two sends at 0.5 sum to one stereo unit impulse on the shared effect.
    let hit = recording(dir, &mut p, &mut paths, "Hit", RATE, false, &[[16_384, 0]]);
    let ir = recording(dir, &mut p, &mut paths, "IR", ir_rate, stereo, ir);
    let mut a = Node::new(NodeKind::AudioPlayer, "A", 0., 0.);
    a.recordings.push(hit);
    let mut b = Node::new(NodeKind::AudioPlayer, "B", 0., 0.);
    b.recordings.push(hit);
    let mut fx = Node::new(
        NodeKind::Effect(Effect::ConvolutionReverb),
        "Captured",
        0.,
        0.,
    );
    fx.impulse_response = Some(ImpulseResponse::new(ir));
    assert!(fx.sync.contains_key(&Param::ConvolutionPreDelay));
    fx.sync.clear();
    fx.controls.insert(Param::ConvolutionPreDelay, 0.);
    fx.controls.insert(Param::ConvolutionMix, 100.);
    for player in [&a, &b] {
        p.audio_placements.push(AudioPlacement::new(
            player.id,
            hit,
            Time::ZERO,
            Time::new(1, 4),
        ));
        p.connections
            .push(Connection::new(player, Port::Out, &fx, 0));
    }
    p.connections
        .push(Connection::new(&fx, Port::Out, p.master(), 0));
    p.nodes.extend([a, b, fx]);
    p.validate().unwrap();
    (p, paths)
}

fn close(got: [f32; 2], expected: [f32; 2], i: usize) {
    for (got, expected) in got.into_iter().zip(expected) {
        assert!(
            (got - expected).abs() < 3e-6,
            "sample {i} got {got} expected {expected}"
        );
    }
}

#[test]
fn convolution_compensates_a_prepared_stereo_response_across_all_partition_boundaries() {
    let dir = tempdir().unwrap();
    let mut capture = vec![[0i16; 2]; 45_001];
    for (index, l, r) in [
        (12, 16_384, 0),
        (89, 0, -8192),
        (1023, 4096, 2048),
        (1024, 1024, 3072),
        (4095, -2048, 1024),
        (4096, -4096, -3072),
        (16383, 1638, -3276),
        (16384, -1638, 3276),
        (44_999, 819, -819),
    ] {
        capture[index] = [l, r];
    }
    let (p, paths) = fixture(dir.path(), RATE, true, &capture);
    let mut player = Player::new(Plan::new(&p, &paths, RATE, None).unwrap());
    player.play();
    let mut live = vec![[0.; 2]; LATENCY + capture.len() + 257];
    for chunk in live.chunks_mut(73) {
        no_heap(|| player.read(chunk).unwrap());
    }
    assert!(live[..LATENCY].iter().all(|f| *f == [0.; 2]));
    let mut offline = Offline::new(&p, &paths, RATE, Time::ZERO, Time::new(1, 4), 0.5).unwrap();
    let mut rendered = vec![[0.; 2]; offline.frames() as usize];
    for chunk in rendered.chunks_mut(509) {
        assert_eq!(offline.read(chunk).unwrap(), chunk.len());
    }
    assert_eq!(&live[LATENCY..], &rendered[..live.len() - LATENCY]);
    for (i, &got) in rendered.iter().enumerate() {
        let expected = capture
            .get(i)
            .copied()
            .unwrap_or([0; 2])
            .map(|v| f32::from(v) / 32768.);
        close(got, expected, i);
    }
}

#[test]
fn convolution_keeps_musical_predelay_separate_from_bypass_and_parallel_alignment() {
    let dir = tempdir().unwrap();
    let mut capture = [[0i16; 2]; 17];
    capture[8][0] = 8192;
    let (mut p, paths) = fixture(dir.path(), RATE, false, &capture);
    let parallel = Connection::new(&p.nodes[1], Port::Out, p.master(), 0);
    p.connections.push(parallel);
    p.nodes[3].controls.insert(Param::ConvolutionPreDelay, 10.);
    let render = |p: &Project| {
        let mut player = Player::new(Plan::new(p, &paths, RATE, None).unwrap());
        player.play();
        let mut out = [[0.; 2]; 1024];
        no_heap(|| player.read(&mut out).unwrap());
        out
    };
    let wet = render(&p);
    p.nodes[3].controls.insert(Param::Bypass, 1.);
    let bypassed = render(&p);
    for (i, (a, b)) in wet.into_iter().zip(bypassed).enumerate() {
        close(
            a,
            [if i == LATENCY {
                0.5
            } else if i == LATENCY + 480 + 8 {
                0.25
            } else {
                0.
            }; 2],
            i,
        );
        close(b, [if i == LATENCY { 1.5 } else { 0. }; 2], i);
    }
}

#[test]
fn convolution_resamples_capture_time_and_keeps_good_plan_after_a_failed_replacement() {
    let dir = tempdir().unwrap();
    let mut capture = [[0i16; 2]; 300];
    capture[50][0] = 8192;
    capture[101][1] = -16384;
    let (p, paths) = fixture(dir.path(), 24_000, true, &capture);
    let (mut controller, mut callback) = Controller::channel(RATE).unwrap();
    assert_eq!(controller.update(&p, &paths).unwrap(), Edit::Plan);
    let mut broken = paths.clone();
    let response = p.nodes[3].impulse_response.unwrap();
    broken.insert(response.recording, dir.path().join("Missing.wav"));
    assert!(controller.update(&p, &broken).is_err());
    controller.action(Action::Play);
    let mut out = [[0.; 2]; 1024];
    no_heap(|| callback.render(&mut out));
    let peak = |channel: usize| {
        out.iter()
            .enumerate()
            .max_by(|a, b| a.1[channel].abs().total_cmp(&b.1[channel].abs()))
            .unwrap()
            .0
    };
    assert_eq!(peak(0), LATENCY + 100);
    assert_eq!(peak(1), LATENCY + 202);
    close(out[LATENCY + 100], [0.125, 0.], LATENCY + 100);
    close(out[LATENCY + 202], [0., -0.25], LATENCY + 202);
}
