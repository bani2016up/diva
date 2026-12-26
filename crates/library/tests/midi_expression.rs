use diva_domain::{
    Command, Connection, ExpressionLane as Lane, ExpressionPoint, Node, NodeKind, Note, Param,
    Pattern, Placement, Port, Project, Session, Time,
};
use diva_engine::{Live, PatchPaths};
use diva_library::Library;
use diva_storage::ProjectFiles;

#[test]
fn midi_expression_controls_a_bundled_fm_piano_without_a_device() {
    let library = Library::bundled().unwrap();
    let sound = library.sound("fm-piano").unwrap();
    let mut files = ProjectFiles::scratch();
    let mut project = Project::new("Pedal and bend");
    project.bpm = 120.;
    let oscillator = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let mut instrument = Node::new(NodeKind::Instrument, "FM Piano", 0., 0.);
    let voice = instrument.id;
    instrument.sync.remove(&Param::Release);
    instrument.controls.insert(Param::Release, 6.);
    let mut pattern = Pattern::new("Phrase", Time::ONE);
    let at = |frame| Time::new(frame, 96_000);
    pattern
        .notes
        .extend([60, 67].map(|pitch| Note::new(pitch, at(0), at(6000), 80)));
    pattern.expression = [
        (Lane::Sustain, 0, 127),
        (Lane::PitchBend, 3000, 16_383),
        (Lane::PitchBend, 9000, 8192),
        (Lane::Sustain, 18_000, 0),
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
    project.connections.extend([
        Connection::new(&oscillator, Port::Out, &instrument, 0),
        Connection::new(&instrument, Port::Out, project.master(), 0),
    ]);
    project.nodes.extend([oscillator, instrument]);
    let mut session = Session::new(project).unwrap();
    let (patch, assets) = files
        .collect(&sound.sfz, &sound.name, &sound.version)
        .unwrap();
    session
        .execute(Command::SetPatch(voice, patch, assets))
        .unwrap();
    let project = session.project();
    let paths = files.check(project).render_paths();
    let render = |project: &Project, paths: &PatchPaths| {
        let mut player = Live::prepare(project, paths, &Default::default(), 48_000).unwrap();
        player.play();
        let mut audio = vec![[0.; 2]; 24_000];
        player.read(&mut audio).unwrap();
        audio
    };
    let expressive = render(project, &paths);
    let mut dry_project = project.clone();
    dry_project.patterns[0].expression.clear();
    let dry = render(&dry_project, &paths);
    let peak = |audio: &[[f32; 2]]| {
        audio
            .iter()
            .flatten()
            .map(|sample| sample.abs())
            .fold(0., f32::max)
    };
    assert!(peak(&expressive[12_000..15_000]) > peak(&dry[12_000..15_000]) + 0.001);
    assert!(peak(&expressive[23_000..]) < 0.0001);
    let difference: Vec<_> = expressive
        .iter()
        .zip(&dry)
        .map(|(a, b)| [a[0] - b[0], a[1] - b[1]])
        .collect();
    assert!(peak(&difference[3500..5500]) > 0.001);
}
