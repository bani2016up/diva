//! End-to-end tests with a real stereo endpoint. Capture no desktop, user files or microphone data.
use super::*;
use diva_domain::{Connection, Node, Note, Pattern, Placement, Port, Project};
use diva_library::Library;

mod editing;

fn with_virtual_output(mut s: Workspace) -> Window {
    let output = list_devices()
        .unwrap()
        .into_iter()
        .find(|d| d.name == "BlackHole 2ch")
        .expect("BlackHole 2ch must be available");
    s.connect_audio(DeviceSettings {
        id: Some(output.id),
        ..Default::default()
    });
    let config = HeadlessStepperConfig::default().scale(2.).fps(30.);
    let mut window = application()
        .with_state(s)
        .headless_stepper(config)
        .unwrap();
    await_status(&mut window, 8., |s| {
        s.status.device.is_some() && s.files.ready() && !s.files.active_modal()
    });
    let device = window.state().status.device.as_ref().unwrap();
    assert_eq!(device.name, "BlackHole 2ch");
    eprintln!(
        "OUTPUT {} {} Hz {}ch {} {} frames",
        device.name, device.rate, device.channels, device.format, device.buffer
    );
    window
}

fn await_status(window: &mut Window, seconds: f64, mut ready: impl FnMut(&Workspace) -> bool) {
    let deadline = Instant::now() + Duration::from_secs_f64(seconds);
    loop {
        window.step_frame().unwrap();
        let s = window.state();
        assert!(s.status.error.is_none(), "{:?}", s.status.error);
        if ready(s) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out at bar {:?} with {:?}",
            s.transport.cursor,
            s.notice
        );
        std::thread::sleep(Duration::from_millis(16));
    }
}

// D4 and D7 phrase at 120 BPM. The placement IDs differ, the two readings share their source.
fn phrase() -> (Workspace, Id) {
    let mut p = Project::new("Delivery phrase");
    p.bpm = 120.;
    p.length = Time::bars(2);
    p.loop_range.end = p.length;
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let inst = Node::new(NodeKind::Instrument, "Instrument", 780., 0.);
    let mut pattern = Pattern::new("Piano", Time::ONE);
    pattern.notes.extend([
        Note::new(60, Time::ZERO, Time::new(1, 4), 100),
        Note::new(64, Time::new(1, 2), Time::new(1, 2), 80),
    ]);
    for start in [Time::ZERO, Time::ONE] {
        p.placements.push(Placement::new(osc.id, &pattern, start));
    }
    p.patterns.push(pattern);
    p.connections.extend([
        Connection::new(&osc, Port::Out, &inst, 0),
        Connection::new(&inst, Port::Out, p.master(), 0),
    ]);
    let source = osc.id;
    let voice = inst.id;
    p.nodes.extend([osc, inst]);
    let mut s = Workspace::for_project(p);
    s.files.registry = Library::bundled().unwrap().into();
    s.assign_sound(crate::files::PatchTarget::Existing(voice), "glass-keys");
    (s, source)
}

#[test]
#[ignore = "uses the local BlackHole 2ch device and Metal for the two-bar D7 phrase"]
fn play_the_delivery_phrase() {
    let (s, source) = phrase();
    let mut window = with_virtual_output(s);
    assert_eq!(window.state().files.dependencies.paths.len(), 1);
    press(window.runtime_mut(), &format!("fit-node-{source}"));
    window.step_frame().unwrap();
    for index in 0..6 {
        probe_entry(&mut window, source, index);
    }
    callbacks(window.state());
    let then = Instant::now();
    press(window.runtime_mut(), "play");
    let mut attacks = Vec::new();
    let mut moved = false;
    await_status(&mut window, 8., |s| {
        moved |= s.status.playing && s.status.position > 0.;
        if let Some(notes) = s.status.midi.get(&source) {
            for event in notes {
                let key = (
                    event.pitch,
                    event.velocity,
                    (event.start * 4.).round() as i32,
                );
                if attacks.last() != Some(&key) {
                    attacks.push(key);
                }
            }
        }
        moved && !s.status.playing
    });
    let elapsed = then.elapsed().as_secs_f64();
    let timings = callbacks(window.state());
    eprintln!(
        "D7 {attacks:?} in {elapsed:.3}s, {} callbacks {} ms, {} xruns",
        timings.len(),
        distribution(timings.iter().map(|t| t.nanos as f64 / 1e6).collect()),
        window.state().status.xruns
    );
    assert_eq!(
        attacks,
        [(60, 100, 0), (64, 80, 2), (60, 100, 4), (64, 80, 6)]
    );
    assert_eq!(window.state().transport.cursor, Time::bars(2));
    assert!(window.state().status.midi.values().all(Vec::is_empty));

    press(window.runtime_mut(), "loop");
    window.step_frame().unwrap();
    assert!(window.state().project().loop_range.enabled);
    window.update(|s, tx| {
        s.seek(Time::new(15, 8));
        tx.instant()
    });
    window.step_frame().unwrap();
    assert_eq!(window.state().transport.cursor, Time::new(15, 8));
    press(window.runtime_mut(), "play");
    await_status(&mut window, 3., |s| {
        s.status.playing && s.status.position > 1.8
    });
    await_status(&mut window, 3., |s| {
        s.status.playing
            && s.status.position < 0.25
            && s.status
                .midi
                .get(&source)
                .is_some_and(|notes| notes.iter().any(|g| g.pitch == 60))
    });
    press(window.runtime_mut(), "stop");
    await_status(&mut window, 2., |s| {
        !s.status.playing && s.transport.cursor == Time::ZERO
    });
    assert!(window.state().status.midi.values().all(Vec::is_empty));
    window.finish().unwrap();
}

fn probe_entry(window: &mut Window, source: Id, index: usize) {
    callbacks(window.state());
    let start = Instant::now();
    press(window.runtime_mut(), &format!("roll-{source}"));
    let dispatch = start.elapsed().as_secs_f64() * 1000.;
    let mut longest = 0_f64;
    let mut frame = 0.;
    let deadline = Instant::now() + Duration::from_secs(3);
    while window
        .state()
        .status
        .master
        .peak_db
        .iter()
        .all(|d| *d <= -80.)
    {
        let then = Instant::now();
        window.step_frame().unwrap();
        frame = then.elapsed().as_secs_f64() * 1000.;
        longest = longest.max(frame);
        assert!(Instant::now() < deadline, "no observed entry peak {index}");
        std::thread::sleep(Duration::from_millis(5));
    }
    let meter = start.elapsed().as_secs_f64() * 1000. - 5.;
    let peak = window.state().status.master.peak_db;
    assert!(!window.state().status.playing);
    assert_eq!(window.state().project().patterns[0].notes.len(), 3);
    let measured = callbacks(window.state());
    let block = measured
        .iter()
        .find(|t| t.started >= start && t.signal)
        .expect("first non-silent callback");
    let audio = (block.started + Duration::from_nanos(block.nanos) - start).as_secs_f64() * 1000.;
    let bridge = window.state().audio.as_ref().unwrap();
    let updates = std::mem::take(&mut bridge.mail.lock().unwrap().updates);
    let preparation: Vec<_> = updates
        .iter()
        .map(|(a, b)| {
            (
                (a.saturating_duration_since(start).as_secs_f64() * 1000.).round(),
                ((*b - *a).as_secs_f64() * 1000.).round(),
            )
        })
        .collect();
    eprintln!(
        "D7 entry {index} dispatch={dispatch:.2} audio={audio:.2} meter={meter:.2} longest_frame={longest:.2} last_frame={frame:.2} peak={peak:?} worker_intervals={preparation:?}"
    );
    press(window.runtime_mut(), "undo");
    window.step_frame().unwrap();
    press(window.runtime_mut(), "stop");
    await_status(window, 3., |s| {
        !s.status.playing
            && !s.audio.as_ref().unwrap().pending
            && s.status.voices.values().all(|n| *n == 0)
            && s.status.master.peak_db.iter().all(|d| *d <= -80.)
    });
    assert_eq!(window.state().project().patterns[0].notes.len(), 2);
}

#[test]
#[ignore = "full-length First Light through Metal and the BlackHole 2ch virtual endpoint"]
fn full_song() {
    let mut window = with_virtual_output(Workspace::demo("First Light"));
    let fixture = Fixture::new(window.state());
    fixture.set_up(&mut window, Analysis::All, Load::Playback);
    window.runtime_mut().pointer_move(2., 2.);
    let project = window.state().project();
    assert!(!project.loop_range.enabled);
    let length = project.length;
    let start = Instant::now();
    let (rss, cpu) = process();
    let device = window.state().status.device.clone().unwrap();
    let limit = Duration::from_secs_f64(
        60. * project.length.as_f64() * 4. * f64::from(project.meter.beats)
            / f64::from(project.meter.denominator)
            / project.bpm
            + 15.,
    );
    callbacks(window.state());
    let mut samples = vec![rss];
    let mut frames = Vec::new();
    let mut gpu = Vec::new();
    let mut peaks = [f32::NEG_INFINITY; 2];
    let mut max_cables = 0;
    while window.state().status.playing {
        let now = Instant::now();
        let stats = window.step_frame().unwrap();
        frames.push(now.elapsed().as_secs_f64() * 1000.);
        if let Some(ms) = stats.gpu_ms {
            gpu.push(ms);
        }
        let status = &window.state().status;
        max_cables = max_cables.max(status.signals.len());
        peaks[0] = peaks[0].max(status.master.peak_db[0]);
        peaks[1] = peaks[1].max(status.master.peak_db[1]);
        assert!(status.error.is_none());
        assert!(
            start.elapsed() < limit,
            "song stalled at {}",
            status.position
        );
        if start.elapsed().as_secs() >= samples.len() as u64 * 5 {
            let (rss, total) = process();
            eprintln!(
                "PROGRESS {:.1} seconds at bar {:.4} {:.1} MiB {:.1}% CPU",
                start.elapsed().as_secs_f64(),
                status.position,
                rss,
                100. * (total - cpu) / start.elapsed().as_secs_f64()
            );
            samples.push(rss);
        }
        std::thread::sleep(Duration::from_secs_f64(1. / 30.).saturating_sub(now.elapsed()));
    }
    let elapsed = start.elapsed().as_secs_f64();
    let (rss, end_cpu) = process();
    samples.push(rss);
    let timing = callbacks(window.state());
    let misses = timing
        .iter()
        .filter(|t| t.nanos * u64::from(device.rate) > u64::from(t.frames) * 1_000_000_000)
        .count();
    let status = &window.state().status;
    eprintln!(
        "SONG {length:?} bars {elapsed:.3}s {} frames {} ms GPU {} ms, {} callbacks {} ms, {misses} misses {} xruns {} skipped, {:.1}% CPU {} MiB, peaks {peaks:?} dBFS {max_cables} analyzed cables",
        frames.len(),
        distribution(frames),
        distribution(gpu),
        timing.len(),
        distribution(timing.iter().map(|t| t.nanos as f64 / 1e6).collect()),
        status.xruns,
        status.skipped_analysis,
        100. * (end_cpu - cpu) / elapsed,
        distribution(samples)
    );
    assert_eq!(window.state().transport.cursor, length);
    assert!(max_cables > 0 && !timing.is_empty() && peaks.iter().all(|p| p.is_finite()));
    assert_eq!((misses, status.xruns), (0, 0));
    window.finish().unwrap();
}
