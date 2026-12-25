use super::*;
use crate::tests::{click, key};
use diva_domain::{Connection, Node, NodeKind, Note, Param, Pattern, Placement, Port};
use rune::{Key, Mods};
use std::{fs, path::Path};

fn render(project: &Project, files: &ProjectFiles) -> Vec<[f32; 2]> {
    let mut player = diva_engine::Offline::new(
        project,
        &files.check(project).paths,
        48_000,
        Time::ZERO,
        project.length,
        0.,
    )
    .unwrap();
    let mut frames = vec![[0.; 2]; 192_000];
    assert_eq!(player.read(&mut frames).unwrap(), frames.len());
    frames
}

fn onsets(frames: &[[f32; 2]]) -> Vec<usize> {
    let (bars, remainder) = frames.as_chunks::<96_000>();
    assert!(remainder.is_empty());
    bars.iter()
        .map(|bar| bar.iter().position(|v| v[0].abs() > 0.001).unwrap())
        .collect()
}

#[test]
fn quantize_preview_apply_independence_and_reopen_render_the_expected_attacks() {
    let root = tempfile::tempdir().unwrap();
    let bank = root.path().join("Hit.sfz");
    fs::write(&bank, "<region> key=60 sample=Hit.wav").unwrap();
    let recording = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    fs::copy(recording, root.path().join("Hit.wav")).unwrap();
    let mut files = ProjectFiles::scratch();
    let (patch, assets) = files.collect(&bank, "Kit", "1").unwrap();
    let mut p = Project::new("Take");
    p.bpm = 120.;
    p.assets = assets;
    p.length = Time::bars(2);
    p.loop_range.end = p.length;
    let osc = Node::new(NodeKind::Oscillator, "Phrases", 0., 0.);
    let id = osc.id;
    let mut inst = Node::new(NodeKind::Instrument, "Percussion", 760., 0.);
    inst.patch = Some(patch);
    inst.sync.remove(&Param::Attack);
    inst.controls.insert(Param::Attack, 0.);
    p.connections.extend([
        Connection::new(&osc, Port::Out, &inst, 0),
        Connection::new(&inst, Port::Out, p.master(), 0),
    ]);
    p.nodes.extend([osc, inst]);
    let mut pattern = Pattern::new("Hit", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, Time::new(1, 10), Time::new(1, 8), 105));
    let shared = pattern.id;
    for start in [Time::ZERO, Time::ONE] {
        p.placements.push(Placement::new(id, &pattern, start));
    }
    p.patterns.push(pattern);
    files.save_as(&p, root.path(), "Take").unwrap();
    let mut rt = run_workspace();
    rt.update(|s, _| s.install_project(Loaded::new(files, p, Time::ZERO)));
    rt.frame(0.);
    let original = onsets(&render(rt.state.project(), &rt.state.files.project));
    assert_eq!(original[0], original[1]);
    click(&mut rt, &format!("fit-node-{id}"));
    let open = |rt: &mut Runtime<Workspace>| {
        click(rt, &format!("note-menu-{id}"));
        click(rt, "note-action-all");
        click(rt, &format!("note-menu-{id}"));
        click(rt, "note-action-quantize");
    };
    open(&mut rt);
    click(&mut rt, "quantize-grid-12");
    rt.update(|s, tx| {
        s.open_output(tx);
        assert!(!s.output.active_modal());
        assert_eq!(close_request(s, tx), rune::CloseResponse::Defer);
        assert_eq!(quit_request(s, tx), rune::QuitResponse::Defer);
        assert!(!s.files.active_modal());
    });
    let preview = render(rt.state.project(), &rt.state.files.project);
    let triplet = original[0] - 1600;
    assert_eq!(onsets(&preview), [triplet; 2]);
    click(&mut rt, "note-preview-apply");
    assert_eq!(rt.state.project().uses(shared), 2);
    assert!(preview == render(rt.state.session.project(), &rt.state.files.project));
    click(&mut rt, &format!("pattern-{id}"));
    click(&mut rt, "independent");
    open(&mut rt);
    click(&mut rt, "note-preview-apply");
    let accepted = rt.state.session.snapshot();
    assert_eq!(accepted.uses(shared), 1);
    let independent = render(&accepted, &rt.state.files.project);
    assert_eq!(onsets(&independent), [triplet - 2000, triplet]);
    key(&mut rt, Key::Command('z'), Mods::CMD);
    assert!(preview == render(rt.state.project(), &rt.state.files.project));
    key(&mut rt, Key::Command('z'), Mods::CMD | Mods::SHIFT);
    assert_eq!(rt.state.session.project(), accepted.as_ref());
    key(&mut rt, Key::Command('s'), Mods::CMD);
    drain(&mut rt);
    assert!(!rt.state.session.is_dirty());
    let (files, reopened) = ProjectFiles::open(rt.state.files.project.root().unwrap()).unwrap();
    assert_eq!(reopened, *accepted);
    assert!(independent == render(&reopened, &files));
}
