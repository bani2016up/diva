use super::{LIVE, Scan};
use diva_domain::{
    Command, Connection, Id, Node, NodeKind, Note, Param, Pattern, Placement, Project, Session,
    Target, Time,
};
use diva_engine::{Live, Offline};
use diva_storage::{ExportConsent, ExportOptions, ProjectFiles, WaveFormat};
use std::sync::Arc;

fn at(frame: i64) -> Time {
    Time::new(frame, 96000)
}

fn connect(session: &mut Session, from: Id, to: Id) {
    let project = session.project();
    let from = project.node(from).unwrap();
    let to = project.node(to).unwrap();
    let port = from.output_ports().next().unwrap();
    session
        .execute(Command::Connect(Connection::new(from, port, to, 0)))
        .unwrap();
}

fn live(files: &ProjectFiles, project: &Project) -> Live {
    let report = files.check(project);
    assert!(report.is_ready(), "{:?}", report.issues);
    Live::prepare(
        project,
        &report.paths,
        &report.instruments,
        LIVE.sample_rate,
    )
    .unwrap()
}

fn read(player: &mut Live, frames: usize) -> Vec<[f32; 2]> {
    let mut result = vec![[0.; 2]; frames];
    for block in result.chunks_mut(5) {
        player.read(block).unwrap();
    }
    result
}

fn offline(
    files: &ProjectFiles,
    project: &Project,
    first: i64,
    last: i64,
    tail: u32,
) -> Vec<[f32; 2]> {
    let report = files.check(project);
    let mut render = Offline::with_instruments(
        project,
        &report.paths,
        &report.instruments,
        LIVE.sample_rate,
        at(first),
        at(last),
        f64::from(tail) / f64::from(LIVE.sample_rate),
    )
    .unwrap();
    let mut frames = vec![[0.; 2]; render.frames() as usize];
    for chunk in frames.chunks_mut(2) {
        assert_eq!(render.read(chunk).unwrap(), chunk.len());
    }
    assert_eq!(render.read(&mut [[0.; 2]; 1]).unwrap(), 0);
    frames
}

fn selection_wav(files: &ProjectFiles, project: &Project) -> Vec<[f32; 2]> {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Selection.wav");
    let options = ExportOptions {
        start: at(2),
        end: at(3),
        format: WaveFormat::Float32,
        tail_seconds: 5. / f64::from(LIVE.sample_rate),
        ..ExportOptions::defaults(project, &[])
    };
    let report = files
        .export(
            project,
            &target,
            &options,
            ExportConsent {
                silence: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap();
    let encoded = std::fs::read(target).unwrap();
    encoded[encoded.len() - report.frames as usize * 8..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|frame| {
            [
                f32::from_le_bytes(frame[..4].try_into().unwrap()),
                f32::from_le_bytes(frame[4..].try_into().unwrap()),
            ]
        })
        .collect()
}

fn routing(scan: &Scan, source_classes: [usize; 2]) -> (Session, Id, [Id; 2]) {
    let mut project = Project::new("One shared Echo");
    project.bpm = 120.;
    let master = project.master().id;
    let mut oscillator = Node::new(NodeKind::Oscillator, "One frame", 0., 0.);
    oscillator.controls.insert(Param::VelocityScale, 100.);
    let mut pattern = Pattern::new("Impulse", Time::ONE);
    pattern.notes.push(Note::new(60, at(2), at(1), 127));
    project
        .placements
        .push(Placement::new(oscillator.id, &pattern, Time::ZERO));
    project.patterns.push(pattern);
    let osc = oscillator.id;
    project.nodes.push(oscillator);
    let mut session = Session::new(project).unwrap();
    let echo = &scan.classes[2].class.id;
    let effect = Node::new(NodeKind::VstEffect, "Echo", 200., 0.);
    let fx = effect.id;
    session
        .execute(Command::Compound(vec![
            Command::AddNode(effect),
            scan.bind_effect(echo, fx, LIVE.sample_rate, LIVE.max_frames)
                .unwrap(),
        ]))
        .unwrap();
    let instruments = source_classes.map(|class| {
        let source = &scan.classes[class].class;
        let inst = Node::new(NodeKind::Instrument, &source.name, 100., 0.);
        let id = inst.id;
        session
            .execute(Command::Compound(vec![
                Command::AddNode(inst),
                scan.bind_instrument(&source.id, id, LIVE.sample_rate, LIVE.max_frames)
                    .unwrap(),
            ]))
            .unwrap();
        connect(&mut session, osc, id);
        connect(&mut session, id, fx);
        id
    });
    connect(&mut session, fx, master);
    connect(&mut session, instruments[0], master);
    (session, fx, instruments)
}

pub(super) fn routed(scan: &Scan) {
    let (mut session, fx, sources) = routing(scan, [0, 0]);
    let pulse = &scan.classes[0].class.id;
    let echo = &scan.classes[2].class.id;
    let catalog = Arc::new(Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    });
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog.clone());
    let wet = session.snapshot();
    let mut player = live(&files, &wet);
    player.play();
    let dylib =
        unsafe { libloading::Library::new(scan.classes[2].module.join("Contents/MacOS/Test")) }
            .unwrap();
    let process_count =
        unsafe { dylib.get::<extern "system" fn() -> u32>(b"DivaFixtureProcesses") }.unwrap();
    let before = process_count();
    let mut expected = vec![[0.; 2]; 12];
    expected[5] = [1.; 2];
    expected[9] = [0.25; 2];
    assert_eq!(
        read(&mut player, 12),
        expected,
        "parallel dry + one shared processed sum"
    );
    assert_eq!(
        process_count() - before,
        9,
        "each of three instances processes once per block"
    );
    player.seek(at(0));
    player.play();
    assert_eq!(read(&mut player, 4), [[0.; 2]; 4]);
    player.seek(at(8));
    assert_eq!(
        read(&mut player, 8),
        [[0.; 2]; 8],
        "seek drops pending latency and tail"
    );
    let bounds = offline(&files, &wet, 2, 3, 5);
    assert_eq!(
        bounds,
        [[1.; 2], [0.; 2], [0.; 2], [0.; 2], [0.25; 2], [0.; 2]]
    );
    assert_eq!(offline(&files, &wet, 0, 7, 0), expected[3..10]);
    assert_eq!(selection_wav(&files, &wet), bounds);
    session
        .execute(Command::SetValue(Target::Node(fx, Param::Bypass), 1.))
        .unwrap();
    let mut bypass = live(&files, session.project());
    bypass.play();
    let mut expected_bypass = vec![[0.; 2]; 12];
    expected_bypass[5] = [1.5; 2];
    assert_eq!(
        read(&mut bypass, 12),
        expected_bypass,
        "Bypass has aligned dry only"
    );
    assert!(session.undo());
    let mut automated = Session::new(wet.as_ref().clone()).unwrap();
    let target = Target::Node(fx, Param::Bypass);
    automated
        .execute(Command::Compound(vec![
            Command::AddCurve(target),
            Command::SetPoint(target, at(3), 1.),
        ]))
        .unwrap();
    let mut automation = live(&files, automated.project());
    automation.play();
    let automated_frames = read(&mut automation, 12);
    assert_eq!(
        automated_frames[5], [1.; 2],
        "bypass follows aligned signal time"
    );
    assert_eq!(
        automated_frames[9], [0.; 2],
        "later bypass suppresses the wet tail"
    );
    assert!(
        scan.bind_effect(pulse, fx, LIVE.sample_rate, LIVE.max_frames)
            .is_err()
    );
    assert_eq!(session.project(), wet.as_ref());
    let temp = tempfile::tempdir().unwrap();
    files.save_as(&wet, temp.path(), "Effect").unwrap();
    let (mut reopened, saved) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(saved, *wet);
    assert!(!reopened.check(&saved).is_ready());
    let mut missing = scan.classes.clone();
    missing.retain(|entry| entry.class.id != *echo);
    reopened.set_vst_scan(Arc::new(Scan {
        classes: missing,
        failures: vec![],
    }));
    let report = reopened.check(&saved);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].nodes, [fx]);
    session.execute(Command::SetDisabled(fx, true)).unwrap();
    let disabled = session.project();
    assert!(reopened.check(disabled).is_ready());
    let mut dry = live(&reopened, disabled);
    dry.play();
    let mut expected_dry = vec![[0.; 2]; 12];
    expected_dry[2] = [0.5; 2];
    assert_eq!(
        read(&mut dry, 12),
        expected_dry,
        "Disable silences the wet branch"
    );
    assert_eq!(offline(&reopened, disabled, 0, 12, 0), expected_dry);
    let requirement = disabled.vst_requirement(fx).unwrap();
    assert!(reopened.vst_scan().resolve(requirement).is_err());
    reopened.set_vst_scan(catalog);
    reopened
        .vst_scan()
        .resolve(requirement)
        .unwrap()
        .restore_node(
            disabled.node(fx).unwrap(),
            requirement,
            diva_vst3::Mode::Live,
            LIVE.sample_rate,
            LIVE.max_frames,
        )
        .unwrap();
    session.execute(Command::SetDisabled(fx, false)).unwrap();
    assert_eq!(session.project(), wet.as_ref());
    assert_eq!(offline(&reopened, session.project(), 2, 3, 5), bounds);
    let mut independently_edited = Session::new(session.project().clone()).unwrap();
    let second = Node::new(NodeKind::VstEffect, "Quiet Echo", 200., 150.);
    let second_id = second.id;
    let mut bind = scan
        .bind_effect(echo, second_id, LIVE.sample_rate, LIVE.max_frames)
        .unwrap();
    if let Command::BindVstEffect(_, _, requirement) = &mut bind {
        let state = requirement.state.as_mut().unwrap();
        assert!(state.contains("/wAy"), "fixture default gain is 50%");
        *state = state.replace("/wAy", "/wAZ");
    }
    independently_edited
        .execute(Command::Compound(vec![Command::AddNode(second), bind]))
        .unwrap();
    let master = independently_edited.project().master().id;
    connect(&mut independently_edited, sources[0], second_id);
    connect(&mut independently_edited, second_id, master);
    let edited = independently_edited.project();
    let actual = offline(&reopened, edited, 2, 3, 5);
    assert_eq!(actual[0], [1.125; 2], "second instance has separate gain");
    assert_eq!(actual[4], [0.3125; 2]);
    assert_eq!(edited.vst_requirement(fx), wet.vst_requirement(fx));
    player.seek(at(0));
    player.play();
    assert_eq!(
        read(&mut player, 12),
        expected,
        "export leaves the running instance intact"
    );

    let mut final_note = wet.as_ref().clone();
    final_note.length = Time::ONE;
    final_note.loop_range.end = Time::ONE;
    final_note.patterns[0].notes[0].start = at(95_999);
    let mut ending = live(&reopened, &final_note);
    ending.seek(at(95_999));
    ending.play();
    let ending_frames = read(&mut ending, 8);
    assert_eq!(ending_frames[3], [1.; 2]);
    assert_eq!(ending_frames[7], [0.25; 2]);
    assert!(
        !ending.active(),
        "live drain ends at technical latency plus reported tail"
    );

    eprintln!("Verified VST3 Effect sum, latency, tails, bypass, disable and portable binding");
}

pub(super) fn latency_change() {
    let root = tempfile::tempdir().unwrap();
    super::build_bundle(
        root.path(),
        "EffectLatency",
        &["--features", "effect-latency"],
    );
    let scan = diva_vst3::scan(&[root.path().to_owned()], super::PROBE_TIMEOUT);
    assert!(scan.failures.is_empty(), "{:?}", scan.failures);
    let dylib =
        unsafe { libloading::Library::new(scan.classes[2].module.join("Contents/MacOS/Test")) }
            .unwrap();
    let change =
        unsafe { dylib.get::<extern "system" fn(u32) -> u32>(b"DivaFixtureChangeLatency") }
            .unwrap();
    let (session, _, _) = routing(&scan, [0, 0]);
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(Arc::new(scan));
    let project = session.project();
    let mut player = live(&files, project);
    player.play();
    assert_eq!(read(&mut player, 4), [[0.; 2]; 4]);
    assert_eq!(change(2), 3);
    let mut rejected = [[99.; 2]; 8];
    assert_eq!(
        player.read(&mut rejected),
        Err(diva_engine::Fault::VstLatency)
    );
    assert!(!player.active());
    assert_eq!(
        rejected, [[0.; 2]; 8],
        "reject the old delay plan before publishing audio"
    );
    let mut fresh = live(&files, project);
    fresh.play();
    let adjusted = read(&mut fresh, 10);
    assert_eq!(adjusted[4], [1.; 2]);
    assert_eq!(adjusted[8], [0.25; 2]);
    eprintln!(
        "Verified VST3 restart notification invalidates old compensation and fresh plan aligns the new latency"
    );
}

pub(super) fn missing_plugin_recovery(scan: &Scan) {
    let (mut session, effect, [healthy, missing]) = routing(scan, [0, 1]);
    let master = session.project().master().id;
    connect(&mut session, missing, master);
    let drums = &scan.classes[1].class.id;
    let (_, parameters) = scan
        .bind_instrument_with_parameters(drums, missing, LIVE.sample_rate, LIVE.max_frames)
        .unwrap();
    let parameter = *parameters
        .iter()
        .find(|(_, info)| info.automatable)
        .unwrap()
        .0;
    let automation = Target::Vst3(missing, parameter);
    session
        .execute(Command::Compound(vec![
            Command::ConfigureVstParameters(missing, parameters),
            Command::AddCurve(automation),
        ]))
        .unwrap();
    let cable = session
        .project()
        .connections
        .iter()
        .find(|c| c.from == missing)
        .unwrap();
    let old_output = cable.id;
    let cable_automation = Target::Connection(cable.id, Param::Send);
    session
        .execute(Command::AddCurve(cable_automation))
        .unwrap();
    let catalog = Arc::new(Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    });
    let partial = Arc::new(Scan {
        classes: vec![scan.classes[0].clone()],
        failures: vec![],
    });
    let directory = tempfile::tempdir().unwrap();
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog.clone());
    let full = session.snapshot();
    let original_render = offline(&files, &full, 0, 12, 0);
    files
        .save_as(&full, directory.path(), "Unresolved")
        .unwrap();
    let (mut moved, loaded) = ProjectFiles::open(files.root().unwrap()).unwrap();
    moved.set_vst_scan(partial.clone());
    assert_eq!(loaded, *full);
    assert_eq!(
        moved
            .check(&loaded)
            .issues
            .iter()
            .map(|issue| issue.nodes[0])
            .collect::<Vec<_>>(),
        [effect, missing]
    );

    let mut rejected = loaded.clone();
    let req = rejected
        .requirements
        .iter_mut()
        .find(|r| r.nodes == [healthy])
        .unwrap();
    let state = req.state.as_mut().unwrap();
    assert!(state.contains("/wAy"));
    *state = state.replace("/wAy", "/wD/");
    let mut failures = moved.check(&rejected);
    failures.verify_instruments(&rejected, LIVE.sample_rate);
    assert!(
        failures
            .issues
            .iter()
            .any(|issue| issue.nodes == [healthy] && issue.reason.contains("component.setState")),
        "Include native restore failures alongside missing classes: {:?}",
        failures.issues
    );

    session
        .execute(Command::Compound(vec![
            Command::SetValue(Target::Node(effect, Param::Bypass), 1.),
            Command::SetDisabled(effect, true),
            Command::SetDisabled(missing, true),
        ]))
        .unwrap();
    let disabled = session.snapshot();
    moved
        .save_as(&disabled, directory.path(), "Disabled")
        .unwrap();
    let (mut reopened, saved) = ProjectFiles::open(moved.root().unwrap()).unwrap();
    assert_eq!(saved, *disabled);
    reopened.set_vst_scan(partial);
    let known = reopened.check(&saved);
    assert!(known.is_ready() && known.instruments.contains_key(&healthy));
    assert_eq!(known.instruments.len(), 1);
    let mut expected = vec![[0.; 2]; 12];
    expected[2] = [0.5; 2];
    let oscillator = saved
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Oscillator)
        .unwrap()
        .id;
    let mut audition = live(&reopened, &saved);
    audition.audition(oscillator, 60, 127);
    assert_eq!(read(&mut audition, 5), [[0.5; 2]; 5]);
    let mut player = live(&reopened, &saved);
    player.play();
    assert_eq!(read(&mut player, 12), expected);
    assert_eq!(offline(&reopened, &saved, 0, 12, 0), expected);
    assert_eq!(selection_wav(&reopened, &saved), expected[2..8]);
    for id in [effect, missing] {
        assert!(
            reopened
                .vst_scan()
                .resolve(saved.vst_requirement(id).unwrap())
                .is_err()
        );
    }
    reopened.set_vst_scan(catalog);
    assert!(session.undo());
    assert_eq!(*session.project(), *full);
    assert_eq!(
        offline(&reopened, session.project(), 0, 12, 0),
        original_render
    );
    assert!(session.redo());
    assert_eq!(*session.project(), saved);
    // Check activation against the saved requirements after restoring the catalog.
    let mut enabled = Session::new(saved.clone()).unwrap();
    for id in [effect, missing] {
        let requirement = saved.vst_requirement(id).unwrap();
        reopened
            .vst_scan()
            .resolve(requirement)
            .unwrap()
            .restore_node(
                saved.node(id).unwrap(),
                requirement,
                diva_vst3::Mode::Live,
                LIVE.sample_rate,
                LIVE.max_frames,
            )
            .unwrap();
        enabled.execute(Command::SetDisabled(id, false)).unwrap();
    }
    let p = enabled.project();
    assert_eq!(p.requirements, saved.requirements);
    assert_eq!(p.connections, saved.connections);
    assert_eq!(p.curves, saved.curves);
    assert_eq!(p.node(effect).unwrap().controls[&Param::Bypass], 1.);
    assert_ne!(offline(&reopened, p, 0, 12, 0), expected);

    let pulse = &scan.classes[0].class.id;
    let (binding, parameters) = scan
        .bind_instrument_with_parameters(pulse, missing, LIVE.sample_rate, LIVE.max_frames)
        .unwrap();
    let prepared = session
        .prepare(Command::ReplaceVst(Box::new(binding), parameters))
        .unwrap();
    assert_eq!(
        *session.project(),
        saved,
        "replacement preview is still cancelable"
    );
    assert!(prepared.project().curve(automation).is_none());
    assert!(prepared.project().curve(cable_automation).is_none());
    assert!(prepared.project().connection(old_output).is_none());
    session.commit(prepared).unwrap();
    assert!(!session.project().node(missing).unwrap().disabled);
    let replaced = session.snapshot();
    assert!(session.undo());
    assert_eq!(*session.project(), saved);
    assert!(session.redo());
    assert_eq!(session.snapshot(), replaced);
    assert!(session.undo());

    let hybrid = &scan.classes[3].class.id;
    let (binding, parameters) = scan
        .bind_effect_with_parameters(hybrid, effect, LIVE.sample_rate, LIVE.max_frames)
        .unwrap();
    session
        .execute(Command::ReplaceVst(Box::new(binding), parameters))
        .unwrap();
    let effect_replaced = session.snapshot();
    assert_eq!(effect_replaced.connections, saved.connections);
    assert_eq!(effect_replaced.curves, saved.curves);
    assert!(!effect_replaced.node(effect).unwrap().disabled);
    assert!(effect_replaced.node(missing).unwrap().disabled);
    let mut report = reopened.check(&effect_replaced);
    report.verify_instruments(&effect_replaced, LIVE.sample_rate);
    assert!(report.is_ready(), "{:?}", report.issues);
    assert!(session.undo());
    assert_eq!(*session.project(), saved);
    assert!(session.redo());
    assert_eq!(session.snapshot(), effect_replaced);
    eprintln!("Verified mixed VST3 recovery, audition, playback, WAV, replacement, and Undo/Redo");
}
