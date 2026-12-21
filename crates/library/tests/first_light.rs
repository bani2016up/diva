use diva_domain::{Command::*, *};
use diva_library::Library;
use diva_storage::{ExportConsent, ExportOptions, ProjectFiles};
use std::collections::BTreeSet;
use std::fs;
use tempfile::tempdir;

#[test]
fn first_light_is_a_complete_bounded_midi_song_and_survives_transfer() {
    let library = Library::bundled().unwrap();
    let mut files = ProjectFiles::scratch();
    let project = library.showcase(&mut files).unwrap();
    project.validate().unwrap();
    assert_eq!(project.name, "First Light");
    assert_eq!(project.length, Time::bars(32));
    assert_eq!(project.bpm, 96.);
    assert_eq!(
        project.scale,
        Scale {
            enabled: true,
            root: 2,
            mode: Mode::Minor
        }
    );
    assert!(!project.loop_range.enabled);
    assert!(project.requirements.is_empty());
    let voices: Vec<_> = project
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Instrument)
        .collect();
    assert_eq!(voices.len(), 7);
    assert_eq!(
        voices
            .iter()
            .map(|n| &n.patch.as_ref().unwrap().bank)
            .collect::<BTreeSet<_>>()
            .len(),
        7
    );
    let mut played = BTreeSet::new();
    for instrument in &voices {
        let sound = library
            .sounds
            .iter()
            .find(|sound| sound.name == instrument.patch.as_ref().unwrap().bank)
            .unwrap();
        let cable = project
            .connections
            .iter()
            .find(|edge| edge.to == instrument.id)
            .unwrap();
        let source = project.node(cable.from).unwrap();
        assert_eq!(source.kind, NodeKind::Oscillator);
        for slice in project
            .placements
            .iter()
            .filter(|p| p.oscillator == source.id)
        {
            let pattern = project.pattern(slice.pattern).unwrap();
            for note in &pattern.notes {
                assert!(
                    sound.supports(note.pitch),
                    "{} missing {}",
                    sound.name,
                    note.pitch
                );
                let at = slice.start + note.start;
                let bar = at.floor();
                played.insert(bar);
                let stop = match bar {
                    15 | 27 => Time::new(3, 4),
                    31 => Time::new(1, 2),
                    _ => Time::ONE,
                };
                assert!(
                    at + note.duration <= Time::bars(bar) + stop,
                    "{} gate runs past break at {}",
                    pattern.name,
                    bar + 1
                );
            }
        }
    }
    assert_eq!(played.len(), 32);
    assert!(
        project
            .patterns
            .iter()
            .filter(|p| project.uses(p.id) > 1)
            .count()
            >= 3
    );
    let strings = voices.iter().find(|n| n.name == "Synth Strings").unwrap();
    let level = Target::Node(strings.id, Param::Volume);
    assert!(project.value(level, Time::bars(12)) > project.value(level, Time::bars(8)));
    assert!(project.value(level, Time::bars(20)) > project.value(level, Time::bars(18)));
    let wet = project
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Effect(Effect::Reverb))
        .unwrap();
    assert_eq!(wet.controls[&Param::ReverbMix], 100.);
    assert!(
        project
            .connections
            .iter()
            .filter(|edge| edge.to == wet.id)
            .count()
            >= 3
    );
    assert!(
        project
            .curves
            .iter()
            .any(|curve| matches!(curve.target, Target::Connection(_, Param::Send)))
    );
    let hang = voices.iter().find(|n| n.name == "Hang in D Minor").unwrap();
    let row = project
        .connections
        .iter()
        .find(|edge| edge.to == hang.id)
        .unwrap()
        .from;
    let hook = project.active_placement(row, Time::bars(4)).unwrap();
    let reprise = project.active_placement(row, Time::bars(20)).unwrap();
    assert_eq!(hook.pattern, reprise.pattern);
    let hook_notes = &project.pattern(hook.pattern).unwrap().notes;
    assert_eq!(
        hook_notes
            .iter()
            .take(5)
            .map(|n| n.pitch)
            .collect::<Vec<_>>(),
        [69, 65, 64, 62, 65]
    );

    let mut session = Session::new(project.clone()).unwrap();
    let original = session.snapshot();
    assert!(session.execute(MakeIndependent(reprise.id)).unwrap());
    let independent = session.project().placement(reprise.id).unwrap().pattern;
    let mut changed = session.project().pattern(independent).unwrap().notes[0].clone();
    changed.velocity -= 8;
    assert!(session.execute(EditNote(independent, changed)).unwrap());
    assert!(session.execute(MoveNode(hang.id, 665., 12.)).unwrap());
    let edited = session.snapshot();
    for _ in 0..3 {
        assert!(session.undo());
    }
    assert_eq!(session.snapshot(), original);
    for _ in 0..3 {
        assert!(session.redo());
    }
    assert_eq!(session.snapshot(), edited);
    for _ in 0..3 {
        session.undo();
    }
    let parent = tempdir().unwrap();
    files
        .save_as(session.project(), parent.path(), "First Light")
        .unwrap();
    let moved = parent.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    drop(files);
    drop(library);
    let (fresh, reopened) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(reopened, project);
    let target = parent.path().join("First Light.wav");
    let options = ExportOptions {
        normalize: true,
        tail_seconds: 1.5,
        ..ExportOptions::defaults(&reopened, &[])
    };
    let report = fresh
        .export(
            &reopened,
            &target,
            &options,
            ExportConsent::default(),
            |_| true,
        )
        .unwrap();
    assert_eq!(report.frames, 3_912_000);
    assert!((0.05..1.).contains(&report.peak));
    assert!((report.peak * report.gain - 10f32.powf(-0.05)).abs() < 1e-6);
    assert_eq!(fs::metadata(target).unwrap().len(), 44 + 6 * report.frames);
    println!(
        "First Light raw peak {:.2} dBFS, {} notes in {} patterns and {} placements",
        20. * report.peak.log10(),
        reopened
            .patterns
            .iter()
            .map(|p| p.notes.len())
            .sum::<usize>(),
        reopened.patterns.len(),
        reopened.placements.len()
    );
}
