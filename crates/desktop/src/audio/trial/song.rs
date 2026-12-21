//! End-to-end tests with a real stereo endpoint. Capture no desktop, user files or microphone data.
use super::*;
use diva_domain::{Connection, Node, Note, Pattern, Placement, Port, Project};
use diva_library::Library;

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
    s.files.library = Some(Library::bundled().unwrap());
    s.assign_sound(voice, "glass-keys");
    (s, source)
}

#[test]
#[ignore = "uses the local BlackHole 2ch device and Metal for the two-bar D7 phrase"]
fn play_the_delivery_phrase() {
    let (s, source) = phrase();
    let mut window = with_virtual_output(s);
    assert_eq!(window.state().files.dependencies.paths.len(), 1);
    press(window.runtime_mut(), &format!("header-{source}"));
    window.step_frame().unwrap();
    let start = Instant::now();
    press(window.runtime_mut(), &format!("roll-{source}"));
    await_status(&mut window, 3., |s| {
        s.status.master.peak_db.iter().any(|d| *d > -80.)
    });
    let entry = start.elapsed().as_secs_f64() * 1000.;
    let peak = window.state().status.master.peak_db;
    assert!(!window.state().status.playing);
    assert_eq!(window.state().project().patterns[0].notes.len(), 3);
    press(window.runtime_mut(), "undo");
    window.step_frame().unwrap();
    press(window.runtime_mut(), "stop");
    await_status(&mut window, 2., |s| {
        !s.status.playing && s.status.voices.values().all(|n| *n == 0)
    });
    assert_eq!(window.state().project().patterns[0].notes.len(), 2);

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
        "D7 entry {entry:.2} ms to observed peak {peak:?} dBFS, {attacks:?} in {elapsed:.3}s, {} callbacks {} ms, {} xruns",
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
