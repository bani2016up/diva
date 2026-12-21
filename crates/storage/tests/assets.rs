use diva_domain::{Command::*, *};
use diva_storage::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav")
}

fn source() -> TempDir {
    let bank = tempdir().unwrap();
    let dir = bank.path();
    fs::create_dir_all(dir.join("Definitions/More")).unwrap();
    fs::write(dir.join("piano.sfz"), "#include \"Definitions/base.sfz\"\n").unwrap();
    fs::write(
        dir.join("Definitions/base.sfz"),
        "#include \"More/note.sfz\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("Definitions/More/note.sfz"),
        "<region> key=60 sample=note.wav\n",
    )
    .unwrap();
    fs::copy(sample(), dir.join("Definitions/More/note.wav")).unwrap();
    bank
}

fn assign(files: &mut ProjectFiles, s: &mut Session, directory: &Path) -> Id {
    let node = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let (patch, assets) = files
        .collect(&directory.join("piano.sfz"), "Studio", "2026-01-03")
        .unwrap();
    let id = node.id;
    s.execute(Compound(vec![AddNode(node), SetPatch(id, patch, assets)]))
        .unwrap();
    id
}

fn fixture() -> (TempDir, ProjectFiles, Session, Id) {
    let parent = tempdir().unwrap();
    let (mut files, project) = ProjectFiles::create(parent.path(), "Source").unwrap();
    let mut s = Session::new(project).unwrap();
    let owner = assign(&mut files, &mut s, source().path());
    files.save(s.project()).unwrap();
    (parent, files, s, owner)
}

#[test]
fn nested_includes_and_same_filenames_are_portable_without_the_original_library() {
    let parent = tempdir().unwrap();
    let (mut files, project) = ProjectFiles::create(parent.path(), "Source").unwrap();
    let mut s = Session::new(project).unwrap();
    let id = assign(&mut files, &mut s, source().path());
    let other = assign(&mut files, &mut s, source().path());
    let project = s.project();
    assert_eq!(project.assets.len(), 8);
    for asset in &project.assets {
        assert!(asset.path.starts_with("Assets/"));
        assert!(asset.bytes > 0);
        assert_eq!(asset.checksum.len(), 64);
    }
    let scratch = files.check(project);
    assert!(scratch.is_ready(), "{:?}", scratch.issues);
    assert_ne!(scratch.paths[&id], scratch.paths[&other]);
    files.save(project).unwrap();
    let saved = files.check(project);
    assert!(saved.paths[&id].starts_with(files.root().unwrap()));
    assert!(!saved.paths[&id].starts_with(scratch.paths[&id].parent().unwrap()));
    let moved = parent.path().join("Moved");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    let (reopened, copy) = ProjectFiles::open(&moved).unwrap();
    assert_eq!(copy, *project);
    let checked = reopened.check(&copy);
    assert!(checked.is_ready(), "{:?}", checked.issues);
    assert!(checked.paths[&other].starts_with(moved.canonicalize().unwrap()));
    assert_eq!(
        diva_engine::inspect_patch(&checked.paths[&id])
            .unwrap()
            .regions,
        1
    );
}

#[test]
fn missing_corrupt_and_external_dependencies_remain_editable_and_report_every_affected_node() {
    let (_parent, files, s, owner) = fixture();
    let root = files.root().unwrap();
    let mut project = s.project().clone();
    let mut layer = project.node(owner).unwrap().clone();
    layer.id = Id::new();
    let both = vec![owner, layer.id];
    project.nodes.push(layer);
    project.requirements.push(Requirement {
        kind: "VST3".into(),
        product_id: "example.rev".into(),
        name: "Reverb".into(),
        vendor: "Example".into(),
        version: "2.0".into(),
        nodes: vec![owner],
        state: None,
    });
    files.save(&project).unwrap();
    let wave = project
        .assets
        .iter()
        .find(|a| a.kind == AssetKind::Sample)
        .unwrap();
    let include = project
        .assets
        .iter()
        .find(|a| a.kind == AssetKind::Include)
        .unwrap();
    let backup = tempdir().unwrap();
    fs::rename(root.join(&wave.path), backup.path().join("saved.wav")).unwrap();
    fs::copy(root.join(&include.path), backup.path().join("include.sfz")).unwrap();
    fs::write(root.join(&include.path), b"bad").unwrap();
    let (opened, mut editable) = ProjectFiles::open(root).unwrap();
    let report = opened.check(&editable);
    assert!(!report.is_ready());
    assert_eq!(report.issues.len(), 3, "{:?}", report.issues);
    assert!(report.paths.is_empty());
    for asset in [wave, include] {
        let issue = report
            .issues
            .iter()
            .find(|i| i.asset == Some(asset.id))
            .unwrap();
        assert_eq!(issue.nodes, both);
        assert_eq!(issue.expected, asset.path);
        assert_eq!(issue.version, "2026-01-03");
        assert!(!issue.reason.is_empty());
    }
    let host = report.issues.iter().find(|i| i.asset.is_none()).unwrap();
    assert!(host.expected.contains("Reverb") && host.expected.contains("example.rev"));
    assert_eq!(host.version, "2.0");
    editable.bpm = 76.;
    opened.save(&editable).unwrap();
    assert_eq!(ProjectFiles::open(root).unwrap().1, editable);
    assert!(opened.locate(&editable, include.id, &sample()).is_err());
    assert_eq!(fs::read(root.join(&include.path)).unwrap(), b"bad");
    opened
        .locate(&editable, include.id, &backup.path().join("include.sfz"))
        .unwrap();
    opened
        .locate(&editable, wave.id, &backup.path().join("saved.wav"))
        .unwrap();
    let after = opened.check(&editable);
    assert_eq!(after.issues.len(), 1);
    assert!(!after.is_ready());
    editable.requirements.clear();
    assert!(opened.check(&editable).is_ready());
}

#[test]
fn broken_imports_and_cancelled_saves_keep_the_working_patch_and_previous_manifest() {
    let (_parent, mut files, mut s, owner) = fixture();
    let previous = s.snapshot();
    let bank = source();
    let file = bank.path().join("piano.sfz");
    fs::write(&file, "<region> sample=missing.wav").unwrap();
    let error = files.collect(&file, "Bad", "1").unwrap_err().to_string();
    assert!(error.contains("missing.wav"), "{error}");
    assert_eq!(s.snapshot(), previous);
    let valid = source();
    let (patch, assets) = files
        .collect(&valid.path().join("piano.sfz"), "New", "1")
        .unwrap();
    s.execute(SetPatch(owner, patch, assets)).unwrap();
    let mut calls = 0;
    assert!(matches!(
        files.save_cancellable(s.project(), || {
            calls += 1;
            calls >= 3
        }),
        Err(StorageError::Cancelled)
    ));
    assert_eq!(
        ProjectFiles::open(files.root().unwrap()).unwrap().1,
        *previous
    );
    assert!(files.check(s.project()).is_ready());
    files.save(s.project()).unwrap();
    assert!(s.undo());
    assert_eq!(s.snapshot(), previous);
    assert!(files.check(s.project()).is_ready());
    assert!(s.redo());
    assert!(files.check(s.project()).is_ready());
}

#[test]
fn save_as_keeps_access_to_assets_needed_by_undo_even_when_the_new_revision_is_empty() {
    let (parent, mut files, mut s, owner) = fixture();
    s.execute(DeleteNode(owner)).unwrap();
    assert!(s.project().assets.is_empty());
    files.save_as(s.project(), parent.path(), "Copy").unwrap();
    assert!(s.undo());
    assert!(files.check(s.project()).is_ready());
    files.save(s.project()).unwrap();
    let root = files.root().unwrap();
    let (fresh, loaded) = ProjectFiles::open(root).unwrap();
    assert!(fresh.check(&loaded).is_ready());
    assert!(fresh.check(&loaded).paths[&owner].starts_with(root));
}

#[test]
fn open_and_save_reject_manifest_traversal_absolute_paths_and_escaping_links() {
    let (_parent, files, s, _) = fixture();
    let root = files.root().unwrap();
    let manifest = root.join("project.diva.json");
    let safe = fs::read(&manifest).unwrap();
    for path in [
        "../outside.sfz",
        "/etc/passwd",
        "Assets/foo/../../outside",
        "Assets/C:\\bank\\sample",
        "Exports/patch.sfz",
    ] {
        let mut bad = s.project().clone();
        bad.assets[0].path = path.into();
        assert!(files.save(&bad).is_err(), "{path}");
        assert_eq!(fs::read(&manifest).unwrap(), safe);
        fs::write(&manifest, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(ProjectFiles::open(root).is_err(), "{path}");
        fs::write(&manifest, &safe).unwrap();
    }
    let outside = tempdir().unwrap();
    let wave = s
        .project()
        .assets
        .iter()
        .find(|a| a.kind == AssetKind::Sample)
        .unwrap();
    let old = root.join(&wave.path);
    let external = outside.path().join("sample.wav");
    fs::rename(&old, &external).unwrap();
    std::os::unix::fs::symlink(&external, &old).unwrap();
    assert!(ProjectFiles::open(root).is_err());
    assert!(files.save(s.project()).is_err());
    assert!(!files.check(s.project()).is_ready());
    assert!(files.locate(s.project(), wave.id, &external).is_err());
}

#[test]
fn manifest_cannot_silently_leave_a_sample_untracked_or_follow_an_escaping_sfz_reference() {
    let (_parent, files, s, _) = fixture();
    let root = files.root().unwrap();
    let mut project = s.project().clone();
    project
        .assets
        .retain(|asset| asset.kind != AssetKind::Sample);
    fs::write(
        root.join("project.diva.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    let (opened, missing) = ProjectFiles::open(root).unwrap();
    assert!(!opened.check(&missing).is_ready());
    let main = project
        .assets
        .iter()
        .find(|asset| asset.kind == AssetKind::Definition)
        .unwrap();
    fs::write(root.join(&main.path), "<region> sample=../../escape.wav").unwrap();
    assert!(ProjectFiles::open(root).is_err());
}

#[test]
fn same_size_corruption_is_detected_and_save_as_preserves_the_unresolved_reference() {
    let (parent, mut files, s, _) = fixture();
    let wave = s
        .project()
        .assets
        .iter()
        .find(|a| a.kind == AssetKind::Sample)
        .unwrap();
    let path = files.root().unwrap().join(&wave.path);
    let mut invalid = fs::read(&path).unwrap();
    *invalid.last_mut().unwrap() ^= 1;
    fs::write(&path, &invalid).unwrap();
    let report = files.check(s.project());
    assert_eq!(report.issues.len(), 1);
    assert!(report.issues[0].reason.contains("checksum"));
    files
        .save_as(s.project(), parent.path(), "Rescued")
        .unwrap();
    let (rescued, loaded) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_eq!(loaded, *s.project());
    assert!(!rescued.check(&loaded).is_ready());
    rescued.locate(&loaded, wave.id, &sample()).unwrap();
    assert!(rescued.check(&loaded).is_ready());
    assert_eq!(fs::read(path).unwrap(), invalid);
}

#[test]
fn a_replaced_project_root_cannot_redirect_reads_or_saves_to_another_folder() {
    let (parent, files, s, _) = fixture();
    let root = files.root().unwrap();
    let moved = parent.path().join("Moved");
    fs::rename(root, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, root).unwrap();
    let mut changed = s.project().clone();
    changed.bpm = 112.;
    assert!(files.save(&changed).is_err());
    assert!(!files.check(&changed).is_ready());
    assert_eq!(ProjectFiles::open(&moved).unwrap().1, *s.project());
}

#[test]
fn cancel_during_save_as_removes_staged_banks_and_allows_the_same_folder_on_retry() {
    let (parent, mut files, s, _) = fixture();
    let original = files.root().unwrap().to_path_buf();
    let copy = parent.path().join("Portable");
    fs::create_dir(&copy).unwrap();
    let mut processed = 0;
    let result = files.save_as_cancellable(s.project(), parent.path(), "Portable", || {
        processed += 1;
        processed >= 3
    });
    assert!(matches!(result, Err(StorageError::Cancelled)));
    assert_eq!(files.root().unwrap(), original);
    assert_eq!(fs::read_dir(&copy).unwrap().count(), 0);
    assert_eq!(ProjectFiles::open(&original).unwrap().1, *s.project());
    files
        .save_as(s.project(), parent.path(), "Portable")
        .unwrap();
    let (reopened, portable) = ProjectFiles::open(&copy).unwrap();
    assert!(reopened.check(&portable).is_ready());
    assert_eq!(portable, *s.project());
}

#[test]
fn undo_after_save_as_keeps_the_hidden_bank_when_the_previous_project_moves() {
    let (parent, original, session, owner) = fixture();
    let old = original.root().unwrap().to_owned();
    drop((original, session));
    let (mut files, opened) = ProjectFiles::open(&old).unwrap();
    let mut session = Session::new(opened).unwrap();
    session.execute(DeleteNode(owner)).unwrap();
    files
        .save_as(session.project(), parent.path(), "Copy")
        .unwrap();
    fs::rename(old, parent.path().join("Moved")).unwrap();
    assert!(session.undo());
    assert!(files.check(session.project()).is_ready());
    files.save(session.project()).unwrap();
    let (fresh, loaded) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert!(fresh.check(&loaded).is_ready());
    assert!(session.redo());
    assert!(session.project().assets.is_empty());
    assert!(session.undo());
    assert!(files.check(session.project()).is_ready());
}

#[test]
fn repairing_an_unresolved_hidden_bank_after_save_as_never_edits_the_previous_project() {
    let (parent, original, session, owner) = fixture();
    let old = original.root().unwrap().to_owned();
    drop((original, session));
    let (mut files, opened) = ProjectFiles::open(&old).unwrap();
    let hit = opened
        .assets
        .iter()
        .find(|a| a.kind == AssetKind::Sample)
        .unwrap()
        .clone();
    let lost = old.join(&hit.path);
    fs::remove_file(&lost).unwrap();
    let mut session = Session::new(opened).unwrap();
    session.execute(DeleteNode(owner)).unwrap();
    files
        .save_as(session.project(), parent.path(), "Copy")
        .unwrap();
    assert!(session.undo());
    assert!(!files.check(session.project()).is_ready());
    files.locate(session.project(), hit.id, &sample()).unwrap();
    assert!(!lost.exists(), "Locate wrote to the previous project");
    assert!(files.check(session.project()).is_ready());
    files.save(session.project()).unwrap();
    assert!(files.root().unwrap().join(hit.path).is_file());
}

fn untrack_sample(path: &Path) {
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let assets = json["assets"].as_array_mut().unwrap();
    let len = assets.len();
    assets.retain(|a| a["kind"] != "sample");
    assert_eq!(assets.len() + 1, len);
    fs::write(path, serde_json::to_vec(&json).unwrap()).unwrap();
}

#[test]
fn autosave_incomplete_sfz_inventory_cannot_displace_a_playable_copy() {
    let (_parent, files, s, _) = fixture();
    let mut p = s.project().clone();
    p.bpm = 127.;
    let first = files.autosave(&p, 2, || false).unwrap().unwrap();
    p.bpm = 133.;
    let second = files.autosave(&p, 2, || false).unwrap().unwrap();
    untrack_sample(&second.path);
    let (other, broken) = ProjectFiles::open(&second.path).unwrap();
    assert!(!other.check(&broken).is_ready());
    files.retry_retention(1).unwrap();
    assert!(first.path.exists());
    assert!(second.path.exists());
    let (good, prior) = ProjectFiles::open(&first.path).unwrap();
    assert!(good.check(&prior).is_ready());
}

#[test]
fn autosave_checks_all_sfz_references_on_edit_and_idle_after_reopen() {
    let (_parent, files, s, _) = fixture();
    let mut p = s.project().clone();
    p.bpm = 127.;
    let first = files.autosave(&p, 1, || false).unwrap().unwrap();
    let root = files.root().unwrap();
    files.save(&p).unwrap();
    untrack_sample(&root.join(MANIFEST));
    let (other, mut broken) = ProjectFiles::open(root).unwrap();
    assert!(!other.check(&broken).is_ready());
    let idle = other.autosave(&broken, 1, || false);
    broken.bpm = 131.;
    let edited = other.autosave(&broken, 1, || false);
    assert!(
        edited.is_err(),
        "a partial bank cannot become the newest snapshot"
    );
    assert!(
        idle.is_err(),
        "a partial bank must not count as a verified copy"
    );
    assert!(first.path.exists());
    assert_eq!(other.autosaves(broken.id).unwrap().len(), 1);
}
