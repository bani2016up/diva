use diva_domain::{Command::*, *};
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

// Both source paths have the same leaf name and disappear before Save As.
fn take(files: &mut ProjectFiles, sample: i16) -> Asset {
    synthesized_take(files, 9600, |i| if i < 4800 { sample } else { -sample })
}

fn synthesized_take(files: &mut ProjectFiles, frames: u32, sample: impl Fn(u32) -> i16) -> Asset {
    let dir = tempdir().unwrap();
    let path = dir.path().join("take.wav");
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + 2 * frames).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend((frames * 2).to_le_bytes());
    for i in 0..frames {
        bytes.extend(sample(i).to_le_bytes());
    }
    fs::write(&path, bytes).unwrap();
    files.collect_recording(&path).unwrap()
}

fn moved() -> (tempfile::TempDir, ProjectFiles, Project) {
    let mut files = ProjectFiles::scratch();
    let a = take(&mut files, 8192);
    let b = take(&mut files, 16384);
    let p = Project::new("Solo");
    let master = p.master();
    let player = Node::new(NodeKind::AudioPlayer, "Voice", 0., 0.);
    let id = player.id;
    let clips =
        [a.id, b.id, a.id].map(|key| AudioPlacement::new(id, key, Time::ZERO, Time::new(1, 8)));
    let cable = Connection::new(&player, Port::Out, master, 0);
    let mut session = Session::new(p).unwrap();
    session
        .execute(Compound(vec![
            SetTempo(120.),
            AddNode(player),
            Connect(cable),
            SetRecordings(id, vec![a.id, b.id], vec![a.clone(), b]),
            AddAudioPlacement(clips[0].clone()),
            AddAudioPlacement(AudioPlacement {
                start: Time::new(1, 8),
                ..clips[1].clone()
            }),
            AddAudioPlacement(AudioPlacement {
                start: Time::new(1, 4),
                offset_nanos: 100_000_000,
                ..clips[2].clone()
            }),
        ]))
        .unwrap();
    let original = session.snapshot();
    session
        .execute(ReplaceRecording(clips[1].id, a.id))
        .unwrap();
    assert_eq!(
        session.project().audio_placements[0],
        original.audio_placements[0]
    );
    assert_eq!(
        session.project().audio_placements[2],
        original.audio_placements[2]
    );
    assert!(session.undo());
    let parent = tempdir().unwrap();
    files
        .save_as(session.project(), parent.path(), "Portable")
        .unwrap();
    let other = tempdir().unwrap();
    let moved = other.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    drop(files);
    drop(parent);
    let (files, reopened) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(&reopened, original.as_ref());
    assert!(files.check(&reopened).is_ready());
    (other, files, reopened)
}

#[test]
fn export_reopened_a_b_a_and_a_range_starting_inside_b_without_the_originals() {
    let (dir, files, project) = moved();
    let mut options = ExportOptions::defaults(
        &project,
        &project
            .audio_placements
            .iter()
            .map(|p| p.id)
            .collect::<Vec<_>>(),
    );
    assert_eq!((options.start, options.end), (Time::ZERO, Time::new(3, 8)));
    options.format = WaveFormat::Float32;
    for rate in [44_100, 48_000] {
        options.rate = rate;
        for (start, expected) in [
            (
                Time::ZERO,
                vec![
                    (0, 0.25),
                    (100, -0.25),
                    (200, 0.),
                    (250, 0.5),
                    (350, -0.5),
                    (450, 0.),
                    (500, -0.25),
                    (600, 0.),
                ],
            ),
            (
                Time::new(7, 40),
                vec![(0, -0.5), (100, 0.), (150, -0.25), (250, 0.)],
            ),
        ] {
            options.start = start;
            let target = dir.path().join(format!("mix-{rate}-{}.wav", start.num()));
            let report = files
                .export(
                    &project,
                    &target,
                    &options,
                    ExportConsent::default(),
                    |_| true,
                )
                .unwrap();
            let mut out = Vec::new();
            let info =
                diva_engine::decode_recording(&target, |frames| out.extend_from_slice(frames))
                    .unwrap();
            assert_eq!(info.sample_rate, rate);
            assert_eq!(report.frames, info.frames);
            for (ms, value) in expected {
                assert_eq!(out[ms * rate as usize / 1000], [value; 2]);
            }
        }
    }
}

#[test]
fn the_dependency_worker_builds_bounded_waveforms_from_the_verified_copies() {
    let (_dir, files, project) = moved();
    let report = files.check(&project);
    let paths = report.render_paths();
    assert_eq!(report.waveforms.len(), 2);
    for (asset, amplitude) in project.assets.iter().zip([0.25, 0.5]) {
        assert_eq!(paths[&asset.id], report.recordings[&asset.id]);
        let wave = &report.waveforms[&asset.id];
        assert_eq!(wave.info.frames, 9600);
        assert_eq!(wave.info.sample_rate, 48_000);
        assert!(wave.peaks.len() <= 1024);
        assert_eq!(
            wave.peaks.len() as u64,
            wave.info.frames.div_ceil(wave.frames_per_bin)
        );
        assert_eq!(wave.peaks[0], [amplitude; 2]);
        assert_eq!(*wave.peaks.last().unwrap(), [-amplitude; 2]);
    }
    fs::remove_file(&paths[&project.assets[0].id]).unwrap();
    let blocked = files.check(&project);
    assert!(!blocked.is_ready());
    assert!(blocked.render_paths().is_empty());
    assert!(!blocked.waveforms.contains_key(&project.assets[0].id));
}

#[cfg(feature = "registry-fixtures")]
#[test]
fn modulation_survives_save_as_and_writes_the_live_mix_to_float_wav() {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let audio = take(&mut files, 8192);
    let mut project = Project::new("Movement");
    let player = Node::new(NodeKind::AudioPlayer, "Signal", 0., 0.);
    let source = Node::new(
        NodeKind::ModulationFixture {
            audio: false,
            bipolar: true,
        },
        "Motion",
        0.,
        0.,
    );
    let end = Time::new(1, 50);
    let clip = AudioPlacement::new(player.id, audio.id, Time::ZERO, end);
    let level = Target::Node(source.id, Param::FixtureLevel);
    let mut curve = Curve::new(level, source.controls[&Param::FixtureLevel]);
    curve.points = vec![Point::new(Time::ZERO, -1.), Point::new(end, 1.)];
    let cable = Connection::modulation(&source, &player, Target::Node(player.id, Param::Pan), -0.5);
    let route = Connection::new(&player, Port::Out, project.master(), 0);
    let player_id = player.id;
    let mut session = Session::new(project).unwrap();
    session
        .execute(Compound(vec![
            SetTempo(120.),
            AddNode(player),
            AddNode(source),
            Connect(route),
            Connect(cable),
            SetRecordings(player_id, vec![audio.id], vec![audio]),
            AddAudioPlacement(clip),
        ]))
        .unwrap();
    project = session.project().clone();
    project.curves.push(curve);
    project.loop_range.enabled = false;

    files.save_as(&project, dir.path(), "Motion").unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(reopened.connections, project.connections);
    assert_eq!(reopened.curves, project.curves);
    let options = ExportOptions {
        start: Time::ZERO,
        end,
        format: WaveFormat::Float32,
        ..ExportOptions::defaults(&reopened, &[])
    };
    let target = dir.path().join("Motion.wav");
    let report = files
        .export(
            &reopened,
            &target,
            &options,
            ExportConsent::default(),
            |_| true,
        )
        .unwrap();
    let mut exported = Vec::new();
    let info = diva_engine::decode_recording(&target, |frames| exported.extend_from_slice(frames))
        .unwrap();
    assert_eq!(info.frames, report.frames);
    assert!(exported[0][0].abs() < 1e-7);
    assert_eq!(exported[0][1], 0.25);
    assert!(exported.last().unwrap()[0] > 0.24);
    assert!(exported.last().unwrap()[1] < 0.001);
    let paths = files.check(&reopened).render_paths();
    for block in [1, 31, 511] {
        let mut live =
            diva_engine::Live::prepare(&reopened, &paths, &Default::default(), 48_000).unwrap();
        live.play();
        let mut output = vec![[0.; 2]; report.frames as usize];
        for chunk in output.chunks_mut(block) {
            live.read(chunk).unwrap();
        }
        assert_eq!(exported, output, "block size {block}");
    }
}

#[test]
fn saturator_reopens_automated_effect_and_splitter_and_exports_identical_float_frames() {
    for kind in [NodeKind::Effect(Effect::Saturator), NodeKind::Splitter] {
        let (dir, files, mut project) = moved();
        let mut fx = Node::new(kind, "Drive", 0., 0.);
        let port = if kind == NodeKind::Splitter {
            fx.controls.insert(Param::Effect, 4.);
            Port::A
        } else {
            Port::Out
        };
        let id = fx.id;
        let player = project.connections.pop().unwrap().from;
        project.connections.extend([
            Connection::new(project.node(player).unwrap(), Port::Out, &fx, 0),
            Connection::new(&fx, port, project.master(), 0),
        ]);
        project.nodes.push(fx);
        let mut session = Session::new(project).unwrap();
        let shape = Target::Node(id, Param::SaturatorCurve);
        let trim = Target::Node(id, Param::SaturatorOutput);
        session
            .execute(Compound(vec![
                SetValue(shape, 3.),
                SetValue(trim, -12.),
                SetValue(Target::Node(id, Param::SaturatorBand), 3.),
                SetValue(Target::Node(id, Param::SaturatorQuality), 1.),
                AddCurve(shape),
                SetPoint(shape, Time::new(1, 25), 5.),
                AddCurve(trim),
                SetPoint(trim, Time::new(1, 16), -6.),
            ]))
            .unwrap();
        assert!(session.undo());
        assert_eq!(session.project().value(shape, Time::ZERO), Some(0.));
        assert!(session.redo());
        files.save(session.project()).unwrap();
        let (files, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
        assert_eq!(&project, session.project());
        assert_eq!(project.value(shape, Time::new(1, 30)), Some(3.));
        assert_eq!(project.value(shape, Time::new(1, 25)), Some(5.));
        let paths = files.check(&project).render_paths();
        for rate in [44_100, 48_000] {
            let options = ExportOptions {
                end: Time::new(1, 12),
                rate,
                format: WaveFormat::Float32,
                ..ExportOptions::defaults(&project, &[])
            };
            let path = dir.path().join(format!("saturation-{rate}.wav"));
            let report = files
                .export(&project, &path, &options, ExportConsent::default(), |_| {
                    true
                })
                .unwrap();
            let mut wav = Vec::new();
            diva_engine::decode_recording(&path, |frames| wav.extend_from_slice(frames)).unwrap();
            assert_eq!(wav.len(), report.frames as usize);
            assert!(report.peak > 0.);
            for size in [17, 128, 511] {
                let mut mix =
                    diva_engine::Offline::new(&project, &paths, rate, Time::ZERO, options.end, 0.)
                        .unwrap();
                let mut out = vec![[0.; 2]; wav.len()];
                for block in out.chunks_mut(size) {
                    assert_eq!(mix.read(block).unwrap(), block.len());
                }
                assert!(out == wav, "{kind:?}, {rate}, {size}");
            }
        }
    }
}

#[test]
fn audio_warp_reopens_without_changing_the_source_and_exports_the_selected_frames() {
    let (dir, files, mut project) = moved();
    let clip = project.audio_placements[0].clone();
    let path = files.check(&project).recordings[&clip.recording].clone();
    let original = fs::read(&path).unwrap();
    let mut node = serde_json::to_value(&project.nodes[1]).unwrap();
    node["audioWarps"] = serde_json::json!({clip.recording.to_string():{
        "enabled":true, "sourceBpm":120., "firstBeat":4800
    }});
    project.nodes[1] = serde_json::from_value(node).unwrap();
    project.bpm = 100.;
    files.save(&project).unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(reopened, project);
    let mut options = ExportOptions::defaults(&reopened, &[clip.id]);
    options.format = WaveFormat::Float32;
    options.start = Time::new(1, 40);
    for rate in [44_100, 48_000] {
        options.rate = rate;
        let target = dir.path().join(format!("warp-{rate}.wav"));
        let report = files
            .export(
                &reopened,
                &target,
                &options,
                ExportConsent::default(),
                |_| true,
            )
            .unwrap();
        let mut out = Vec::new();
        diva_engine::decode_recording(&target, |frames| out.extend_from_slice(frames)).unwrap();
        assert_eq!(report.frames, u64::from(rate) * 24 / 100);
        assert_eq!(report.frames as usize, out.len());
        // The second half of A lasts 120 ms. Export starts 60 ms into A.
        let end = rate as usize * 6 / 100;
        assert!(out[..end].iter().all(|v| *v == [-0.25; 2]));
        assert!(out[end..].iter().all(|v| *v == [0.; 2]));
    }
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn reopened_keyed_compressor_exports_the_same_automated_bass_duck_at_each_block_size() {
    let root = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let frames = 24_000;
    let tone = |hz: f32, i: u32| (std::f32::consts::TAU * hz * i as f32 / 48_000.).cos();
    let bass = synthesized_take(&mut files, frames, |i| (8191. * tone(55., i)) as i16);
    let kick = synthesized_take(&mut files, frames, |i| {
        let t = (i % 12_000) as f32 / 48_000.;
        (28_000. * (-25. * t).exp() * tone(60., i)) as i16
    });
    let mut p = Project::new("Keyed Compressor");
    p.bpm = 120.;
    let mut program = Node::new(NodeKind::AudioPlayer, "Bass", 0., 0.);
    let mut detector = Node::new(NodeKind::AudioPlayer, "Kick", 0., 0.);
    program.recordings.push(bass.id);
    detector.recordings.push(kick.id);
    let compressor = Node::new(NodeKind::Effect(Effect::Compressor), "Compressor", 0., 0.);
    let threshold = Target::Node(compressor.id, Param::Threshold);
    let lookahead = Target::Node(compressor.id, Param::CompressorLookahead);
    let end = Time::new(1, 4);
    p.audio_placements.extend([
        AudioPlacement::new(program.id, bass.id, Time::ZERO, end),
        AudioPlacement::new(detector.id, kick.id, Time::ZERO, end),
    ]);
    p.assets.extend([bass, kick]);
    p.connections.extend([
        Connection::new(&program, Port::Out, &compressor, 0),
        Connection::new(&detector, Port::Out, &compressor, 1),
        Connection::new(&compressor, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([program, detector, compressor]);
    let mut session = Session::new(p).unwrap();
    session
        .execute(Compound(vec![
            AddCurve(threshold),
            SetPoint(threshold, Time::ZERO, -25.),
            SetPoint(threshold, end, -17.),
            AddCurve(lookahead),
            SetPoint(lookahead, Time::ZERO, 3.),
            SetPoint(lookahead, Time::new(1, 8), 0.),
        ]))
        .unwrap();
    files
        .save_as(session.project(), root.path(), "Ducking")
        .unwrap();
    let (files, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(&project, session.project());
    let paths = files.check(&project).render_paths();
    for rate in [44_100, 48_000] {
        let opts = ExportOptions {
            rate,
            end,
            format: WaveFormat::Float32,
            ..ExportOptions::defaults(&project, &[])
        };
        let dest = root.path().join(format!("duck-{rate}.wav"));
        files
            .export(&project, &dest, &opts, ExportConsent::default(), |_| true)
            .unwrap();
        let mut encoded = Vec::new();
        let info = diva_engine::decode_recording(&dest, |frames| encoded.extend_from_slice(frames))
            .unwrap();
        assert_eq!(encoded.len(), rate as usize / 2);
        assert_eq!(info.sample_rate, rate);
        assert!(encoded.iter().any(|f| f[0].abs() > 0.20));
        assert!(encoded.iter().all(|f| f[0].abs() < 0.27));
        assert!(encoded[0][0].abs() < 0.14);
        for size in [1, 37, 128, 509] {
            let mut reader =
                diva_engine::Offline::new(&project, &paths, rate, Time::ZERO, end, 0.).unwrap();
            let mut out = vec![[f32::NAN; 2]; encoded.len()];
            for block in out.chunks_mut(size) {
                assert_eq!(reader.read(block).unwrap(), block.len());
            }
            for (frame, (actual, expected)) in out.iter().zip(&encoded).enumerate() {
                assert_eq!(actual, expected, "rate {rate} block {size} frame {frame}");
            }
        }
    }
}

#[test]
fn envelope_follower_survives_save_reopen_and_writes_the_ducked_tone_to_float_wav() {
    let dir = tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    let signal = take(&mut files, 8192);
    let trigger = take(&mut files, 16384);
    let mut project = Project::new("Ducking");
    project.bpm = 120.;
    let mut tone = Node::new(NodeKind::AudioPlayer, "Tone", 0., 0.);
    let mut kick = Node::new(NodeKind::AudioPlayer, "Kick", 0., 0.);
    let mut follower = Node::new(NodeKind::EnvelopeFollower, "Envelope Follower", 0., 0.);
    tone.recordings.push(signal.id);
    kick.recordings.push(trigger.id);
    follower.sync.remove(&Param::FollowerAttack);
    follower.controls.insert(Param::FollowerAttack, 0.);
    let end = Time::new(1, 25);
    let pan = Target::Node(tone.id, Param::Pan);
    project.connections.extend([
        Connection::new(&tone, Port::Out, project.master(), 0),
        Connection::new(&kick, Port::Out, &follower, 0),
        Connection::modulation(&follower, &tone, pan, -0.5),
    ]);
    project.audio_placements.extend([
        AudioPlacement::new(tone.id, signal.id, Time::ZERO, end),
        AudioPlacement::new(kick.id, trigger.id, Time::new(1, 100), Time::new(1, 100)),
    ]);
    project.nodes.extend([tone, kick, follower]);
    project.assets.extend([signal, trigger]);
    files.save_as(&project, dir.path(), "Ducking").unwrap();
    let (files, reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(reopened, project);
    let target = dir.path().join("Ducking.wav");
    let paths = files.check(&reopened).render_paths();
    for rate in [44_100, 48_000] {
        let options = ExportOptions {
            start: Time::ZERO,
            end,
            rate,
            format: WaveFormat::Float32,
            ..ExportOptions::defaults(&reopened, &[])
        };
        let report = files
            .export(
                &reopened,
                &target,
                &options,
                ExportConsent {
                    replace: true,
                    ..Default::default()
                },
                |_| true,
            )
            .unwrap();
        let mut exported = Vec::new();
        diva_engine::decode_recording(&target, |frames| exported.extend_from_slice(frames))
            .unwrap();
        assert_eq!(exported[0], [0.25, 0.25]);
        let kick_at = rate as usize / 50;
        assert_eq!(exported[kick_at][0], 0.25);
        assert!(exported[kick_at][1] > 0.1 && exported[kick_at][1] < 0.2);
        for size in [1, 61, 511] {
            let mut live =
                diva_engine::Live::prepare(&reopened, &paths, &Default::default(), rate).unwrap();
            live.play();
            let mut output = vec![[0.; 2]; report.frames as usize];
            for block in output.chunks_mut(size) {
                live.read(block).unwrap();
            }
            assert_eq!(exported, output);
        }
    }
}
