use super::super::lifecycle::Change;
use super::*;
use diva_storage::{MANIFEST, Recovery};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn launch(path: &Path) -> Runtime<Workspace> {
    let mut rt = run_workspace();
    rt.update(|s, _| *s = Workspace::startup_with_recovery(Some(path.to_owned())));
    drain(&mut rt);
    rt
}

#[test]
fn crash_recovery_restores_the_complete_phrase_dirty_and_keeps_history_and_manual_save_separate() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (registry, mut loaded) = Loaded::demo("Night Drive").unwrap();
    // The ordinary editor aligns the demo before the first Save As.
    crate::canvas::align_positions(&mut loaded.project);
    loaded
        .files
        .save_as(&loaded.project, dir.path(), "Show")
        .unwrap();
    let root = loaded.files.root().unwrap().to_owned();
    let initial = fs::read(root.join(MANIFEST)).unwrap();
    let token = Recovery::start(&state, &loaded.files, loaded.project.id).unwrap();
    loaded.project.name = "Take 2".into();
    let note = &mut loaded
        .project
        .patterns
        .iter_mut()
        .find(|p| !p.notes.is_empty())
        .unwrap()
        .notes[0];
    note.velocity = if note.velocity == 92 { 75 } else { 92 };
    let project = &mut loaded.project;
    assert!(!project.connections.is_empty() && !project.assets.is_empty());
    let master = project
        .nodes
        .iter()
        .find(|n| n.kind == diva_domain::NodeKind::Master)
        .unwrap()
        .id;
    let target = diva_domain::Target::Node(master, diva_domain::Param::Volume);
    let mut session = diva_domain::Session::new(project.clone()).unwrap();
    if project.curve(target).is_none() {
        session.execute(Command::AddCurve(target)).unwrap();
    }
    session
        .execute(Command::SetPoint(target, Time::ONE, -9.))
        .unwrap();
    let expected = session.project().clone();
    loaded.files.autosave(&expected, 100, || false).unwrap();
    let mut newest = expected.clone();
    newest.name = "Truncated".into();
    let bad = loaded
        .files
        .autosave(&newest, 100, || false)
        .unwrap()
        .unwrap();
    fs::write(&bad.path, b"{").unwrap();
    drop((registry, loaded, token));
    let mut rt = launch(&state);
    assert_eq!(rt.state.project(), &expected);
    assert!(rt.state.files.ready());
    assert_eq!(rt.state.files.dependencies.paths.len(), 3);
    assert!(
        rt.state
            .files
            .dependencies
            .paths
            .values()
            .all(|p| p.is_file())
    );
    assert!(rt.state.session.is_dirty());
    assert!(!rt.state.session.can_undo());
    let notice = rt.state.notice.as_deref().unwrap();
    assert!(
        notice.contains("Recovered")
            && notice.contains("autosave")
            && notice.contains("UTC")
            && notice.contains("fallback"),
        "{notice}"
    );
    assert_eq!(initial, fs::read(root.join(MANIFEST)).unwrap());
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Changed".into()));
        s.history(false);
    });
    assert!(rt.state.session.is_dirty());
    rt.update(|s, tx| s.save_project(None, tx));
    drain(&mut rt);
    assert!(!rt.state.session.is_dirty());
    assert_eq!(ProjectFiles::open(&root).unwrap().1, expected);
    drop(rt);
    let mut next = launch(&state);
    assert_eq!(next.state.project(), &expected);
    assert!(!next.state.session.is_dirty());
    assert!(next.state.notice.as_deref().unwrap().contains("manual"));
    next.update(|s, tx| assert_eq!(quit_request(s, tx), rune::QuitResponse::Quit));
    assert!(Recovery::resume(&state).unwrap().is_none());
}

#[test]
fn crash_recovery_of_an_example_uses_collected_assets_then_discard_retires_the_session() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let mut rt = launch(&state);
    assert!(rt.state.files.project.root().is_none());
    rt.update(|s, tx| {
        s.apply(Command::RenameProject("Scratch".into()));
        s.check_autosave(0., tx);
    });
    rt.update(|s, tx| {
        s.check_autosave(301., tx);
    });
    drain_autosave(&mut rt, 301.);
    let expected = rt.state.project().clone();
    drop(rt);
    let mut restored = launch(&state);
    assert_eq!(restored.state.project(), &expected);
    assert!(restored.state.session.is_dirty() && restored.state.files.ready());
    restored.update(|s, tx| s.save_project(None, tx));
    restored.resolve_file_dialog(None).unwrap();
    restored.frame(0.);
    assert!(restored.state.session.is_dirty());
    restored.update(|s, tx| s.change(Change::Demo("Blank canvas"), tx));
    restored.frame(0.);
    crate::tests::click(&mut restored, "file-discard");
    drain(&mut restored);
    assert_ne!(restored.state.project().id, expected.id);
    restored.update(|s, tx| assert_eq!(close_request(s, tx), rune::CloseResponse::Close));
    assert!(Recovery::resume(&state).unwrap().is_none());
}

fn drain_autosave(rt: &mut Runtime<Workspace>, now: f64) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while rt.state.files.autosave.busy() {
        assert!(Instant::now() < deadline, "autosave stalled");
        std::thread::sleep(Duration::from_millis(6));
        rt.update(|s, tx| {
            s.check_autosave(now, tx);
        });
    }
}

#[test]
fn recovery_timestamp_uses_utc_across_leap_days() {
    use super::super::recovery::when;
    assert_eq!(when(0), "1970-01-01 00:00:00 UTC");
    assert_eq!(when(951_868_799_999), "2000-02-29 23:59:59 UTC");
    assert_eq!(when(4_107_542_400_000), "2100-03-01 00:00:00 UTC");
}

#[test]
fn crash_recovery_can_reconnect_a_moved_folder_without_rewriting_the_manual_song() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut p) = ProjectFiles::create(dir.path(), "Before").unwrap();
    crate::canvas::align_positions(&mut p);
    files.save(&p).unwrap();
    let session = Recovery::start(&state, &files, p.id).unwrap();
    p.name = "Part B".into();
    files.autosave(&p, 100, || false).unwrap();
    drop(session);
    let moved = dir.path().join("After");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    let initial = fs::read(moved.join(MANIFEST)).unwrap();
    let mut rt = launch(&state);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("Recovery pending"))
    );
    rt.update(|s, tx| s.change(Change::Open(moved.clone()), tx));
    drain(&mut rt);
    assert_eq!(rt.state.project(), &p);
    assert!(rt.state.session.is_dirty());
    assert_eq!(initial, fs::read(moved.join(MANIFEST)).unwrap());
    drop(rt);
    let restored = launch(&state);
    assert_eq!(restored.state.project(), &p);
    assert_eq!(
        restored.state.files.project.root().unwrap(),
        moved.canonicalize().unwrap()
    );
    assert_eq!(initial, fs::read(moved.join(MANIFEST)).unwrap());
}

#[test]
fn crash_recovery_history_retry_keeps_manual_save_and_resumes_autosave_after_repair() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let (files, mut project) = ProjectFiles::create(dir.path(), "Blocked").unwrap();
    crate::canvas::align_positions(&mut project);
    files.save(&project).unwrap();
    let root = files.root().unwrap().to_owned();
    fs::write(root.join("Autosave"), b"busy").unwrap();
    let mut rt = run_workspace();
    rt.update(|s, tx| {
        s.files.recovery.directory = Some(state.clone());
        s.change(Change::Open(root.clone()), tx);
    });
    drain(&mut rt);
    assert_eq!(rt.state.project().id, project.id);
    assert!(!rt.state.files.recovery.needs_save_as());
    rt.update(|s, tx| {
        assert!(s.apply(Command::SetTempo(141.)));
        s.save_project(None, tx);
    });
    drain(&mut rt);
    assert_eq!(ProjectFiles::open(&root).unwrap().1.bpm, 141.);
    fs::remove_file(root.join("Autosave")).unwrap();
    rt.update(|s, tx| {
        assert!(s.apply(Command::SetTempo(155.)));
        s.check_autosave(0., tx);
        s.check_autosave(300., tx);
    });
    drain(&mut rt);
    rt.update(|s, tx| {
        s.check_autosave(301., tx);
    });
    drain_autosave(&mut rt, 301.);
    assert_eq!(files.autosaves(project.id).unwrap().len(), 1);
    drop(rt);
    let song = Recovery::resume(&state).unwrap().unwrap();
    assert_eq!(song.project.bpm, 155.);
    song.session.finish().unwrap();
}

#[test]
fn crash_recovery_cannot_acknowledge_discard_if_the_session_marker_survives() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    let away = dir.path().join("Disconnected");
    let (files, mut project) = ProjectFiles::create(dir.path(), "Unplug").unwrap();
    files.save(&project).unwrap();
    let token = Recovery::start(&state, &files, project.id).unwrap();
    project.bpm = 112.;
    files.autosave(&project, 100, || false).unwrap();
    drop(token);
    let mut rt = launch(&state);
    fs::rename(&state, &away).unwrap();
    rt.update(|s, tx| s.replace_document(Change::Quit, tx));
    assert!(rt.state.files.recovery.active.is_some());
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("recovery"))
    );
    fs::rename(away, &state).unwrap();
    rt.update(|s, tx| s.replace_document(Change::Close, tx));
    drop(rt);
    assert!(Recovery::resume(&state).unwrap().is_none());
}

#[test]
fn crash_recovery_open_still_loads_a_valid_project_if_the_local_journal_is_blocked() {
    let dir = tempdir().unwrap();
    let state = dir.path().join("Recovery");
    fs::write(&state, b"unavailable").unwrap();
    let (files, p) = ProjectFiles::create(dir.path(), "Music").unwrap();
    files.save(&p).unwrap();
    let mut rt = run_workspace();
    rt.update(|s, tx| {
        s.files.recovery.directory = Some(state);
        s.change(Change::Open(files.root().unwrap().to_owned()), tx);
    });
    drain(&mut rt);
    assert_eq!(rt.state.project().id, p.id);
    assert!(rt.state.files.recovery.needs_save_as());
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("Recovery unavailable"))
    );
}
