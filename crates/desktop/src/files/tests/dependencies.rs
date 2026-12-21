use super::*;
use crate::tests::{click, key};
use diva_domain::{AssetKind, Id, Node, NodeKind, Requirement};
use rune::{FileDialogKind, Key, Mods};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn draft() -> (Runtime<Workspace>, Id) {
    let mut rt = run_workspace();
    let node = Node::new(NodeKind::Instrument, "Lead", 320., 40.);
    let id = node.id;
    rt.update(|s, _| {
        s.files.library = Some(Library::bundled().unwrap());
        assert!(s.apply(Command::AddNode(node)));
    });
    rt.frame(0.);
    (rt, id)
}

fn import(rt: &mut Runtime<Workspace>, id: Id, path: &Path) {
    rt.update(|s, tx| s.import_sfz(id, tx));
    assert_eq!(rt.file_dialog().unwrap().0, FileDialogKind::Open);
    rt.resolve_file_dialog(Some(path.to_owned())).unwrap();
    drain(rt);
}

#[test]
fn patch_change_is_one_undoable_command_and_failed_or_stale_preflight_keeps_the_old_graph() {
    let (mut rt, id) = draft();
    let original = rt.state.session.snapshot();
    rt.update(|s, _| s.assign_sound(id, "studio-kit"));
    drain(&mut rt);
    assert!(rt.state.files.ready());
    let with_kit = rt.state.session.snapshot();
    let patch = with_kit.node(id).unwrap().patch.as_ref().unwrap();
    assert_eq!(patch.bank, "Studio Kit");
    let path = rt.state.files.dependencies.paths[&id].clone();
    assert!(path.is_file());
    assert_ne!(
        path,
        rt.state
            .files
            .library
            .as_ref()
            .unwrap()
            .sound("studio-kit")
            .unwrap()
            .sfz
    );
    rt.update(|s, _| s.history(false));
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), original);
    assert!(rt.state.files.dependencies.paths.is_empty());
    rt.update(|s, _| s.history(true));
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), with_kit);
    assert_eq!(rt.state.files.dependencies.paths[&id], path);
    let temp = tempdir().unwrap();
    let broken = temp.path().join("Bad.sfz");
    fs::write(&broken, "<region> key=60 sample=missing.wav").unwrap();
    import(&mut rt, id, &broken);
    assert!(rt.state.notice.is_some());
    assert_eq!(rt.state.session.snapshot(), with_kit);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.paths[&id], path);
    rt.update(|s, _| {
        s.assign_sound(id, "lately-bass");
        assert!(s.apply(Command::SetTempo(142.)));
    });
    drain(&mut rt);
    assert_eq!(rt.state.project().bpm, 142.);
    assert_eq!(
        rt.state.project().node(id).unwrap().patch.as_ref(),
        Some(patch)
    );
    assert!(rt.state.notice.as_ref().unwrap().contains("changed"));
    assert_eq!(rt.state.files.dependencies.paths[&id], path);
}

#[test]
fn missing_and_corrupt_assets_are_visible_and_locate_rechecks_each_copy() {
    let (mut rt, id) = draft();
    let dir = tempdir().unwrap();
    let source = dir.path().join("Chimes.sfz");
    let sample = rt
        .state
        .files
        .library
        .as_ref()
        .unwrap()
        .sound("studio-kit")
        .unwrap()
        .sfz
        .parent()
        .unwrap()
        .join("samples/ClosedHiHat01-01.wav");
    fs::copy(&sample, dir.path().join("chime.wav")).unwrap();
    fs::write(&source, "<region> key=60 sample=chime.wav").unwrap();
    import(&mut rt, id, &source);
    let mut files = rt.state.files.project.clone();
    let p = rt.state.session.snapshot();
    assert_eq!(p.node(id).unwrap().patch.as_ref().unwrap().bank, "Chimes");
    files.save_as(&p, dir.path(), "Portable").unwrap();
    let root = files.root().unwrap();
    for asset in &p.assets {
        let path = root.join(&asset.path);
        let backup = dir.path().join(asset.id.to_string());
        fs::copy(&path, backup).unwrap();
        if asset.kind == AssetKind::Sample {
            fs::remove_file(&path).unwrap();
        } else {
            fs::write(&path, "corrupt").unwrap();
        }
    }
    rt.update(|s, _| {
        s.install_project(Loaded::new(files.clone(), (*p).clone(), Time::ZERO));
    });
    rt.frame(0.);
    assert!(!rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.issues.len(), 2);
    assert!(rt.find("file-dependencies").is_some());
    click(&mut rt, &format!("locate-{}", p.assets[0].id));
    rt.resolve_file_dialog(Some(source)).unwrap();
    drain(&mut rt);
    assert!(rt.find("file-error").is_some());
    assert_eq!(rt.state.files.dependencies.issues.len(), 2);
    for asset in &p.assets {
        let button = format!("locate-{}", asset.id);
        click(&mut rt, &button);
        rt.resolve_file_dialog(Some(dir.path().join(asset.id.to_string())))
            .unwrap();
        drain(&mut rt);
        assert!(rt.find(&button).is_none());
        assert!(rt.find("file-error").is_none());
    }
    assert!(
        rt.state.files.ready(),
        "{:?}",
        rt.state.files.dependencies.issues
    );
    assert_eq!(rt.state.files.dependencies.paths.len(), 1);
    assert!(!rt.state.session.is_dirty());
    assert_eq!(rt.state.session.snapshot(), p);
}

#[test]
fn unsupported_hosts_remain_editable_but_block_export_until_removed() {
    let (mut rt, id) = draft();
    let mut p = rt.state.project().clone();
    p.requirements.push(Requirement {
        kind: "VST3".into(),
        product_id: "test.audio".into(),
        name: "Unknown".into(),
        vendor: "Example".into(),
        version: "7.3".into(),
        nodes: vec![id],
        state: None,
    });
    p.validate().unwrap();
    rt.update(|s, _| s.install_project(Loaded::new(ProjectFiles::scratch(), p, Time::ZERO)));
    rt.frame(0.);
    assert!(rt.find("file-dependencies").is_some());
    click(&mut rt, "file-recheck");
    drain(&mut rt);
    assert!(!rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.issues.len(), 1);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("1 resource issue"))
    );
    assert!(
        rt.state.files.dependencies.issues[0]
            .expected
            .contains("test.audio")
    );
    key(&mut rt, Key::Escape, Mods::NONE);
    click(&mut rt, "project");
    click(&mut rt, "project-dependencies");
    assert!(rt.find("file-dependencies").is_some());
    key(&mut rt, Key::Escape, Mods::NONE);
    rt.update(|s, _| {
        assert!(s.apply(Command::DeleteNode(id)));
    });
    drain(&mut rt);
    assert!(rt.state.files.ready());
    assert!(rt.state.project().requirements.is_empty());
    rt.update(|s, _| s.history(false));
    drain(&mut rt);
    assert!(!rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.issues[0].nodes, [id]);
}

#[test]
fn replacing_a_saved_unresolved_draft_clears_the_previous_warning_panel() {
    let (mut rt, id) = draft();
    let dir = tempdir().unwrap();
    let mut p = rt.state.project().clone();
    p.requirements.push(Requirement {
        kind: "VST3".into(),
        product_id: "test.audio".into(),
        name: "Unknown".into(),
        vendor: "Example".into(),
        version: "7.3".into(),
        nodes: vec![id],
        state: None,
    });
    let mut files = ProjectFiles::scratch();
    files.save_as(&p, dir.path(), "Unresolved").unwrap();
    rt.update(|s, _| s.install_project(Loaded::new(files, p, Time::ZERO)));
    rt.frame(0.);
    click(&mut rt, "file-close");
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(113.)));
    });
    click(&mut rt, "project");
    click(&mut rt, "project-blank");
    click(&mut rt, "file-save");
    drain(&mut rt);
    assert_eq!(rt.state.project().name, "Untitled");
    assert!(rt.state.files.ready());
    assert!(rt.find("file-dependencies").is_none());
}
