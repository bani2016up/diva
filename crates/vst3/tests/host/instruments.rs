use super::{LIVE, Scan};
use diva_domain::{Command, Connection, Id, Node, NodeKind, Port, Project, Session};
use diva_storage::{MANIFEST, ProjectFiles};
use std::sync::Arc;

fn catalog(scan: &Scan) -> Arc<Scan> {
    Arc::new(Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    })
}

fn bound(scan: &Scan, class: usize) -> (Project, Id) {
    let source = &scan.classes[class];
    let node = Node::new(NodeKind::Instrument, &source.class.name, 480., 0.);
    let id = node.id;
    let bind = scan
        .bind_instrument(&source.class.id, id, LIVE.sample_rate, LIVE.max_frames)
        .unwrap();
    let mut session = Session::new(Project::new("Studio")).unwrap();
    session
        .execute(Command::Compound(vec![Command::AddNode(node), bind]))
        .unwrap();
    let mut project = session.project().clone();
    let instrument = project.node(id).unwrap();
    let connections = instrument
        .output_ports()
        .map(|port| Connection::new(instrument, port, project.master(), 0))
        .collect::<Vec<_>>();
    project.connections.extend(connections);
    project.validate().unwrap();
    (project, id)
}

pub(super) fn bindings(scan: &Scan) {
    let (project, id) = bound(scan, 1);
    let layout = project.node(id).unwrap().vst_instrument.as_ref().unwrap();
    assert_eq!(
        layout
            .outputs
            .iter()
            .map(|o| o.name.as_str())
            .collect::<Vec<_>>(),
        ["Kick", "Snare", "Overheads"]
    );
    for (index, bus) in layout.outputs.iter().enumerate() {
        assert_eq!(
            (bus.index, bus.channels, bus.arrangement),
            (index as u32, 2, 3)
        );
        assert_eq!(project.connections[index].port, Port::VstBus(bus.id));
    }
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(scan));
    let report = files.check(&project);
    assert!(report.is_ready(), "{:?}", report.issues);
    assert_eq!(report.instruments[&id], scan.classes[1]);
    let temp = tempfile::tempdir().unwrap();
    files.save_as(&project, temp.path(), "Kit").unwrap();
    assert!(files.check(&project).is_ready());
    let root = files.root().unwrap();
    let text = std::fs::read_to_string(root.join(MANIFEST)).unwrap();
    assert!(!text.contains(scan.classes[1].module.to_str().unwrap()));
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 1);
    let (mut reopened, restored) = ProjectFiles::open(root).unwrap();
    assert_eq!(restored, project);
    assert!(!reopened.check(&restored).is_ready());
    reopened.set_vst_scan(catalog(scan));
    assert!(reopened.check(&restored).is_ready());
    for corrupt in ["indices", "channels", "name", "state"] {
        let mut bad = project.clone();
        let buses = &mut bad.nodes[1].vst_instrument.as_mut().unwrap().outputs;
        match corrupt {
            "indices" => buses.swap(0, 2),
            "channels" => {
                buses[0].channels = 1;
                buses[0].arrangement = 1 << 19;
            }
            "name" => buses[0].name = "Replacement".into(),
            _ => bad.requirements[0].state = Some("corrupt".into()),
        }
        let report = reopened.check(&bad);
        assert!(report.instruments.is_empty());
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].nodes, [id]);
        assert!(
            report.issues[0].reason.contains(if corrupt == "state" {
                "state"
            } else {
                "layout"
            }),
            "{:?}",
            report.issues
        );
    }
    let (mut rejected, pulse) = bound(scan, 0);
    let bytes = rejected.requirements[0].state.as_mut().unwrap();
    assert!(bytes.contains("/wAy"));
    *bytes = bytes.replace("/wAy", "/wD/");
    let mut candidate = reopened.check(&rejected);
    assert!(candidate.is_ready(), "the envelope alone is valid");
    candidate.verify_instruments(&rejected, 48000);
    assert!(!candidate.is_ready() && candidate.instruments.is_empty());
    assert_eq!(candidate.issues[0].nodes, [pulse]);
    assert!(candidate.issues[0].reason.contains("component.setState"));
    rejected.nodes[1].disabled = true;
    let mut disabled = reopened.check(&rejected);
    disabled.verify_instruments(&rejected, 48000);
    assert!(disabled.is_ready() && disabled.instruments.is_empty());
    let mut valid = reopened.check(&project);
    valid.verify_instruments(&project, 48000);
    assert!(valid.is_ready());
    eprintln!("Verified native restore reports the rejected instance and skips disabled state");
    let mut duplicates = Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    };
    duplicates.classes.push(scan.classes[1].clone());
    assert!(
        duplicates
            .bind_instrument(&scan.classes[1].class.id, Id::new(), 48000, 128)
            .is_err()
    );
    reopened.set_vst_scan(Arc::new(duplicates));
    assert!(
        reopened.check(&project).issues[0]
            .reason
            .contains("Multiple")
    );
    assert!(
        scan.bind_instrument(&scan.classes[2].class.id, Id::new(), 48000, 128)
            .is_err()
    );
    eprintln!("Verified VST3 Instrument binding, saved bus identity and incompatible layouts");
}

use diva_domain::{Effect, Note, Param, Pattern, Placement, Time};
use diva_storage::{ExportConsent, ExportOptions, WaveFormat};

fn at(frame: i64) -> Time {
    Time::new(frame, 96000)
}

struct Mix {
    project: Project,
    drums: Id,
    oscillator: Id,
    returns: [Id; 3],
}

impl Mix {
    fn new(scan: &Scan) -> Self {
        let (mut project, drums) = bound(scan, 1);
        project.bpm = 120.;
        let mut oscillator = Node::new(NodeKind::Oscillator, "Beats", 0., 0.);
        oscillator.controls.insert(Param::VelocityScale, 100.);
        let second = Node::new(NodeKind::Oscillator, "Fill", 0., 300.);
        let combiner = Node::new(NodeKind::MidiCombiner, "Combine", 250., 100.);
        let blender = Node::new(NodeKind::Blender, "Mix", 1200., 100.);
        let mut pattern = Pattern::new("One kit", Time::ONE);
        pattern.notes.extend([
            Note::new(60, at(1), at(127), 127),
            Note::new(61, at(1), at(131), 64),
            Note::new(62, at(93), at(8), 32),
        ]);
        let mut fill = Pattern::new("Overlapping snare", Time::ONE);
        fill.notes.push(Note::new(61, at(90), at(50), 100));
        project.placements.extend([
            Placement::new(oscillator.id, &pattern, Time::ZERO),
            Placement::new(second.id, &fill, Time::ZERO),
        ]);
        project.patterns.extend([pattern, fill]);
        let source = project.node(drums).unwrap().clone();
        let buses = &source.vst_instrument.as_ref().unwrap().outputs;
        project.connections = vec![
            Connection::new(&oscillator, Port::Out, &combiner, 0),
            Connection::new(&second, Port::Out, &combiner, 1),
            Connection::new(&combiner, Port::Out, &source, 0),
            Connection::new(&blender, Port::Out, project.master(), 0),
        ];
        let mut returns = [Id::new(); 3];
        for (index, effect) in [Effect::Compressor, Effect::Reverb, Effect::Eq]
            .into_iter()
            .enumerate()
        {
            let mut processor = Node::new(
                NodeKind::Effect(effect),
                format!("{effect:?}"),
                900.,
                index as f64 * 240.,
            );
            processor.controls.insert(Param::Bypass, 1.);
            let send = Connection::new(&source, Port::VstBus(buses[index].id), &processor, 0);
            let ret = Connection::new(&processor, Port::Out, &blender, 0);
            returns[index] = ret.id;
            project.connections.extend([send, ret]);
            project.nodes.push(processor);
        }
        let source = oscillator.id;
        project
            .nodes
            .extend([oscillator, second, combiner, blender]);
        project.validate().unwrap();
        Mix {
            project,
            drums,
            oscillator: source,
            returns,
        }
    }

    fn solo(&self, track: usize) -> Project {
        let mut project = self.project.clone();
        project
            .connections
            .retain(|c| !self.returns.contains(&c.id) || c.id == self.returns[track]);
        project
    }
}

fn signals(i: usize) -> [f32; 3] {
    [
        (1..128).contains(&i) as u8 as f32 * 0.5,
        (1..140).contains(&i) as u8 as f32 * (32. / 127.),
        (93..101).contains(&i) as u8 as f32 * (16. / 127.),
    ]
}

fn wave(files: &ProjectFiles, p: &Project, start: i64, end: i64, rate: u32) -> Vec<[f32; 2]> {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("drums.wav");
    let options = ExportOptions {
        start: at(start),
        end: at(end),
        format: WaveFormat::Float32,
        rate,
        ..ExportOptions::defaults(p, &[])
    };
    let report = files
        .export(
            p,
            &target,
            &options,
            ExportConsent {
                silence: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap();
    let data = std::fs::read(target).unwrap();
    let frames = data[data.len() - report.frames as usize * 8..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|pair| {
            [
                f32::from_le_bytes(pair[..4].try_into().unwrap()),
                f32::from_le_bytes(pair[4..].try_into().unwrap()),
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(frames.len() as u64, report.frames);
    frames
}

pub(super) fn export(scan: &Scan) {
    let mix = Mix::new(scan);
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(scan));
    for name in ["Stream", "Monitor"] {
        let index = scan
            .classes
            .iter()
            .position(|c| c.class.name == name)
            .unwrap();
        let (live_only, _) = bound(scan, index);
        assert!(files.check(&live_only).is_ready());
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("live-only.wav");
        let error = files
            .export(
                &live_only,
                &target,
                &ExportOptions::defaults(&live_only, &[]),
                Default::default(),
                |_| true,
            )
            .unwrap_err();
        assert!(
            !matches!(error, diva_storage::StorageError::Unresolved(_))
                && error.to_string().contains("excludes offline processing"),
            "A mode restriction must not invalidate live dependencies. {error:?}"
        );
        assert!(!target.exists());
    }
    let mut session = Session::new(mix.project.clone()).unwrap();
    session
        .execute(Command::SetDisabled(mix.drums, true))
        .unwrap();
    assert_eq!(
        wave(&ProjectFiles::scratch(), session.project(), 0, 160, 48000),
        [[0.; 2]; 160]
    );
    assert!(session.undo());
    for bus in 0..3 {
        let result = wave(&files, &mix.solo(bus), 0, 160, 48000);
        for (i, sample) in result.iter().enumerate() {
            assert_eq!(*sample, [signals(i)[bus]; 2], "bus {bus}, frame {i}");
        }
    }
    let full = wave(&files, session.project(), 0, 160, 48000);
    for (i, sample) in full.iter().enumerate() {
        assert_eq!(
            *sample,
            [signals(i).into_iter().sum::<f32>(); 2],
            "frame {i}"
        );
    }
    let temp = tempfile::tempdir().unwrap();
    files
        .save_as(session.project(), temp.path(), "Project")
        .unwrap();
    let (mut files, opened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    files.set_vst_scan(catalog(scan));
    assert_eq!(wave(&files, &opened, 0, 160, 48000), full);
    assert_eq!(wave(&files, &opened, 0, 160, 44100).len(), 147);
    processed_returns(&files, mix);
    eprintln!(
        "Verified VST3 Instrument WAV export, isolated returns, one Blender mix, Disable and Undo"
    );
}

// Bypass gives an exact per-frame routing oracle above. Now compare the
// three independent processor histories with the one-instance Blender mix.
fn processed_returns(files: &ProjectFiles, mut mix: Mix) {
    for node in &mut mix.project.nodes {
        if matches!(node.kind, NodeKind::Effect(_)) {
            node.controls.insert(Param::Bypass, 0.);
        }
        if matches!(node.kind, NodeKind::Effect(Effect::Compressor)) {
            // The 127-frame kick needs a short Free attack to exercise compression.
            node.sync.remove(&Param::CompressorAttack);
            node.sync.remove(&Param::CompressorRelease);
            node.controls.extend([
                (Param::Threshold, -18.),
                (Param::Ratio, 3.),
                (Param::CompressorAttack, 2.),
                (Param::CompressorRelease, 80.),
                (Param::CompressorKnee, 0.),
                (Param::CompressorResponse, 0.), // Peak
                (Param::CompressorMakeup, 0.),
                (Param::CompressorMix, 100.),
                (Param::SidechainHighPass, 0.),
                (Param::CompressorLookahead, 0.),
            ]);
        }
    }
    let separated = [0, 1, 2].map(|bus| wave(files, &mix.solo(bus), 0, 4096, 48000));
    let combined = wave(files, &mix.project, 0, 4096, 48000);
    for (index, route) in separated.iter().enumerate() {
        assert!(
            route.iter().flatten().any(|sample| sample.abs() > 1e-6),
            "processed return on bus {index} must carry signal"
        );
        assert!(
            route
                .iter()
                .enumerate()
                .any(|(i, &sample)| sample != [signals(i)[index]; 2]),
            "effect on bus {index} must be audible"
        );
    }
    let kick = &separated[0];
    assert_eq!(
        kick[1],
        [signals(1)[0]; 2],
        "the kick must start unattenuated"
    );
    assert!(
        kick[127].iter().all(|sample| (0.2..0.3).contains(sample)),
        "compression must attenuate both channels by the end of the kick gate: {:?}",
        kick[127]
    );
    assert!(
        separated[1][140..].iter().any(|&sample| sample != [0.; 2]),
        "the snare reverb must outlive the MIDI gate"
    );
    for (frame, sample) in combined.iter().enumerate() {
        for channel in 0..2 {
            let sum = separated
                .iter()
                .map(|route| route[frame][channel])
                .sum::<f32>();
            assert!(
                (sample[channel] - sum).abs() < 1e-6,
                "processed returns diverge at frame {frame}, channel {channel}"
            );
        }
    }
    eprintln!("Verified active Compressor, Reverb and EQ returns sum once through Blender");
}

use diva_engine::{Live, Offline, PatchPaths};
use diva_vst3::Instruments;

fn live(scan: &Scan, project: &Project) -> Live {
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(scan));
    let report = files.check(project);
    assert!(report.is_ready(), "{:?}", report.issues);
    Live::prepare(project, &report.paths, &report.instruments, 48000).unwrap()
}

fn run(stream: &mut Live, n: usize) -> Vec<[f32; 2]> {
    let mut samples = vec![[f32::NAN; 2]; n];
    stream.read(&mut samples).unwrap();
    samples
}

fn sends(scan: &Scan, mix: &Mix) {
    let mut p = mix.solo(1);
    let at = |p: &Project| {
        let mut player = live(scan, p);
        player.play();
        run(&mut player, 2)[1]
    };
    let snare = p
        .node(mix.drums)
        .unwrap()
        .vst_instrument
        .as_ref()
        .unwrap()
        .outputs[1]
        .id;
    let cable = p
        .connections
        .iter_mut()
        .find(|c| c.port == Port::VstBus(snare))
        .unwrap();
    cable.controls.insert(Param::Send, -6.);
    let level = 10_f32.powf(-6. / 20.);
    let change = |p: &mut Project, id, key, value| {
        p.nodes
            .iter_mut()
            .find(|n| n.id == id)
            .unwrap()
            .controls
            .insert(key, value);
    };
    change(&mut p, mix.oscillator, Param::VelocityScale, 50.);
    change(&mut p, mix.drums, Param::Volume, -12.);
    change(&mut p, mix.drums, Param::Pan, 100.);
    let post = at(&p);
    let expected = 16. / 127. * level;
    assert!(post[0].abs() < 1e-6 && (post[1] - expected * level * level).abs() < 1e-6);
    p.connections
        .iter_mut()
        .find(|c| c.port == Port::VstBus(snare))
        .unwrap()
        .controls
        .insert(Param::Tap, 1.);
    let pre = at(&p);
    assert!(pre[0].abs() < 1e-6 && (pre[1] - expected).abs() < 1e-6);
    let mut other = Node::new(NodeKind::Instrument, "Peer", 0., 0.);
    other.controls.insert(Param::Solo, 1.);
    p.nodes.push(other);
    assert_eq!(at(&p), [0.; 2]);
    change(&mut p, mix.drums, Param::Solo, 1.);
    assert_eq!(at(&p), pre);
    change(&mut p, mix.drums, Param::Mute, 1.);
    assert_eq!(at(&p), [0.; 2]);
    let mut player = live(scan, &p);
    player.audition(mix.oscillator, 61, 127);
    assert_eq!(run(&mut player, 16), [[0.; 2]; 16]);
    eprintln!("Verified VST3 pre/post sends, pan, velocity scaling, solo and muted audition");
}

pub(super) fn playback(scan: &Scan) {
    let mix = Mix::new(scan);
    sends(scan, &mix);
    let p = &mix.project;
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(scan));
    let report = files.check(p);
    // Kick and Snare play from frame 1. Overheads starts at frame 93.
    let status =
        diva_engine::AudioStatus::render_fixture(p, &report.instruments, 48000, &mut [[0.; 2]; 64])
            .unwrap();
    assert!(status.error.is_none(), "{:?}", status.error);
    assert_eq!(status.midi[&mix.oscillator].len(), 2);
    let peaks = p
        .connections
        .iter()
        .filter(|c| c.from == mix.drums)
        .map(|c| status.signals[&c.id].peak_db)
        .collect::<Vec<_>>();
    assert_eq!(peaks.len(), 3);
    assert!(peaks[..2].iter().flatten().all(|v| v.is_finite()));
    assert_eq!(peaks[2], [f32::NEG_INFINITY; 2]);
    assert!(
        !status.voices.contains_key(&mix.drums),
        "Held MIDI pitches are not plugin voices: {:?}",
        status.voices
    );
    eprintln!("Verified independent Drums meters and held MIDI without inferred VST3 voice counts");
    let kit = &report.instruments[&mix.drums];
    let library =
        unsafe { libloading::Library::new(kit.module.join("Contents/MacOS/Test")) }.unwrap();
    let setups =
        unsafe { library.get::<extern "system" fn() -> u32>(b"DivaFixtureSetups") }.unwrap();
    let processes =
        unsafe { library.get::<extern "system" fn() -> u32>(b"DivaFixtureProcesses") }.unwrap();
    let expected = (0..160)
        .map(|i| [signals(i).into_iter().sum::<f32>(); 2])
        .collect::<Vec<_>>();
    for block in [1, 17, 64, 127, 128, 160] {
        let start = (setups(), processes());
        let mut player = live(scan, p);
        player.play();
        let mut samples = vec![[f32::NAN; 2]; 160];
        for chunk in samples.chunks_mut(block) {
            player.read(chunk).unwrap();
        }
        assert_eq!(samples, expected, "live block {block}");
        assert_eq!(setups() - start.0, 1, "one instance for every return");
        let calls: usize = samples
            .chunks(block)
            .map(|c| c.len().div_ceil(diva_engine::BLOCK))
            .sum();
        assert_eq!(
            processes() - start.1,
            calls as u32,
            "one call per render block"
        );
        let mut offline = Offline::with_instruments(
            p,
            &report.paths,
            &report.instruments,
            48000,
            at(0),
            at(160),
            0.,
        )
        .unwrap();
        for chunk in samples.chunks_mut(block) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(samples, expected, "offline block {block}");
    }

    let mut player = live(scan, p);
    player.play();
    assert_eq!(run(&mut player, 7), expected[..7]);
    player.seek(at(96));
    assert_eq!(
        run(&mut player, 45),
        [[0.; 2]; 45],
        "seek releases held notes without late attacks"
    );
    player.stop();
    player.audition(mix.oscillator, 61, 64);
    assert_eq!(run(&mut player, 65), [[32. / 127.; 2]; 65]);
    player.release();
    assert_eq!(run(&mut player, 64), [[0.; 2]; 64]);
    let mut looped = p.clone();
    looped.loop_range = diva_domain::LoopRange {
        enabled: true,
        start: at(0),
        end: at(100),
    };
    let mut player = live(scan, &looped);
    player.play();
    assert_eq!(run(&mut player, 300), expected[..100].repeat(3));

    let mut disabled = p.clone();
    disabled
        .nodes
        .iter_mut()
        .find(|n| n.id == mix.drums)
        .unwrap()
        .disabled = true;
    let before = (setups(), processes());
    for available in [&Instruments::new(), &report.instruments] {
        let mut player = Live::prepare(&disabled, &PatchPaths::new(), available, 48000).unwrap();
        player.audition(mix.oscillator, 60, 127);
        assert_eq!(run(&mut player, 1), [[0.; 2]]);
        player.play();
        assert_eq!(run(&mut player, 160), [[0.; 2]; 160]);
    }
    assert_eq!(before, (setups(), processes()), "Disable skips plugin code");
    let mut muted = p.clone();
    muted
        .nodes
        .iter_mut()
        .find(|n| n.id == mix.drums)
        .unwrap()
        .controls
        .insert(Param::Mute, 1.);
    let mut player = live(scan, &muted);
    player.play();
    assert_eq!(run(&mut player, 160), [[0.; 2]; 160]);
    assert!(Live::prepare(p, &PatchPaths::new(), &Instruments::new(), 48000).is_err());
    eprintln!(
        "Verified VST3 processing counts, offsets, held notes, seek, loop, live audition and silent outputs"
    );
}

pub(super) fn workers(scan: &Scan) {
    use core_foundation_sys::runloop::{CFRunLoopRunInMode, kCFRunLoopDefaultMode};
    use std::{
        sync::atomic::Ordering::Relaxed,
        time::{Duration, Instant},
    };
    let mix = Mix::new(scan);
    let scan = catalog(scan);
    let worker = std::thread::spawn(move || {
        let mut files = ProjectFiles::scratch();
        files.set_vst_scan(Arc::clone(&scan));
        let p = &mix.project;
        let mut player = live(&scan, p);
        let mut frames = [[0.; 2]; 160];
        let before = super::HEAP_CALLS.load(Relaxed);
        player.play();
        player.read(&mut frames).unwrap();
        player.stop();
        assert_eq!(
            super::HEAP_CALLS.load(Relaxed),
            before,
            "Rust host heap calls while playing the three-return graph"
        );
        assert_eq!(wave(&files, p, 0, 160, 48000), frames);
    });
    let started = Instant::now();
    while !worker.is_finished() && started.elapsed() < Duration::from_secs(10) {
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, 1);
        }
    }
    assert!(
        worker.is_finished(),
        "a worker failed to prepare the live or offline graph on the main queue"
    );
    worker.join().unwrap();
    // Drain queued control-object releases before isolated allocation measurements.
    unsafe {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.02, 0);
    }
    eprintln!(
        "Verified worker preparation, live and WAV parity and allocation-free Rust processing"
    );
}

pub(super) fn latency() {
    // Use the fixture variant with a three-frame Pulse and mono Overheads.
    let temp = tempfile::tempdir().unwrap();
    super::build_bundle(
        temp.path(),
        "Parallel",
        &["--features", "instrument-timing"],
    );
    let scan = super::scan(&[temp.path().into()], super::PROBE_TIMEOUT);
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(&scan));
    let mix = Mix::new(&scan);
    delayed_timeline(&scan, &files);
    disabled_latency(&scan, &files);
    audition_drain(&scan);
    let mut excessive = mix.project.clone();
    for _ in 0..15 {
        let silent = Node::new(NodeKind::Instrument, "Other", 0., 0.);
        excessive
            .connections
            .push(Connection::new(&silent, Port::Out, excessive.master(), 0));
        excessive.nodes.push(silent);
    }
    let report = files.check(&excessive);
    let too_large = Live::prepare(&excessive, &report.paths, &report.instruments, 192000)
        .err()
        .map(|e| e.to_string());
    let refused = scan
        .bind_instrument(&scan.classes[3].class.id, Id::new(), 48000, 128)
        .err();
    assert!(
        too_large.as_ref().is_some_and(|s| s.contains("128 MiB"))
            && refused.as_ref().is_some_and(|s| s.contains("latency")),
        "excessive aggregate delay and invalid plugin report must both fail, got {too_large:?}, {refused:?}"
    );
    let mono = mix.solo(2);
    let overheads = &mono
        .node(mix.drums)
        .unwrap()
        .vst_instrument
        .as_ref()
        .unwrap()
        .outputs[2];
    assert_eq!(overheads.channels, 1);
    let sample = wave(&files, &mono, 0, 120, 48000)[93];
    assert_eq!(sample, [16. / 127. * std::f32::consts::FRAC_1_SQRT_2; 2]);

    let mut project = mix.project;
    project.patterns[0].notes = vec![Note::new(60, at(8), at(10), 127)];
    project.patterns[1].notes.clear();
    let pulse = Node::new(NodeKind::Instrument, "Delayed", 480., 400.);
    let id = pulse.id;
    let bind = scan
        .bind_instrument(&scan.classes[0].class.id, id, 48000, 128)
        .unwrap();
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::Compound(vec![Command::AddNode(pulse), bind]))
        .unwrap();
    let p = session.project();
    let pulse = p.node(id).unwrap();
    let midi = Connection::new(p.node(mix.oscillator).unwrap(), Port::Out, pulse, 0);
    let main = pulse.output_ports().next().unwrap();
    let send = Connection::new(pulse, main, p.master(), 0);
    session
        .execute(Command::Compound(vec![
            Command::Connect(midi),
            Command::Connect(send),
        ]))
        .unwrap();
    let p = session.project();
    let mut player = live(&scan, p);
    player.play();
    let mut expected = [[0.; 2]; 28];
    expected[11..21].fill([1.; 2]);
    assert_eq!(
        run(&mut player, 28),
        expected,
        "both feeds arrive at technical latency"
    );
    player.seek(at(8));
    assert_eq!(run(&mut player, 4), [[0.; 2], [0.; 2], [0.; 2], [1.; 2]]);
    player.seek(at(15));
    assert_eq!(
        run(&mut player, 4),
        [[0.; 2]; 4],
        "clear both halves of a delayed pair on seek"
    );

    let full = wave(&files, p, 0, 24, 48000);
    assert_eq!(
        full,
        expected[3..27],
        "offline rendering must trim technical latency"
    );
    assert_eq!(
        wave(&files, p, 8, 17, 48000),
        [[1.; 2]; 9],
        "release after selection then drain alignment"
    );
    let report = files.check(p);
    for block in [1, 2, 3, 7, 128] {
        let mut offline = Offline::with_instruments(
            p,
            &report.paths,
            &report.instruments,
            48000,
            at(8),
            at(10),
            2. / 48000.,
        )
        .unwrap();
        let mut out = [[0.; 2]; 4];
        for chunk in out.chunks_mut(block) {
            assert_eq!(offline.read(chunk).unwrap(), chunk.len());
        }
        assert_eq!(
            out,
            [[1.; 2], [1.; 2], [0.; 2], [0.; 2]],
            "shorter than latency, block {block}"
        );
    }

    session.execute(Command::SetDisabled(id, true)).unwrap();
    let mut player = live(&scan, session.project());
    player.play();
    assert_eq!(
        run(&mut player, 12)[8],
        [0.5; 2],
        "disabled instrument adds no latency to its healthy peer"
    );
    eprintln!(
        "Verified mono panning, live parallel alignment and trimmed full, selected and short WAV ranges"
    );
    live_score_changes(&scan);
    independent_onsets(&scan, &files);
}
fn timing_project(scan: &Scan, delayed: bool, at_frame: i64, length: i64) -> (Project, Id, Id) {
    let (mut project, instrument) = bound(scan, usize::from(!delayed));
    project.bpm = 120.;
    let oscillator = Node::new(NodeKind::Oscillator, "Test", 0., 0.);
    let mut pattern = Pattern::new("Time", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, at(at_frame), at(length), 127));
    project
        .placements
        .push(Placement::new(oscillator.id, &pattern, Time::ZERO));
    project.patterns.push(pattern);
    project.connections.truncate(1);
    let send = project.connections[0].id;
    let midi = Connection::new(&oscillator, Port::Out, project.node(instrument).unwrap(), 0);
    project.connections.push(midi);
    project.nodes.push(oscillator);
    (project, instrument, send)
}

fn delayed_timeline(scan: &Scan, files: &ProjectFiles) {
    use diva_domain::Target;
    let mut mismatches = vec![];
    let mut check = |label, observed: &[[f32; 2]], expected: &[[f32; 2]]| {
        if observed != expected {
            let frame = observed
                .iter()
                .zip(expected)
                .position(|(a, b)| a != b)
                .unwrap();
            eprintln!(
                "{label} first mismatch at {frame}, got {:?}, expected {:?}",
                observed[frame], expected[frame]
            );
            mismatches.push(label);
        }
    };
    for scenario in [
        "Mute",
        "Pan",
        "Tap",
        "Send",
        "Master",
        "Effect",
        "Click",
        "Loop",
        "Short loop",
        "Tail",
    ] {
        let project = |delayed| {
            let (onset, length) = match scenario {
                "Loop" => (97, 3),
                "Short loop" => (9, 1),
                "Tail" => (95997, 3),
                _ => (8, 10),
            };
            let (mut p, id, send) = timing_project(scan, delayed, onset, length);
            let (target, value) = match scenario {
                "Click" => {
                    p.metronome.enabled = true;
                    return p;
                }
                "Loop" | "Short loop" => {
                    p.loop_range = diva_domain::LoopRange {
                        enabled: true,
                        start: at(if scenario == "Loop" { 0 } else { 8 }),
                        end: at(if scenario == "Loop" { 100 } else { 10 }),
                    };
                    (Target::Node(id, Param::Mute), 1.)
                }
                "Tail" => {
                    p.length = Time::ONE;
                    p.loop_range.end = Time::ONE;
                    return p;
                }
                "Mute" => (Target::Node(id, Param::Mute), 1.),
                "Pan" => (Target::Node(id, Param::Pan), 100.),
                "Tap" => {
                    p.nodes
                        .iter_mut()
                        .find(|n| n.id == id)
                        .unwrap()
                        .controls
                        .insert(Param::Volume, -12.);
                    (Target::Connection(send, Param::Tap), 1.)
                }
                "Send" => (Target::Connection(send, Param::Send), -12.),
                "Master" => (Target::Node(p.master().id, Param::Volume), -12.),
                "Effect" => {
                    let fx = Node::new(NodeKind::Effect(Effect::Saturator), "Effect", 0., 0.);
                    let target = Target::Node(fx.id, Param::Bypass);
                    p.connections[0].to = fx.id;
                    p.connections
                        .push(Connection::new(&fx, Port::Out, p.master(), 0));
                    p.nodes.push(fx);
                    (target, 1.)
                }
                _ => unreachable!(),
            };
            let mut session = Session::new(p).unwrap();
            session
                .execute(Command::Compound(vec![
                    Command::AddCurve(target),
                    Command::SetPoint(target, at(if scenario == "Loop" { 100 } else { 10 }), value),
                ]))
                .unwrap();
            session.project().clone()
        };
        let (direct, delayed) = (project(false), project(true));
        let render = |p: &Project, frames: usize| {
            let mut player = live(scan, p);
            if scenario == "Tail" {
                player.seek(at(95990));
            }
            player.play();
            run(&mut player, frames)
        };
        let expected = render(&direct, 300);
        let shifted = render(&delayed, 303);
        check(scenario, &shifted[..3], &[[0.; 2]; 3]);
        check(scenario, &shifted[3..], &expected);
        if !matches!(scenario, "Click" | "Loop" | "Short loop" | "Tail") {
            for (start, end) in [(0, 28), (8, 11)] {
                check(
                    scenario,
                    &wave(files, &delayed, start, end, 48000),
                    &wave(files, &direct, start, end, 48000),
                );
            }
        }
    }
    assert!(mismatches.is_empty(), "Timing discrepancies {mismatches:?}");
    eprintln!("Verified delayed automation, click, loops and end-of-song drain");
}

pub(super) fn failed_block() {
    use diva_engine::Fault;
    let temp = tempfile::tempdir().unwrap();
    super::build_bundle(
        temp.path(),
        "Failure",
        &["--features", "instrument-failure"],
    );
    let scan = super::scan(&[temp.path().into()], super::PROBE_TIMEOUT);
    let mut stale = Vec::new();
    for (pitch, length, fault) in [(60, 12000, Fault::NonFinite), (63, 1, Fault::Vst)] {
        let (mut project, _, _) = timing_project(&scan, false, 0, length);
        project.patterns[0].notes[0].pitch = pitch;
        let mut player = live(&scan, &project);
        player.play();
        let mut block = [[1.; 2]; 4];
        assert_eq!(player.read(&mut block), Err(fault));
        assert_eq!(block, [[0.; 2]; 4]);
        assert!(!player.active());
        player.seek(Time::new(1, 2));
        player.play();
        let after = run(&mut player, 4);
        if after != [[0.; 2]; 4] {
            stale.push((pitch, after));
        }
        player.seek(Time::ZERO);
        assert_eq!(run(&mut player, 1), [[0.5; 2]]);
    }
    assert!(
        stale.is_empty(),
        "Drums retained a failed attack after seek {stale:?}"
    );
    eprintln!(
        "Verified release of failed Drums attacks after nonfinite samples and partial event delivery"
    );
}

fn disabled_latency(scan: &Scan, files: &ProjectFiles) {
    let (project, first, _) = timing_project(scan, false, 0, 1000);
    let oscillator = project.placements[0].oscillator;
    let mut session = Session::new(project).unwrap();
    let mut additional = Vec::new();
    for _ in 0..5 {
        let drums = Node::new(NodeKind::Instrument, "Drums", 0., 0.);
        let id = drums.id;
        let bind = scan
            .bind_instrument(&scan.classes[1].class.id, id, 48000, 128)
            .unwrap();
        session
            .execute(Command::Compound(vec![Command::AddNode(drums), bind]))
            .unwrap();
        let p = session.project();
        let drums = p.node(id).unwrap();
        let mut routes = vec![Command::Connect(Connection::new(
            p.node(oscillator).unwrap(),
            Port::Out,
            drums,
            0,
        ))];
        routes.extend(
            drums
                .output_ports()
                .map(|port| Command::Connect(Connection::new(drums, port, p.master(), 0))),
        );
        session.execute(Command::Compound(routes)).unwrap();
        additional.push(id);
    }
    let cables = session.project().connections.clone();
    for count in 0..=5 {
        if count > 0 {
            session
                .execute(Command::SetDisabled(additional[count - 1], true))
                .unwrap();
        }
        let p = session.project();
        let report = files.check(p);
        assert!(report.is_ready());
        assert_eq!(report.instruments.len(), 6 - count);
        assert_eq!(p.connections, cables);
        let mut audio = [[0.; 2]; 8];
        let status =
            diva_engine::AudioStatus::render_fixture(p, &report.instruments, 192000, &mut audio)
                .unwrap_or_else(|e| panic!("Drums with {count} disabled could not prepare {e}"));
        assert!(status.error.is_none());
        assert_eq!(status.midi[&oscillator].len(), 1);
        assert_eq!(audio, [[0.5 * (6 - count) as f32; 2]; 8]);
        for cable in p.connections.iter().filter(|c| c.to == p.master().id) {
            let peaks = status.signals[&cable.id].peak_db;
            if additional[..count].contains(&cable.from) {
                assert_eq!(peaks, [f32::NEG_INFINITY; 2]);
            } else if cable.from == first {
                assert!(peaks.iter().all(|v| v.is_finite()));
            }
        }
    }
    eprintln!(
        "Verified all fifteen disabled Drums routes preserve routing and publish silence without using the delay budget"
    );
}

fn audition_drain(scan: &Scan) {
    let (project, _, _) = timing_project(scan, true, 8, 10);
    let source = project.placements[0].oscillator;
    let mut player = live(scan, &project);
    player.audition(source, 60, 127);
    assert_eq!(run(&mut player, 2), [[0.; 2]; 2]);
    player.release();
    assert_eq!(run(&mut player, 4), [[0.; 2], [0.5; 2], [0.5; 2], [0.; 2]]);
    assert!(!player.active());
    player.audition(source, 60, 127);
    let duration = 48000 * 380 / 1000;
    let samples = run(&mut player, duration + 5);
    assert_eq!(samples[..3], [[0.; 2]; 3]);
    assert!(samples[3..duration + 3].iter().all(|s| *s == [0.5; 2]));
    assert_eq!(samples[duration + 3..], [[0.; 2]; 2]);
    assert!(!player.active());
    player.audition(source, 60, 127);
    assert_eq!(run(&mut player, 2), [[0.; 2]; 2]);
    player.release();
    player.stop();
    assert_eq!(run(&mut player, 5), [[0.; 2]; 5]);
    eprintln!("Verified delayed audition expiry, early release and immediate Stop");
}

fn independent_onsets(scan: &Scan, files: &ProjectFiles) {
    use diva_domain::{Curve, Point, Target};
    let exact = |t| Time::new(t, 960_000);
    let mut failures = Vec::new();
    for peer in ["none", "display", "disabled", "parallel"] {
        let (mut project, first, send) = timing_project(scan, true, 10, 1);
        let note = &mut project.patterns[0].notes[0];
        note.start = exact(104);
        note.duration = exact(2);
        let oscillator = Node::new(NodeKind::Oscillator, "Earlier", 0., 0.);
        let source = oscillator.id;
        if peer != "none" {
            let mut pattern = Pattern::new("Earlier", Time::ONE);
            pattern.notes.push(Note::new(61, exact(96), exact(2), 64));
            project
                .placements
                .push(Placement::new(source, &pattern, Time::ZERO));
            project.patterns.push(pattern);
            project.nodes.push(oscillator);
        }
        if matches!(peer, "disabled" | "parallel") {
            let pulse = Node::new(NodeKind::Instrument, "Peer", 0., 0.);
            let id = pulse.id;
            let bind = scan
                .bind_instrument(&scan.classes[0].class.id, id, 48000, 128)
                .unwrap();
            let mut session = Session::new(project).unwrap();
            session
                .execute(Command::Compound(vec![Command::AddNode(pulse), bind]))
                .unwrap();
            project = session.project().clone();
            let pulse = project.node(id).unwrap();
            let port = pulse.output_ports().next().unwrap();
            project.connections.extend([
                Connection::new(project.node(source).unwrap(), Port::Out, pulse, 0),
                Connection::new(pulse, port, project.master(), 0),
            ]);
            project
                .nodes
                .iter_mut()
                .find(|n| n.id == id)
                .unwrap()
                .disabled = peer == "disabled";
            // At 60 BPM only the earlier source is before this switch.
            let mut mute = Curve::new(Target::Node(id, Param::Mute), 0.);
            mute.points.push(Point::new(exact(100), 1.));
            project.curves.push(mute);
        }
        for control in ["mute", "send", "branch"] {
            let mut p = project.clone();
            let target = match control {
                "mute" => Target::Node(first, Param::Mute),
                "send" => Target::Connection(send, Param::Send),
                _ => {
                    let blender = Node::new(NodeKind::Blender, "Branch", 0., 0.);
                    p.connections[0].to = blender.id;
                    let cable = Connection::new(&blender, Port::Out, p.master(), 0);
                    let id = cable.id;
                    p.nodes.push(blender);
                    p.connections.push(cable);
                    Target::Connection(id, Param::Send)
                }
            };
            let mut curve = Curve::new(target, 0.);
            let before = if control == "mute" { 1. } else { -12. };
            curve.points[0].value = before;
            if control != "mute" {
                curve.points.push(Point::new(exact(104), before));
            }
            curve.points.push(Point::new(exact(104), 0.));
            p.curves.push(curve);
            if peer == "display" && control == "mute" {
                let report = files.check(&p);
                let status = diva_engine::AudioStatus::render_fixture(
                    &p,
                    &report.instruments,
                    48000,
                    &mut [[0.; 2]; 11],
                )
                .unwrap();
                assert_eq!(status.midi[&source][0].pitch, 61);
            }
            let mut player = live(scan, &p);
            player.play();
            assert_eq!(run(&mut player, 11), [[0.; 2]; 11]);
            p.bpm = 60.;
            player.refresh_fixture(&p).unwrap();
            let after = run(&mut player, 6);
            let mut expected = [[0.; 2]; 6];
            expected[2] = [if peer == "parallel" {
                0.5 + 32. / 127.
            } else {
                0.5
            }; 2];
            if after != expected {
                failures.push((peer, control, after));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "Pulse independent retimed controls {failures:?}"
    );
    eprintln!(
        "Verified independent Pulse control positions after tempo edits with disconnected, disabled and parallel sources"
    );
}

fn live_score_changes(scan: &Scan) {
    use diva_domain::{Curve, Point, Target};
    let mut failures = Vec::new();
    for looping in [true, false] {
        let end = if looping { 100 } else { 96000 };
        let (mut project, _, _) = timing_project(scan, true, end - 4, 3);
        project.length = Time::ONE;
        project.loop_range = diva_domain::LoopRange {
            enabled: looping,
            start: Time::ZERO,
            end: at(end),
        };
        let mut player = live(scan, &project);
        player.play();
        assert!(
            run(&mut player, end as usize - 1)
                .iter()
                .all(|s| *s == [0.; 2])
        );
        project.bpm = 240.;
        player.refresh_fixture(&project).unwrap();
        let rendered = run(&mut player, 5);
        let expected = [[0.5; 2], [0.5; 2], [0.5; 2], [0.; 2], [0.; 2]];
        if rendered != expected || player.active() != looping {
            failures.push(format!(
                "tempo rounded to boundary {end}, loop {looping}, got {rendered:?}"
            ));
        }
    }

    for (start, elapsed) in [(0, 1), (8, 1), (8, 2)] {
        let (mut project, instrument, _) = timing_project(scan, true, start, 12);
        let target = Target::Node(instrument, Param::Volume);
        let mut curve = Curve::new(target, 0.);
        let jump = at(start + elapsed);
        curve
            .points
            .extend([Point::new(jump, 0.), Point::new(jump, -20.)]);
        curve.override_value = Some(-6.);
        project.curves.push(curve);
        let mut player = live(scan, &project);
        player.seek(at(start));
        player.play();
        assert!(
            run(&mut player, elapsed as usize)
                .iter()
                .all(|s| *s == [0.; 2])
        );
        project.curves[0].override_value = None;
        player.refresh_fixture(&project).unwrap();
        let output = run(&mut player, 5);
        let from = 10_f32.powf(-6. / 20.);
        for (i, sample) in output.iter().enumerate() {
            let expected = if i < 3 - elapsed as usize {
                0.
            } else if i < 3 {
                0.5 * (from + (1. - from) * i as f32 / 3.)
            } else {
                0.05
            };
            if sample.iter().any(|v| (v - expected).abs() > 1e-6) {
                failures.push(format!("start {start}, elapsed {elapsed}, sample {i} expected {expected}, got {sample:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "live score changes {failures:#?}");
    eprintln!(
        "Verified native Pulse clock changes at loop and song boundaries and gain returns during preroll"
    );
}

pub(super) fn parameter_project(scan: &Scan) {
    use diva_domain::{Command, Session, Target};
    let mix = Mix::new(scan);
    let mut project = mix.solo(0);
    let first = mix.drums;
    let first_route = project
        .connections
        .iter()
        .find(|c| c.from == first)
        .unwrap()
        .clone();
    let midi = project
        .connections
        .iter()
        .find(|c| c.to == first)
        .unwrap()
        .clone();
    let peer = Node::new(NodeKind::Instrument, "Peer kit", 0., 0.);
    let second = peer.id;
    let class = &scan.classes[1].class.id;
    let (bind, bindings) = scan
        .bind_instrument_with_parameters(class, second, 48_000, 128)
        .unwrap();
    let Command::BindVstInstrument(_, ref layout, _) = bind else {
        unreachable!()
    };
    let second_port = Port::VstBus(layout.outputs[0].id);
    let source = project.node(midi.from).unwrap().clone();
    let destination = project.node(first_route.to).unwrap().clone();
    project.nodes.push(peer.clone());
    let a = Target::Vst3(first, 7);
    let b = Target::Vst3(second, 7);
    let mut session = Session::new(project).unwrap();
    session
        .execute(Command::Compound(vec![
            bind,
            Command::ConfigureVstParameters(first, bindings.clone()),
            Command::ConfigureVstParameters(second, bindings),
            Command::Connect(Connection::new(&source, Port::Out, &peer, 0)),
            Command::Connect(Connection::new(
                &peer,
                second_port,
                &destination,
                first_route.input,
            )),
            Command::SetValue(a, 0.25),
            Command::SetValue(b, 0.1),
            Command::AddCurve(a),
            Command::SetPoint(a, at(3), 0.75),
        ]))
        .unwrap();

    let mut player = live(scan, session.project());
    player.play();
    let current = run(&mut player, 4);
    let near = |frame: [f32; 2], expected: f32| {
        assert!(
            frame
                .into_iter()
                .all(|sample| (sample - expected).abs() < 0.00001),
            "{frame:?} differs from {expected}"
        );
    };
    near(current[0], 0.);
    near(current[3], 0.85);
    session.execute(Command::SetValue(a, 0.2)).unwrap();
    player.refresh_fixture(session.project()).unwrap();
    near(run(&mut player, 1)[0], 0.3);
    assert!(session.undo());
    player.refresh_fixture(session.project()).unwrap();
    near(run(&mut player, 1)[0], 0.85);
    assert!(session.redo());
    player.refresh_fixture(session.project()).unwrap();
    near(run(&mut player, 1)[0], 0.3);
    session.execute(Command::ResumeAutomation(Some(a))).unwrap();
    player.refresh_fixture(session.project()).unwrap();
    near(run(&mut player, 1)[0], 0.85);
    assert_eq!(session.project().value(b, Time::ZERO), Some(0.1));

    let tmp = tempfile::tempdir().unwrap();
    let mut copy = ProjectFiles::scratch();
    copy.set_vst_scan(catalog(scan));
    copy.save_as(session.project(), tmp.path(), "Edited fixture")
        .unwrap();
    let moved = tmp.path().join("Relocated.diva");
    std::fs::rename(copy.root().unwrap(), &moved).unwrap();
    let (mut reopened, project) = ProjectFiles::open(&moved).unwrap();
    reopened.set_vst_scan(catalog(scan));
    let native_wave = wave(&reopened, &project, 0, 8, 48_000);
    let mut playback = live(scan, &project);
    playback.play();
    assert_eq!(native_wave, run(&mut playback, 8));
    near(native_wave[3], 0.85);
    eprintln!(
        "Verified independent VST3 automation, history and relocated Save As playback/export"
    );
}

pub(super) fn midi_expression(scan: &Scan) {
    use diva_domain::{ExpressionLane as Lane, ExpressionPoint, Target};
    let (mut project, instrument) = bound(scan, 0);
    project.bpm = 120.;
    let oscillator = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let mut pattern = Pattern::new("Performance", Time::ONE);
    pattern.notes.push(Note::new(60, Time::ZERO, at(12), 127));
    pattern.expression = [
        (Lane::Sustain, 0, 127),
        (Lane::PitchBend, 3, 16_383),
        (Lane::Modulation, 5, 127),
        (Lane::ChannelPressure, 7, 127),
        (Lane::NotePressure(60), 8, 127),
        (Lane::PitchBend, 15, 8192),
        (Lane::Sustain, 18, 0),
    ]
    .map(|(lane, frame, value)| ExpressionPoint {
        lane,
        time: at(frame),
        value,
    })
    .to_vec();
    project
        .placements
        .push(Placement::new(oscillator.id, &pattern, Time::ZERO));
    project.patterns.push(pattern);
    project.connections.push(Connection::new(
        &oscillator,
        Port::Out,
        project.node(instrument).unwrap(),
        0,
    ));
    project.nodes.push(oscillator);
    let (_, inventory) = scan
        .bind_instrument_with_parameters(&scan.classes[0].class.id, instrument, 48_000, 128)
        .unwrap();
    let mut lifecycle = Session::new(project).unwrap();
    lifecycle
        .execute(Command::Compound(vec![
            Command::ConfigureVstParameters(instrument, inventory),
            Command::SetValue(Target::Vst3(instrument, 7), 0.25),
        ]))
        .unwrap();
    let project = lifecycle.project().clone();
    let instruments = [(instrument, scan.classes[0].clone())].into();
    let mut player =
        diva_engine::Live::prepare(&project, &Default::default(), &instruments, 48_000).unwrap();
    player.play();
    let mut audio = [[0.; 2]; 32];
    player.read(&mut audio).unwrap();
    for (frame, value) in [
        (0, 0.625),
        (2, 0.625),
        (3, 0.875),
        (5, 1.375),
        (7, 1.875),
        (8, 2.375),
        (12, 2.375),
        (15, 2.125),
        (17, 2.125),
        (18, 0.),
    ] {
        assert_eq!(audio[frame], [value * 0.5; 2], "frame {frame}");
    }
    player.seek(at(10));
    let mut after_seek = [[1.; 2]; 16];
    player.read(&mut after_seek).unwrap();
    assert_eq!(after_seek, [[0.; 2]; 16]);
    player.stop();
    player.play();
    assert_eq!(run(&mut player, 32), audio);

    let missing = diva_vst3::Instruments::new();
    assert!(matches!(
        diva_engine::Live::prepare(&project, &Default::default(), &missing, 48_000),
        Err(diva_engine::EngineError::Dependency(_))
    ));
    lifecycle
        .execute(Command::SetDisabled(instrument, true))
        .unwrap();
    let disabled = lifecycle.project();
    let mut silent =
        diva_engine::Live::prepare(disabled, &Default::default(), &missing, 48_000).unwrap();
    silent.play();
    assert_eq!(run(&mut silent, 32), [[0.; 2]; 32]);
    assert_eq!(
        disabled.vst_requirement(instrument),
        project.vst_requirement(instrument)
    );
    assert_eq!(
        disabled.value(Target::Vst3(instrument, 7), Time::ZERO),
        Some(0.25)
    );
    lifecycle
        .execute(Command::SetDisabled(instrument, false))
        .unwrap();
    assert_eq!(lifecycle.project(), &project);
    let mut restored = diva_engine::Live::prepare(
        lifecycle.project(),
        &Default::default(),
        &instruments,
        48_000,
    )
    .unwrap();
    restored.play();
    assert_eq!(run(&mut restored, 32), audio);

    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog(scan));
    let dir = tempfile::tempdir().unwrap();
    files.save_as(&project, dir.path(), "Expression").unwrap();
    let (mut reopened, reopened_project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    reopened.set_vst_scan(catalog(scan));
    assert_eq!(project, reopened_project);
    assert_eq!(wave(&reopened, &reopened_project, 0, 32, 48_000), audio);
    // A native pedal must lift at a phrase handoff before the new phrase
    // engages it again. The fixture retains notes on its own pedal mapping.
    let mut handoff = project.clone();
    handoff.placements[0].duration = at(16);
    handoff.patterns[0]
        .expression
        .retain(|p| p.lane == Lane::Sustain && p.time == Time::ZERO);
    let mut second = Pattern::new("Pedal handoff", Time::ONE);
    second.expression.push(ExpressionPoint {
        lane: Lane::Sustain,
        time: Time::ZERO,
        value: 127,
    });
    let source = handoff.placements[0].oscillator;
    handoff
        .placements
        .push(Placement::new(source, &second, at(16)));
    handoff.patterns.push(second);
    let mut player =
        diva_engine::Live::prepare(&handoff, &Default::default(), &instruments, 48_000).unwrap();
    player.play();
    let mut handoff_audio = [[0.; 2]; 32];
    player.read(&mut handoff_audio[..17]).unwrap();
    player.read(&mut handoff_audio[17..]).unwrap();
    assert_eq!(handoff_audio[15], [0.3125; 2]);
    assert_eq!(handoff_audio[16..], [[0.; 2]; 16]);
    eprintln!(
        "Verified VST3 expression delivery, sustain, pedal handoff, seek, Stop, reactivation, reopen and matching WAV output"
    );
}
