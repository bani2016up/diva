use diva_domain::Project;
use diva_storage::{MANIFEST, ProjectFiles, Recovery};
use std::fs;
use tempfile::tempdir;

#[test]
fn recovery_obeys_committed_save_order_and_never_touches_manual_content() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Lost").unwrap();
    files.save(&p).unwrap();
    let manual = files.root().unwrap().join(MANIFEST);
    let initial = fs::read(&manual).unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.name = "Phrase".into();
    let first = files.autosave(&p, 100, || false).unwrap().unwrap();
    // A concurrent launcher cannot claim this live session.
    assert!(Recovery::resume(&state).unwrap().is_none());
    assert!(Recovery::start(&state, &files, p.id).is_err());
    let mut broken = p.clone();
    broken.bpm = 170.;
    let newest = files.autosave(&broken, 100, || false).unwrap().unwrap();
    fs::write(&newest.path, b"{").unwrap();
    fs::write(newest.path.with_file_name(".staging"), b"{").unwrap();
    drop(token); // Abrupt termination releases the OS lock without clearing the marker.
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project, p);
    assert_eq!(recovered.timestamp_ms, first.timestamp_ms);
    assert!(recovered.autosave && recovered.fallback);
    assert_eq!(fs::read(&manual).unwrap(), initial);
    assert!(Recovery::resume(&state).unwrap().is_none());
    // Crash during recovery itself. The valid snapshot must remain recoverable.
    drop(recovered);
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    let mut p = recovered.project;
    p.name = "Explicit save".into();
    recovered.files.save(&p).unwrap();
    drop(recovered.session);
    let latest = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(latest.project, p);
    assert!(!latest.autosave && !latest.fallback);
    latest.session.finish().unwrap();
    assert!(Recovery::resume(&state).unwrap().is_none());
}

#[test]
fn recovery_never_resurrects_edits_discarded_in_an_earlier_session() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Original").unwrap();
    files.save(&p).unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.name = "Discard me".into();
    let first = files.autosave(&p, 100, || false).unwrap().unwrap();
    token.finish().unwrap();
    assert!(Recovery::resume(&state).unwrap().is_none());
    let (manual, original) = ProjectFiles::open(files.root().unwrap()).unwrap();
    drop(Recovery::start(&state, &manual, original.id).unwrap());
    let result = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(result.project, original);
    result.session.finish().unwrap();
    assert!(first.path.exists()); // The older snapshot remains browsable.
}

#[test]
fn recovery_checks_identity_and_keeps_unavailable_folders_pending() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.name = "Recover me".into();
    files.autosave(&p, 100, || false).unwrap().unwrap();
    drop(token);
    let original = files.root().unwrap();
    let offline = dir.path().join("Moved");
    fs::rename(original, &offline).unwrap();
    assert!(Recovery::resume(&state).is_err());
    let (other, unrelated) = ProjectFiles::create(dir.path(), "Song").unwrap();
    other.save(&unrelated).unwrap();
    assert!(Recovery::resume(&state).is_err());
    assert_eq!(ProjectFiles::open(original).unwrap().1, unrelated);
    fs::rename(original, dir.path().join("Other")).unwrap();
    fs::rename(&offline, original).unwrap();
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project, p);
    recovered.session.finish().unwrap();
}

#[test]
fn recovery_handles_new_projects_scratch_examples_and_damaged_manual_files() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let mut p = Project::new("Example");
    let scratch = ProjectFiles::scratch();
    let token = Recovery::start(&state, &scratch, p.id).unwrap();
    p.bpm = 177.;
    token
        .autosave_files(&scratch)
        .unwrap()
        .autosave(&p, 100, || false)
        .unwrap();
    drop(token);
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project, p);
    assert!(recovered.session.needs_save_as());
    recovered.session.finish().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "New").unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    files.autosave(&p, 100, || false).unwrap();
    drop(token);
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project, p);
    assert!(!recovered.session.needs_save_as());
    p.bpm = 135.;
    recovered.files.save(&p).unwrap();
    fs::write(files.root().unwrap().join(MANIFEST), b"bad manual").unwrap();
    drop(recovered);
    let fallback = Recovery::resume(&state).unwrap().unwrap();
    assert!(fallback.autosave && fallback.fallback && fallback.session.needs_save_as());
    assert_ne!(fallback.project.bpm, p.bpm);
    assert_eq!(
        fs::read(files.root().unwrap().join(MANIFEST)).unwrap(),
        b"bad manual"
    );
    fallback.session.finish().unwrap();
}

#[test]
fn a_new_edit_matching_an_old_discarded_snapshot_still_belongs_to_the_active_session() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let previous = Recovery::start(&state, &files, p.id).unwrap();
    p.bpm = 163.;
    files.autosave(&p, 100, || false).unwrap();
    previous.finish().unwrap();
    let (files, mut reopened) = ProjectFiles::open(files.root().unwrap()).unwrap();
    let current = Recovery::start(&state, &files, reopened.id).unwrap();
    reopened.bpm = 163.;
    assert!(files.autosave(&reopened, 100, || false).unwrap().is_some());
    assert!(files.autosave(&reopened, 100, || false).unwrap().is_none());
    drop(current);
    let restored = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(restored.project, reopened);
    restored.session.finish().unwrap();
}

#[test]
fn recovery_skips_an_open_session_in_a_separate_process_and_reclaims_a_crashed_writer() {
    const CHILD: &str = "DIVA_RECOVERY_TEST_DIRECTORY";
    if let Some(folder) = std::env::var_os(CHILD) {
        let dir = std::path::PathBuf::from(folder);
        let state = dir.join("Recovery");
        assert!(Recovery::resume(&state).unwrap().is_none());
        let (files, mut p) = ProjectFiles::create(&dir, "Second").unwrap();
        let _active = Recovery::start(&state, &files, p.id).unwrap();
        p.name = "Concurrent edit".into();
        files.autosave(&p, 100, || false).unwrap();
        let partial = files.root().unwrap().join("Autosave").join(".interrupted");
        fs::write(partial, b"{").unwrap();
        std::process::exit(42);
    }
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, p) = ProjectFiles::create(dir.path(), "Active").unwrap();
    files.save(&p).unwrap();
    let live = Recovery::start(&state, &files, p.id).unwrap();
    let exit = std::process::Command::new(std::env::current_exe().unwrap())
        .env(CHILD, dir.path())
        .arg("--exact")
        .arg("recovery_skips_an_open_session_in_a_separate_process_and_reclaims_a_crashed_writer")
        .status()
        .unwrap();
    assert_eq!(exit.code(), Some(42));
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project.name, "Concurrent edit");
    recovered.session.finish().unwrap();
    assert!(Recovery::resume(&state).unwrap().is_none());
    live.finish().unwrap();
}

#[test]
fn recovery_preserves_the_intentionally_opened_version_if_no_new_edits_were_published() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 165.;
    let prior = files.autosave(&p, 100, || false).unwrap().unwrap();
    p.bpm = 87.;
    files.save(&p).unwrap();
    let (opened, earlier) = ProjectFiles::open(&prior.path).unwrap();
    drop(Recovery::start(&state, &opened, earlier.id).unwrap());
    let restored = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(restored.project, earlier);
    assert!(restored.autosave);
    restored.session.finish().unwrap();
    assert_eq!(ProjectFiles::open(files.root().unwrap()).unwrap().1, p);
}

#[test]
fn recovery_does_not_skip_newer_work_because_an_unrelated_file_claims_the_largest_sequence() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let backups = files.root().unwrap().join("Autosave");
    fs::create_dir(&backups).unwrap();
    let foreign = backups.join(format!(
        "Diva-{}-18446744073709551615-00000000000000000000.diva.json",
        p.id
    ));
    fs::write(&foreign, b"unfinished").unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.name = "Keep this take".into();
    files.autosave(&p, 100, || false).unwrap().unwrap();
    drop(token);
    let restored = Recovery::resume(&state).unwrap().unwrap();
    assert!(restored.autosave);
    assert_eq!(restored.project, p);
    restored.files.save(&restored.project).unwrap();
    restored.session.finish().unwrap();
    assert_eq!(fs::read(foreign).unwrap(), b"unfinished");
}

#[test]
fn recovery_second_manual_save_checks_the_owner_again() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 110.;
    let snap = files.autosave(&p, 100, || false).unwrap().unwrap();
    let (restored, mut edited) = ProjectFiles::open(&snap.path).unwrap();
    restored.save(&edited).unwrap();
    let (other, unrelated) = ProjectFiles::create(dir.path(), "Different").unwrap();
    other.save(&unrelated).unwrap();
    let target = restored.root().unwrap().join(MANIFEST);
    fs::copy(other.root().unwrap().join(MANIFEST), &target).unwrap();
    let bytes = fs::read(&target).unwrap();
    edited.bpm = 128.;
    assert!(restored.save(&edited).is_err());
    assert_eq!(fs::read(target).unwrap(), bytes);
}

#[test]
fn recovery_order_survives_moving_the_snapshot_directory_after_open() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let root = files.root().unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.bpm = 122.;
    let a = files.autosave(&p, 100, || false).unwrap().unwrap();
    token.finish().unwrap();
    let (opened, mut edit) = ProjectFiles::open(root).unwrap();
    let token = Recovery::start(&state, &opened, p.id).unwrap();
    fs::rename(root.join("Autosave"), dir.path().join("Archive")).unwrap();
    edit.bpm = 88.;
    let b = opened.autosave(&edit, 100, || false).unwrap().unwrap();
    drop(token);
    let restored = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(restored.project, edit);
    assert!(b.sequence > a.sequence);
    restored.session.finish().unwrap();
}

#[test]
fn recovery_explicit_open_skips_the_lease_for_a_different_song_in_the_same_folder() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "First").unwrap();
    files.save(&p).unwrap();
    let root = files.root().unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.bpm = 137.;
    files.autosave(&p, 100, || false).unwrap();
    drop(token);
    let original = fs::read(root.join(MANIFEST)).unwrap();
    let (other, unrelated) = ProjectFiles::create(dir.path(), "Second").unwrap();
    other.save(&unrelated).unwrap();
    fs::copy(other.root().unwrap().join(MANIFEST), root.join(MANIFEST)).unwrap();
    assert!(Recovery::resume_at(&state, root).unwrap().is_none());
    assert_eq!(ProjectFiles::open(root).unwrap().1, unrelated);
    fs::write(root.join(MANIFEST), original).unwrap();
    let recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project, p);
    recovered.session.finish().unwrap();
}

#[test]
fn recovery_does_not_restore_discarded_snapshots_if_the_history_was_unreadable_on_open() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Hidden").unwrap();
    p.bpm = 117.;
    files.save(&p).unwrap();
    let root = files.root().unwrap();
    let history = root.join("Autosave");
    let archive = dir.path().join("Away");
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.bpm = 108.;
    let discarded = files.autosave(&p, 100, || false).unwrap().unwrap();
    token.finish().unwrap();
    fs::rename(&history, &archive).unwrap();
    fs::write(&history, b"blocked").unwrap();
    let (opened, project) = ProjectFiles::open(root).unwrap();
    let token = Recovery::start(&state, &opened, project.id).unwrap();
    fs::remove_file(&history).unwrap();
    fs::rename(&archive, &history).unwrap();
    drop(token);
    let mut recovered = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(recovered.project.bpm, 117.);
    recovered.project.bpm = 135.;
    let new = recovered
        .files
        .autosave(&recovered.project, 100, || false)
        .unwrap()
        .unwrap();
    assert!(new.sequence > discarded.sequence);
    drop(recovered);
    let resumed = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(resumed.project.bpm, 135.);
    resumed.session.finish().unwrap();
}

#[test]
fn recovery_finish_keeps_a_replacement_marker_at_the_same_path() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, p) = ProjectFiles::create(dir.path(), "Replaced").unwrap();
    files.save(&p).unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    let path = fs::read_dir(&state)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::rename(&path, dir.path().join("original")).unwrap();
    fs::write(&path, b"other session").unwrap();
    assert!(token.finish().is_err());
    assert_eq!(fs::read(path).unwrap(), b"other session");
}

#[test]
fn recovery_skips_an_archived_discard_even_if_it_returns_after_open() {
    for repeat in [false, true] {
        let dir = tempdir().unwrap();
        let state = dir.path().join("Recovery");
        let (files, mut p) = ProjectFiles::create(dir.path(), "Retained").unwrap();
        p.bpm = 117.;
        files.save(&p).unwrap();
        let root = files.root().unwrap();
        let history = root.join("Autosave");
        let away = dir.path().join("Away");
        let token = Recovery::start(&state, &files, p.id).unwrap();
        p.bpm = 108.;
        files.autosave(&p, 100, || false).unwrap().unwrap();
        token.finish().unwrap();
        fs::rename(&history, &away).unwrap();
        let (opened, project) = ProjectFiles::open(root).unwrap();
        let token = Recovery::start(&state, &opened, project.id).unwrap();
        fs::rename(&away, &history).unwrap();
        if repeat {
            // Deliberately replaying the same edit must commit it to this session.
            assert!(opened.autosave(&p, 100, || false).unwrap().is_some());
        }
        drop(token);
        let recovered = Recovery::resume(&state).unwrap().unwrap();
        assert_eq!(recovered.project.bpm, if repeat { 108. } else { 117. });
        recovered.session.finish().unwrap();
    }
}

#[test]
fn recovery_never_publishes_to_another_copy_occupying_the_same_path() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (mut files, mut p) = ProjectFiles::create(dir.path(), "First").unwrap();
    files.save(&p).unwrap();
    let root = files.root().unwrap().to_owned();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.bpm = 123.;
    files.autosave(&p, 100, || false).unwrap().unwrap();
    drop(token);
    let mut repaired = Recovery::resume(&state).unwrap().unwrap();
    p.bpm = 141.;
    files.save_as(&p, dir.path(), "Other").unwrap();
    p.bpm = 144.;
    files.autosave(&p, 100, || false).unwrap().unwrap();
    p.bpm = 145.;
    files.autosave(&p, 100, || false).unwrap().unwrap();
    let copy = files.root().unwrap();
    let bytes = fs::read(copy.join(MANIFEST)).unwrap();
    let moved = dir.path().join("Moved");
    fs::rename(&root, &moved).unwrap();
    fs::rename(copy, &root).unwrap();
    repaired.project.bpm = 167.;
    assert!(repaired.files.retry_retention(1).is_err());
    assert!(
        repaired
            .files
            .autosave(&repaired.project, 100, || false)
            .is_err()
    );
    assert!(repaired.files.save(&repaired.project).is_err());
    assert_eq!(fs::read(root.join(MANIFEST)).unwrap(), bytes);
    assert_eq!(fs::read_dir(root.join("Autosave")).unwrap().count(), 2);
    drop(repaired);
    let again = Recovery::resume_at(&state, &moved).unwrap().unwrap();
    assert_eq!(again.project.bpm, 123.);
    again.session.finish().unwrap();
}

#[test]
fn recovery_protects_manual_files_with_unsafe_asset_paths_and_keeps_autosave() {
    use diva_domain::{Command, Node, NodeKind, Session};
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (mut files, p) = ProjectFiles::create(dir.path(), "Unsafe").unwrap();
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let asset = files.collect_recording(&sample).unwrap();
    let inst = Node::new(NodeKind::Instrument, "Local", 0., 0.);
    let id = inst.id;
    let mut session = Session::new(p).unwrap();
    session
        .execute(Command::Compound(vec![
            Command::AddNode(inst),
            Command::SetRecordings(id, vec![asset.id], vec![asset]),
        ]))
        .unwrap();
    let mut p = session.project().clone();
    files.save(&p).unwrap();
    let token = Recovery::start(&state, &files, p.id).unwrap();
    p.bpm = 112.;
    files.autosave(&p, 100, || false).unwrap().unwrap();
    let manual = files.root().unwrap().join(MANIFEST);
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&manual).unwrap()).unwrap();
    raw["assets"][0]["path"] = "../outside.wav".into();
    let bytes = serde_json::to_vec(&raw).unwrap();
    fs::write(&manual, &bytes).unwrap();
    drop(token);
    let mut restored = Recovery::resume(&state).unwrap().unwrap();
    assert!(restored.files.needs_save_as() && restored.session.needs_save_as());
    restored.project.bpm = 133.;
    assert!(
        restored
            .files
            .autosave(&restored.project, 100, || false)
            .unwrap()
            .is_some()
    );
    assert_eq!(fs::read(manual).unwrap(), bytes);
    restored.session.finish().unwrap();
}

#[test]
fn recovery_explicit_open_only_claims_the_requested_manifest_in_a_shared_folder() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (a, manual) = ProjectFiles::create(dir.path(), "First").unwrap();
    a.save(&manual).unwrap();
    let root = a.root().unwrap();
    let path = root.join("other.json");
    let mut other = Project::new("Other");
    fs::write(&path, serde_json::to_vec(&other).unwrap()).unwrap();
    let (b, _) = ProjectFiles::open(&path).unwrap();
    let token = Recovery::start(&state, &b, other.id).unwrap();
    other.bpm = 177.;
    b.autosave(&other, 100, || false).unwrap().unwrap();
    drop(token);
    let moved = dir.path().join("Moved");
    fs::rename(root, &moved).unwrap();
    assert!(
        Recovery::resume_at(&state, &moved.join(MANIFEST))
            .unwrap()
            .is_none()
    );
    assert!(Recovery::resume_at(&state, &moved).unwrap().is_none());
    assert_eq!(ProjectFiles::open(&moved).unwrap().1, manual);
    let restored = Recovery::resume_at(&state, &moved.join("other.json"))
        .unwrap()
        .unwrap();
    assert_eq!(restored.project, other);
    restored.session.finish().unwrap();
}
