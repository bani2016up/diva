use super::*;
use crate::tests::{click, key};
use diva_domain::{Connection, Node, NodeKind, Note, Pattern, Placement, Port};
use diva_storage::{ExportConsent, ExportOptions, WaveFormat};
use rune::{Key, Mods};
use std::fs;

#[test]
fn humanize_renders_the_exact_auditioned_take_across_redo_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let bank = dir.path().join("Hat.sfz");
    fs::write(&bank, "<region> key=42 sample=Hat.wav").unwrap();
    let hit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    fs::copy(hit, dir.path().join("Hat.wav")).unwrap();
    let mut files = ProjectFiles::scratch();
    let (patch, assets) = files.collect(&bank, "Kit", "1").unwrap();
    let mut song = Project::new("Take");
    song.assets = assets;
    song.length = Time::bars(2);
    song.loop_range.end = song.length;
    song.bpm = 120.;
    let osc = Node::new(NodeKind::Oscillator, "Hats", 0., 0.);
    let id = osc.id;
    let mut player = Node::new(NodeKind::Instrument, "Kit", 760., 0.);
    player.patch = Some(patch);
    song.connections.extend([
        Connection::new(&osc, Port::Out, &player, 0),
        Connection::new(&player, Port::Out, song.master(), 0),
    ]);
    song.nodes.extend([osc, player]);
    let mut pattern = Pattern::new("Shared hats", Time::ONE);
    for step in (1..16).step_by(2) {
        pattern
            .notes
            .push(Note::new(42, Time::new(step, 16), Time::new(1, 32), 94));
    }
    for start in [Time::ZERO, Time::ONE] {
        song.placements.push(Placement::new(id, &pattern, start));
    }
    song.patterns.push(pattern);
    files.save_as(&song, dir.path(), "Take").unwrap();
    let export = |files: &ProjectFiles, p: &Project, name: &str| {
        let dest = dir.path().join(name);
        let options = ExportOptions {
            format: WaveFormat::Float32,
            ..ExportOptions::defaults(p, &[])
        };
        files
            .export(p, &dest, &options, ExportConsent::default(), |_| true)
            .unwrap();
        fs::read(dest).unwrap()
    };
    let original = export(&files, &song, "original.wav");
    let mut rt = run_workspace();
    rt.update(|s, _| s.install_project(Loaded::new(files, song, Time::ZERO)));
    rt.frame(0.);
    click(&mut rt, &format!("fit-node-{id}"));
    click(&mut rt, &format!("note-menu-{id}"));
    click(&mut rt, "note-action-all");
    click(&mut rt, &format!("note-menu-{id}"));
    click(&mut rt, "note-action-humanize");
    let audition = export(&rt.state.files.project, rt.state.project(), "audition.wav");
    assert!(audition != original);
    click(&mut rt, "note-preview-original");
    click(&mut rt, "note-preview-result");
    assert!(audition == export(&rt.state.files.project, rt.state.project(), "again.wav"));
    click(&mut rt, "note-preview-apply");
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert!(original == export(&rt.state.files.project, rt.state.project(), "undo.wav"));
    key(&mut rt, Key::Command('z'), Mods::CMD | Mods::SHIFT);
    assert!(audition == export(&rt.state.files.project, rt.state.project(), "redo.wav"));
    key(&mut rt, Key::Command('s'), Mods::CMD);
    drain(&mut rt);
    assert!(!rt.state.session.is_dirty());
    let (files, reopened) = ProjectFiles::open(rt.state.files.project.root().unwrap()).unwrap();
    assert_eq!(&reopened, rt.state.session.project());
    assert!(audition == export(&files, &reopened, "reopen.wav"));
}
