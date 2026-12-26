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
    let oscillator = osc.id;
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
    let paths = fresh.check(&reopened).paths;
    assert!(paths.is_empty());
    assert!(reopened.requirements.is_empty());

    let mut live =
        diva_engine::Live::prepare(&reopened, &paths, &diva_vst3::Instruments::new(), 48_000)
            .unwrap();
    let mut stereo = vec![[0.; 2]; 8192];
    let sounded = |audio: &[[f32; 2]]| audio.iter().flatten().any(|sample| sample.abs() > 0.002);
    live.audition(oscillator, 63, 103);
    live.read(&mut stereo).unwrap();
    assert!(sounded(&stereo));
    live.stop();
    live.read(&mut stereo).unwrap();
    assert!(stereo.iter().flatten().all(|sample| *sample == 0.));
    live.play();
    live.read(&mut stereo).unwrap();
    assert!(sounded(&stereo));

    let moved = render(&fresh, &reopened, relocated.path());
    assert_eq!(moved.len(), original.len());
    assert_eq!(moved[..44], original[..44]);
    let sample = |&[lo, mid, hi]: &[u8; 3]| {
        i32::from_le_bytes([lo, mid, hi, if hi & 0x80 == 0 { 0 } else { 255 }])
    };
    let max_steps = moved[44..]
        .as_chunks::<3>()
        .0
        .iter()
        .zip(original[44..].as_chunks::<3>().0)
        .map(|(a, b)| sample(a).abs_diff(sample(b)))
        .max()
        .unwrap();
    // Independent sfizz instances can differ at the final PCM rounding boundary.
    assert!(
        max_steps <= 2,
        "relocated export changed by {max_steps} PCM24 steps"
    );
}
