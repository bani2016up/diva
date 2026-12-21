use diva_domain::*;
use diva_storage::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn create_rejects_nonempty_collisions_bad_names_and_links_but_adopts_an_empty_child() {
    let parent = tempdir().unwrap();
    let place = parent.path().join("Studio");
    fs::create_dir(&place).unwrap();
    let (files, project) = ProjectFiles::create(parent.path(), "Studio").unwrap();
    assert_eq!(files.root().unwrap(), place.canonicalize().unwrap());
    assert_eq!(project.name, "Studio");
    assert!(fs::read_dir(&place).unwrap().next().is_none());
    fs::write(place.join("keep.txt"), b"mine").unwrap();
    for bad in [
        "Studio",
        "",
        "  ",
        ".",
        "..",
        "../Other",
        "Parent/Other",
        "C:\\test",
        "/tmp",
    ] {
        assert!(ProjectFiles::create(parent.path(), bad).is_err(), "{bad}");
    }
    assert_eq!(fs::read(place.join("keep.txt")).unwrap(), b"mine");
    let outside = tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), parent.path().join("Link")).unwrap();
    assert!(ProjectFiles::create(parent.path(), "Link").is_err());
}

#[test]
fn save_publishes_utf8_json_restores_content_and_keeps_history_in_the_live_session_only() {
    let parent = tempdir().unwrap();
    let (files, project) = ProjectFiles::create(parent.path(), "Après").unwrap();
    let mut session = Session::new(project).unwrap();
    let osc = Node::new(NodeKind::Oscillator, "Chords", 0., 0.);
    let mut pattern = Pattern::new("One", Time::ONE);
    pattern
        .notes
        .push(Note::new(60, Time::ZERO, Time::new(1, 7), 120));
    let placement = Placement::new(osc.id, &pattern, Time::new(129, 4));
    session
        .execute(Command::Compound(vec![
            Command::AddNode(osc),
            Command::AddPattern(pattern),
            Command::AddPlacement(placement),
        ]))
        .unwrap();
    let snapshot = session.snapshot();
    let revision = session.revision();
    session.execute(Command::SetTempo(99.)).unwrap();
    files.save(&snapshot).unwrap();
    session.mark_saved(revision);
    assert!(session.is_dirty());
    let manifest = files.root().unwrap().join("project.diva.json");
    let text = fs::read_to_string(&manifest).unwrap();
    assert!(text.contains("Après"));
    let fields = serde_json::from_str::<serde_json::Value>(&text).unwrap();
    assert_eq!(fields["format"], "Diva");
    assert_eq!(fields["schemaVersion"], 1);
    assert!(fields.get("history").is_none());
    let (reopened, loaded) = ProjectFiles::open(&manifest).unwrap();
    assert_eq!(loaded.length, Time::bars(34));
    assert_eq!(loaded, *snapshot);
    assert_eq!(reopened.root(), files.root());
    assert!(session.undo());
    assert!(!session.is_dirty());
    assert!(session.can_undo());
    assert!(!Session::new(loaded).unwrap().can_undo());
}

#[test]
fn cancellation_and_invalid_revisions_leave_the_last_readable_manifest_untouched() {
    let parent = tempdir().unwrap();
    let (files, project) = ProjectFiles::create(parent.path(), "Song").unwrap();
    files.save(&project).unwrap();
    let root = files.root().unwrap();
    let bytes = fs::read(root.join("project.diva.json")).unwrap();
    let mut candidate = project.clone();
    candidate.bpm = 201.;
    assert!(matches!(
        files.save_cancellable(&candidate, || true),
        Err(StorageError::Cancelled)
    ));
    candidate.bpm = f64::NAN;
    assert!(files.save(&candidate).is_err());
    assert_eq!(fs::read(root.join("project.diva.json")).unwrap(), bytes);
    assert_eq!(ProjectFiles::open(root).unwrap().1, project);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn open_rejects_unsupported_versions_corrupt_graph_and_partial_json() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("project.diva.json");
    let original = Project::new("Song");
    let mut corrupt = original.clone();
    corrupt.schema_version = 2;
    fs::write(&path, serde_json::to_vec(&corrupt).unwrap()).unwrap();
    assert!(ProjectFiles::open(&path).is_err());
    corrupt = original.clone();
    corrupt.nodes.clear();
    fs::write(&path, serde_json::to_vec(&corrupt).unwrap()).unwrap();
    assert!(ProjectFiles::open(&path).is_err());
    fs::write(&path, b"{").unwrap();
    assert!(ProjectFiles::open(&path).is_err());
    assert!(ProjectFiles::scratch().save(&original).is_err());
}

#[test]
fn save_as_rebinds_only_after_success_and_never_overwrites_a_nonempty_folder() {
    let parent = tempdir().unwrap();
    let project = Project::new("Untitled");
    let mut files = ProjectFiles::scratch();
    files.save_as(&project, parent.path(), "First").unwrap();
    let old = files.root().unwrap().to_path_buf();
    assert!(files.save_as(&project, parent.path(), "First").is_err());
    assert_eq!(files.root().unwrap(), old);
    files.save_as(&project, parent.path(), "Second").unwrap();
    assert_ne!(files.root().unwrap(), old);
    assert_eq!(ProjectFiles::open(&old).unwrap().1, project);
    assert_eq!(
        ProjectFiles::open(files.root().unwrap()).unwrap().1,
        project
    );
}
