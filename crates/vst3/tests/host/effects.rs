use super::{LIVE, Scan};
use diva_domain::{
    Command, Connection, Id, Node, NodeKind, Note, Param, Pattern, Placement, Port, Project,
    Session, Target, Time,
};
use diva_engine::{Offline, Player};
use diva_storage::ProjectFiles;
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

fn live(files: &ProjectFiles, project: &Project) -> Player {
    let report = files.check(project);
    assert!(report.is_ready(), "{:?}", report.issues);
    Player::prepare(
        project,
        &report.paths,
        &report.instruments,
        LIVE.sample_rate,
    )
    .unwrap()
}

fn read(player: &mut Player, frames: usize) -> Vec<[f32; 2]> {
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

pub(super) fn routed(scan: &Scan) {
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
    let pulse = &scan.classes[0].class.id;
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
    let instruments = std::array::from_fn::<_, 2, _>(|_| {
        let inst = Node::new(NodeKind::Instrument, "Pulse", 100., 0.);
        let id = inst.id;
        session
            .execute(Command::Compound(vec![
                Command::AddNode(inst),
                scan.bind_instrument(pulse, id, LIVE.sample_rate, LIVE.max_frames)
                    .unwrap(),
            ]))
            .unwrap();
        connect(&mut session, osc, id);
        connect(&mut session, id, fx);
        id
    });
    connect(&mut session, fx, master);
    connect(&mut session, instruments[0], master);
    let catalog = Arc::new(Scan {
        classes: scan.classes.clone(),
        failures: vec![],
    });
    let mut files = ProjectFiles::scratch();
    files.set_vst_scan(catalog.clone());
    let wet = session.snapshot();
    let mut player = live(&files, &wet);
    player.play();
    let mut expected = vec![[0.; 2]; 12];
    expected[5] = [1.; 2];
    expected[9] = [0.25; 2];
    assert_eq!(
        read(&mut player, 12),
        expected,
        "parallel dry + one shared processed sum"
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
    assert!(session.undo());
    reopened.set_vst_scan(catalog);
    assert_eq!(offline(&reopened, session.project(), 2, 3, 5), bounds);
    eprintln!("Verified VST3 Effect sum, latency, tails, bypass, disable and portable binding");
}
