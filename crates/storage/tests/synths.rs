use diva_domain::*;
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn factory_synth_and_held_cutoff_automation_export_after_moving_project() {
    let source = tempdir().unwrap();
    let relocated = tempdir().unwrap();
    let mut project = Project::new("Portable Synth");
    project.length = Time::ONE;
    project.loop_range.end = Time::ONE;
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let instrument = Node::new(NodeKind::Instrument, "Instrument", 0., 0.);
    let id = instrument.id;
    let mut chord = Pattern::new("Chord", Time::ONE);
    chord.notes = [56, 61, 64]
        .map(|pitch| Note::new(pitch, Time::ZERO, Time::new(3, 4), 102))
        .to_vec();
    project.connections.extend([
        Connection::new(&osc, Port::Out, &instrument, 0),
        Connection::new(&instrument, Port::Out, project.master(), 0),
    ]);
    project
        .placements
        .push(Placement::new(osc.id, &chord, Time::ZERO));
    project.patterns.push(chord);
    project.nodes.extend([osc, instrument]);
    let mut session = Session::new(project).unwrap();
    let cutoff = Target::Node(id, Param::SynthCutoff);
    session
        .execute(Command::Compound(vec![
            Command::SetSynth(id, SynthPreset::DriftPad),
            Command::AddCurve(cutoff),
            Command::SetPoint(cutoff, Time::ZERO, 18.),
            Command::SetPoint(cutoff, Time::new(1, 2), 87.),
        ]))
        .unwrap();
    let project = session.project();
    let mut files = ProjectFiles::scratch();
    let opts = ExportOptions {
        tail_seconds: 1.,
        ..ExportOptions::defaults(project, &[])
    };
    let render = |f: &ProjectFiles, p: &Project, dir: &std::path::Path| {
        let path = dir.join("synth.wav");
        f.export(p, &path, &opts, ExportConsent::default(), |_| true)
            .unwrap();
        fs::read(path).unwrap()
    };
    let original = render(&files, project, source.path());
    assert!(original[128..].iter().any(|&byte| byte != 0));
    files
        .save_as(project, source.path(), "Portable Synth")
        .unwrap();
    let moved = relocated.path().join("Moved.diva");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    drop(files);
    drop(source);
    let (fresh, reopened) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(&reopened, project);
    assert!(fresh.check(&reopened).paths.is_empty());
    assert!(reopened.requirements.is_empty());
    assert_eq!(render(&fresh, &reopened, relocated.path()), original);
}
