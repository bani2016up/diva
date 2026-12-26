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

#[test]
fn convolution_preserves_the_musical_tail_across_loops_and_stop_clears_the_history() {
    let dir = tempdir().unwrap();
    let mut capture = vec![[0i16; 2]; 3301];
    capture[0] = [8192; 2];
    capture[3000] = [4096; 2];
    let (mut p, paths) = fixture(dir.path(), RATE, true, &capture);
    p.loop_range = LoopRange {
        enabled: true,
        start: Time::ZERO,
        end: Time::new(1, 40),
    };
    let (mut controller, mut callback) = Controller::channel(RATE).unwrap();
    controller.update(&p, &paths).unwrap();
    controller.action(Action::Play);
    let mut out = [[0.; 2]; 3600];
    no_heap(|| callback.render(&mut out));
    for (i, &got) in out.iter().enumerate() {
        let expected = match i.checked_sub(LATENCY) {
            Some(0 | 2400) => 0.25,
            Some(3000) => 0.125,
            _ => 0.,
        };
        close(got, [expected; 2], i);
    }
    controller.action(Action::Stop);
    no_heap(|| callback.render(&mut out));
    assert!(out.iter().all(|&frame| frame == [0.; 2]));
    controller.action(Action::Play);
    no_heap(|| callback.render(&mut out));
    close(out[LATENCY], [0.25; 2], LATENCY);
    close(out[LATENCY + 600], [0.; 2], LATENCY + 600);
}

#[test]
fn convolution_audition_does_not_move_the_cursor_and_sync_predelay_follows_tempo() {
    let dir = tempdir().unwrap();
    let capture = [[8192, -16384]];
    let (mut p, paths) = fixture(dir.path(), RATE, true, &capture);
    let id = p.nodes[3].id;
    p.nodes[3].sync.insert(
        Param::ConvolutionPreDelay,
        Division::try_from([1, 128]).unwrap(),
    );
    let (mut controller, mut callback) = Controller::channel(RATE).unwrap();
    controller.update(&p, &paths).unwrap();
    controller.action(Action::AuditionImpulse(id));
    let mut out = [[1.; 2]; 1400];
    no_heap(|| callback.render(&mut out));
    close(out[0], [0.25, -0.5], 0);
    assert!(out[1..].iter().all(|&frame| frame == [0.; 2]));
    let mut status = crate::AudioStatus::default();
    controller.poll(&mut status);
    assert_eq!(status.position, 0.);
    assert!(!status.playing);

    for (bpm, delay) in [(120., 750), (96., 938)] {
        p.bpm = bpm;
        controller.update(&p, &paths).unwrap();
        controller.action(Action::PlayFrom(Time::ZERO));
        no_heap(|| callback.render(&mut out));
        for (i, &frame) in out.iter().enumerate() {
            let expected = if i == LATENCY + delay {
                [0.25, -0.5]
            } else {
                [0.; 2]
            };
            close(frame, expected, i);
        }
    }
}

#[test]
fn convolution_overlapping_arrivals_equal_direct_stereo_convolution() {
    let dir = tempdir().unwrap();
    let taps = [
        (0, [8192, -4096]),
        (702, [2048, 4096]),
        (2253, [1638, -3276]),
        (9501, [1638, 1638]),
        (16_384, [-4096, 3276]),
        (36_742, [8192, -8192]),
    ];
    let mut capture = vec![[0; 2]; 37_000];
    for (at, frame) in taps {
        capture[at] = frame;
    }
    let (mut p, mut paths) = fixture(dir.path(), RATE, true, &capture);
    p.assets.remove(0);
    let arrivals = [
        (0, [4096, -4096]),
        (317, [8192, 16384]),
        (8_379, [-8192, 4096]),
        (13_163, [4096, -8192]),
    ];
    let mut excitation = vec![[0; 2]; 13_164];
    for (at, frame) in arrivals {
        excitation[at] = frame;
    }
    let phase = recording(
        dir.path(),
        &mut p,
        &mut paths,
        "Arrivals",
        RATE,
        true,
        &excitation,
    );
    for node in &mut p.nodes[1..3] {
        node.recordings[0] = phase;
    }
    for clip in &mut p.audio_placements {
        clip.recording = phase;
    }
    paths.retain(|id, _| p.assets.iter().any(|a| a.id == *id));
    let mut player = Player::new(Plan::new(&p, &paths, RATE, None).unwrap());
    player.play();
    let count = LATENCY + capture.len() + excitation.len();
    let mut out = vec![[0.; 2]; count];
    for chunk in out.chunks_mut(123) {
        no_heap(|| player.read(chunk).unwrap());
    }
    let mut expected = vec![[0.; 2]; count];
    for (at, a) in arrivals {
        for (offset, x) in taps {
            for (sum, (a, x)) in expected[LATENCY + at + offset]
                .iter_mut()
                .zip(a.into_iter().zip(x))
            {
                *sum += f32::from(a) * f32::from(x) / (32768. * 16384.);
            }
        }
    }
    for (i, (&a, b)) in out.iter().zip(expected).enumerate() {
        close(a, b, i);
    }
}

#[test]
#[ignore = "generate level-matched original listening files and callback timing evidence"]
fn convolution_build_listening_examples() {
    use std::{fs, time::Instant};

    fn impulse(seconds: f32, room: bool) -> Vec<[i16; 2]> {
        let frames = (seconds * RATE as f32) as usize;
        let mut seed = 0x4dda_72a9_u32;
        let mut output = vec![[0; 2]; frames];
        let reflections: &[(usize, usize, i16)] = if room {
            &[(257, 369, 1100), (488, 987, 600), (1830, 1520, -460)]
        } else {
            &[(1244, 1900, 1350), (2420, 3072, 1050), (5411, 5220, -700)]
        };
        let early = reflections[0].0;
        for (i, frame) in output.iter_mut().enumerate().skip(early) {
            let position = (i - early) as f32 / (frames - early) as f32;
            let scale = if room { 240. } else { 145. } * (-6.9 * position).exp();
            for channel in frame {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 16) as f32 / 32768. - 1.;
                *channel = (scale * noise).round() as i16;
            }
        }
        for &(left, right, value) in reflections {
            output[left][0] += value;
            output[right][1] += value;
        }
        output
    }

    fn phrase() -> Vec<[i16; 2]> {
        let mut clip = vec![[0; 2]; 72_000];
        for (frame, hz, velocity) in [
            (0, 180., 0.55),
            (11_220, 294., 0.31),
            (22_760, 156., 0.5),
            (35_940, 404., 0.4),
            (47_320, 220., 0.57),
            (61_680, 142., 0.46),
        ] {
            for (i, sample) in clip[frame..].iter_mut().take(3600).enumerate() {
                let t = i as f32 / RATE as f32;
                let envelope = (t / 0.001).min(1.) * (-t / 0.013).exp();
                let phase = std::f32::consts::TAU * hz * t;
                let value = velocity * envelope * (phase.sin() + 0.3 * (phase * 2.71).sin());
                *sample = [(value * 16384.).round() as i16; 2];
            }
        }
        clip
    }

    let dir = tempdir().unwrap();
    let hall = impulse(4.2, false);
    let room = impulse(0.27, true);
    let (mut p, mut paths) = fixture(dir.path(), RATE, true, &room);
    p.assets.remove(0);
    let input = recording(
        dir.path(),
        &mut p,
        &mut paths,
        "Phrase",
        RATE,
        false,
        &phrase(),
    );
    for clip in &mut p.audio_placements {
        clip.recording = input;
        clip.duration = Time::ONE;
    }
    for node in &mut p.nodes[1..3] {
        node.recordings[0] = input;
    }
    p.nodes[3].controls.insert(Param::ConvolutionMix, 64.);
    paths.retain(|id, _| p.assets.iter().any(|a| a.id == *id));
    let destination =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/convolution-evidence");
    fs::create_dir_all(&destination).unwrap();
    let (mut ui, mut realtime) = Controller::channel(RATE).unwrap();

    for (i, label) in ["room", "hall"].into_iter().enumerate() {
        if i == 1 {
            let old = p.nodes[3].impulse_response.unwrap().recording;
            p.assets.retain(|asset| asset.id != old);
            paths.remove(&old);
            let take = recording(dir.path(), &mut p, &mut paths, "Hall", RATE, true, &hall);
            p.nodes[3].impulse_response = Some(ImpulseResponse::new(take));
        }
        let start = Instant::now();
        ui.update(&p, &paths).unwrap();
        let prep = start.elapsed();
        ui.action(Action::PlayFrom(Time::ZERO));
        let mut buffer = [[0.; 2]; 128];
        let start = Instant::now();
        no_heap(|| realtime.render(&mut buffer));
        let swap = start.elapsed();
        let mut peaks = Vec::new();
        for _ in 0..2250 {
            let start = Instant::now();
            no_heap(|| realtime.render(&mut buffer));
            peaks.push(start.elapsed());
        }
        peaks.sort_unstable();
        println!(
            "{label} prepare {prep:?}, changeover {swap:?}, p95 {:?}, peak {:?}",
            peaks[2137], peaks[2249]
        );

        let mut offline = Offline::new(&p, &paths, RATE, Time::ZERO, Time::ONE, 4.2).unwrap();
        let mut out = vec![[0.; 2]; offline.frames() as usize];
        for chunk in out.chunks_mut(512) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        let active = &out[..72_000];
        let rms = (active
            .iter()
            .flatten()
            .map(|&v| f64::from(v).powi(2))
            .sum::<f64>()
            / (2 * active.len()) as f64)
            .sqrt();
        let gain = 10f64.powf(-25. / 20.) / rms;
        let mut peak = 0_f32;
        for sample in out.iter_mut().flatten() {
            *sample *= gain as f32;
            peak = peak.max(sample.abs());
        }
        println!(
            "{label} reference gain {:.2} dB, peak {:.2} dBFS",
            20. * gain.log10(),
            20. * peak.log10()
        );
        assert!(peak < 1.);
        let assets = &mut Project::new("Evidence");
        let frames: Vec<_> = out
            .iter()
            .map(|f| f.map(|v| (v * 32767.).round() as i16))
            .collect();
        recording(
            &destination,
            assets,
            &mut PatchPaths::new(),
            label,
            RATE,
            true,
            &frames,
        );
    }
}

#[test]
fn convolution_live_song_end_keeps_the_captured_tail_and_final_predelay() {
    let dir = tempdir().unwrap();
    let mut capture = vec![[0i16; 2]; 45_001];
    capture[0] = [8192; 2];
    capture[45_000] = [4096; 2];
    let (mut p, paths) = fixture(dir.path(), RATE, true, &capture);
    p.length = Time::ONE;
    p.loop_range.end = Time::ONE;
    for clip in &mut p.audio_placements {
        clip.start = Time::new(1, 2);
    }
    let (mut ui, mut realtime) = Controller::channel(RATE).unwrap();
    assert_eq!(ui.update(&p, &paths).unwrap(), Edit::Plan);
    // A knob edit only replaces the score. The still-live convolution kernel
    // must use the final predelay when the user reaches the song boundary.
    p.nodes[3].controls.insert(Param::ConvolutionPreDelay, 80.);
    assert_eq!(ui.update(&p, &paths).unwrap(), Edit::Score);
    ui.action(Action::Play);
    let mut out = vec![[0.; 2]; 150_000];
    no_heap(|| realtime.render(&mut out));
    let wet_start = 48_000 + LATENCY + 3840;
    for (i, &got) in out.iter().enumerate() {
        let expected = if i == wet_start {
            0.25
        } else if i == wet_start + 45_000 {
            0.125
        } else {
            0.
        };
        close(got, [expected; 2], i);
    }
    let mut status = crate::AudioStatus::default();
    ui.poll(&mut status);
    assert!(!status.playing);
}

#[test]
fn convolution_counts_published_queued_and_retired_preparations_once() {
    use crate::render::{PlanAssets, Recordings, Slots};
    let dir = tempdir().unwrap();
    let (mut p, paths) = fixture(dir.path(), RATE, true, &[[8192, 4096]; 128]);
    let recordings = Recordings::prepare(&p, &paths, |_| None).unwrap();
    let limited = Plan::prepare(
        &p,
        &diva_vst3::Instruments::new(),
        RATE,
        None,
        &Slots::new(),
        PlanAssets {
            patches: &paths,
            recordings: &recordings,
            staging_bytes: 0,
        },
    );
    assert!(matches!(
        limited,
        Err(crate::EngineError::ConvolutionStaging)
    ));
    let (mut ui, mut realtime) = Controller::channel(RATE).unwrap();
    ui.update(&p, &paths).unwrap();
    let size = ui.convolution_memory();
    assert!(size > 0);
    let response = p.nodes[3].impulse_response.as_mut().unwrap();
    response.decay_db = 6.;
    ui.update(&p, &paths).unwrap();
    assert_eq!(ui.convolution_memory(), 2 * size);
    let mut out = [[0.; 2]; 128];
    no_heap(|| realtime.render(&mut out));
    let mut status = crate::AudioStatus::default();
    ui.poll(&mut status);
    assert_eq!(ui.convolution_memory(), size);

    // Rebuilding an unrelated parallel path moves the same prepared unit.
    p.connections
        .push(Connection::new(&p.nodes[1], Port::Out, p.master(), 0));
    ui.update(&p, &paths).unwrap();
    no_heap(|| realtime.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(ui.convolution_memory(), size);

    ui.clear();
    no_heap(|| realtime.render(&mut out));
    ui.poll(&mut status);
    assert_eq!(ui.convolution_memory(), 0);
}

#[test]
fn convolution_modulation_is_applied_to_the_aligned_wet_gain() {
    let dir = tempdir().unwrap();
    let (mut p, paths) = fixture(dir.path(), RATE, true, &[[8192, 4096]]);
    let mut lfo = Node::new(NodeKind::Lfo, "Gain modulation", 0., 0.);
    lfo.controls
        .insert(Param::LfoShape, LfoShape::Square as u8 as f64);
    let effect = &p.nodes[3];
    let wet_gain = Target::Node(effect.id, Param::ConvolutionGain);
    p.connections
        .push(Connection::modulation(&lfo, effect, wet_gain, -0.25));
    p.nodes.push(lfo);
    let mut player = Player::new(Plan::new(&p, &paths, RATE, None).unwrap());
    player.play();
    let mut out = [[0.; 2]; LATENCY + 1];
    no_heap(|| player.read(&mut out).unwrap());
    let wet_gain = 10_f32.powf(-12. / 20.);
    close(out[LATENCY], [0.25 * wet_gain, 0.125 * wet_gain], LATENCY);
}

#[test]
fn convolution_parallel_return_and_limiter_keep_their_combined_latency_out_of_wav() {
    let dir = tempdir().unwrap();
    let mut capture = [[0; 2]; 17];
    capture[16] = [8192, -4096];
    let (mut p, paths) = fixture(dir.path(), RATE, true, &capture);
    p.connections
        .push(Connection::new(&p.nodes[1], Port::Out, p.master(), 0));
    p.nodes[0].controls.insert(Param::Limiter, 1.);
    let mut player = Player::new(Plan::new(&p, &paths, RATE, None).unwrap());
    player.play();
    let mut live = [[0.; 2]; 1024];
    no_heap(|| player.read(&mut live).unwrap());
    let latency = LATENCY + 240;
    assert!(live[..latency].iter().all(|&frame| frame == [0.; 2]));
    let mut offline = Offline::new(&p, &paths, RATE, Time::ZERO, Time::new(1, 4), 0.1).unwrap();
    let mut rendered = [[0.; 2]; 656];
    assert_eq!(offline.read(&mut rendered).unwrap(), rendered.len());
    for (i, (actual, expected)) in live[latency..].iter().zip(rendered).enumerate() {
        let response = match i {
            0 => [0.5; 2],
            16 => [0.25, -0.125],
            _ => [0.; 2],
        };
        close(*actual, expected, i);
        close(expected, response, i);
    }
}
