use super::*;
use crate::tests::{click, key};
use diva_storage::MANIFEST;
use rune::{FileDialogKind, Key, Mods};
use std::fs;
use tempfile::tempdir;

fn shortcut(rt: &mut Runtime<Workspace>, letter: char, shift: bool) {
    key(
        rt,
        Key::Command(letter),
        Mods {
            cmd: true,
            shift,
            ..Mods::NONE
        },
    );
}

fn name_project(rt: &mut Runtime<Workspace>, name: &str) {
    assert!(rt.find("file-folder").is_some());
    rt.update(|s, _| s.input = crate::ui::field(name));
    rt.frame(0.);
    click(rt, "file-confirm");
    drain(rt);
}

#[test]
fn project_menu_creates_and_saves_manual_projects_with_history_intact() {
    let dir = tempdir().unwrap();
    let mut rt = run_workspace();
    click(&mut rt, "project");
    click(&mut rt, "project-new");
    assert_eq!(rt.file_dialog().unwrap().0, FileDialogKind::Folder);
    rt.resolve_file_dialog(Some(dir.path().to_owned())).unwrap();
    rt.frame(0.);
    name_project(&mut rt, "My song");
    assert_eq!(rt.state.project().name, "My song");
    assert_eq!(rt.state.project().nodes.len(), 1);
    let path = dir.path().join("My song").join(MANIFEST);
    assert!(!path.exists());
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(137.)));
    });
    shortcut(&mut rt, 's', false);
    drain(&mut rt);
    assert_eq!(ProjectFiles::open(&path).unwrap().1.bpm, 137.);
    assert!(rt.state.session.can_undo() && !rt.state.session.is_dirty());
    shortcut(&mut rt, 'z', false);
    assert!(rt.state.session.is_dirty());
    shortcut(&mut rt, 'z', true);
    assert!(!rt.state.session.is_dirty());
    shortcut(&mut rt, 's', true);
    rt.resolve_file_dialog(Some(dir.path().to_owned())).unwrap();
    rt.frame(0.);
    name_project(&mut rt, "Other");
    assert_eq!(
        ProjectFiles::open(&dir.path().join("Other")).unwrap().1,
        *rt.state.project()
    );
    assert_eq!(
        rt.state.files.project.root().unwrap(),
        dir.path().join("Other").canonicalize().unwrap()
    );
    assert!(rt.state.session.can_undo());
}

#[test]
fn dirty_guard_cancel_failed_open_discard_and_successful_open_preserve_the_right_revision() {
    let dir = tempdir().unwrap();
    let (files, mut project) = ProjectFiles::create(dir.path(), "Existing").unwrap();
    project.nodes[0].x = -12.;
    project.nodes[0].y = 36.;
    files.save(&project).unwrap();
    let corrupt = dir.path().join("bad.json");
    fs::write(&corrupt, b"{").unwrap();
    let mut rt = run_workspace();
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Draft".into()));
    });
    let draft = rt.state.session.snapshot();
    shortcut(&mut rt, 'o', false);
    let (kind, options) = rt.file_dialog().unwrap();
    assert_eq!(kind, FileDialogKind::Open);
    assert!(options.allow_directories);
    rt.resolve_file_dialog(Some(corrupt.clone())).unwrap();
    rt.frame(0.);
    click(&mut rt, "file-cancel");
    assert_eq!(rt.state.session.snapshot(), draft);
    shortcut(&mut rt, 'o', false);
    rt.resolve_file_dialog(Some(corrupt)).unwrap();
    rt.frame(0.);
    click(&mut rt, "file-discard");
    drain(&mut rt);
    assert_eq!(rt.state.session.snapshot(), draft);
    assert!(rt.state.session.is_dirty());
    assert!(rt.state.notice.is_some());
    shortcut(&mut rt, 'o', false);
    rt.resolve_file_dialog(Some(files.root().unwrap().join(MANIFEST)))
        .unwrap();
    rt.frame(0.);
    click(&mut rt, "file-discard");
    drain(&mut rt);
    let path = files.root().unwrap().join(MANIFEST);
    assert_eq!(ProjectFiles::open(&path).unwrap().1, project);
    project.nodes[0].x = -24.;
    project.nodes[0].y = 48.;
    assert_eq!(*rt.state.project(), project);
    assert!(!rt.state.session.can_undo() && !rt.state.session.is_dirty());
    assert_eq!(rt.state.transport.cursor, Time::ZERO);
    for _ in 0..2 {
        shortcut(&mut rt, 's', false);
        drain(&mut rt);
        let (_, saved) = ProjectFiles::open(&path).unwrap();
        assert_eq!(saved, project);
        assert_eq!(*Workspace::for_project(saved).project(), project);
    }
}

#[test]
fn close_is_deferred_and_saving_before_replacement_keeps_the_committed_copy() {
    let dir = tempdir().unwrap();
    let mut rt = run_workspace();
    rt.update(|s, tx| {
        s.apply(Command::RenameProject("Scratch".into()));
        assert_eq!(close_request(s, tx), rune::CloseResponse::Defer);
    });
    rt.frame(0.);
    key(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.state.session.is_dirty());
    click(&mut rt, "project");
    click(&mut rt, "project-blank");
    click(&mut rt, "file-save");
    rt.resolve_file_dialog(Some(dir.path().to_owned())).unwrap();
    rt.frame(0.);
    name_project(&mut rt, "Backup");
    assert_eq!(rt.state.project().name, "Untitled");
    assert!(!rt.state.session.is_dirty());
    assert_eq!(
        ProjectFiles::open(&dir.path().join("Backup"))
            .unwrap()
            .1
            .name,
        "Scratch"
    );
}

#[test]
fn an_edit_during_a_slow_save_keeps_the_newer_revision_dirty() {
    let dir = tempdir().unwrap();
    let (files, project) = ProjectFiles::create(dir.path(), "Overlap").unwrap();
    let mut rt = run_workspace();
    rt.update(|s, _| {
        s.install_project(Loaded::new(files, project, Time::ZERO));
        assert!(s.apply(Command::SetTempo(150.)));
    });
    shortcut(&mut rt, 's', false);
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(151.)));
    });
    drain(&mut rt);
    assert_eq!(
        ProjectFiles::open(&dir.path().join("Overlap"))
            .unwrap()
            .1
            .bpm,
        150.
    );
    assert_eq!(rt.state.project().bpm, 151.);
    assert!(rt.state.session.is_dirty());
}

#[test]
fn shift_b_and_menu_load_scratch_templates_and_keep_save_as_outside_the_library() {
    let dir = tempdir().unwrap();
    let mut rt = run_workspace();
    key(
        &mut rt,
        Key::Text("B".into()),
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    drain(&mut rt);
    assert_eq!(rt.state.project().name, "Night Drive");
    assert!(rt.state.files.project.root().is_none());
    shortcut(&mut rt, 's', false);
    rt.resolve_file_dialog(Some(dir.path().to_owned())).unwrap();
    rt.frame(0.);
    name_project(&mut rt, "My copy");
    let new_root = dir.path().join("My copy").canonicalize().unwrap();
    assert!(
        rt.state
            .files
            .dependencies
            .paths
            .values()
            .all(|p| p.starts_with(&new_root))
    );
    assert_eq!(
        ProjectFiles::open(&new_root).unwrap().1,
        *rt.state.project()
    );
    click(&mut rt, "project");
    click(&mut rt, "project-first-light");
    drain(&mut rt);
    assert_eq!(rt.state.project().name, "First Light");
    assert_eq!(rt.state.files.dependencies.paths.len(), 7);
    assert!(rt.state.files.project.root().is_none());
}

#[test]
fn project_rename_is_a_single_undoable_command() {
    let mut rt = run_workspace();
    click(&mut rt, "project");
    click(&mut rt, "project-rename");
    rt.update(|s, _| s.input = crate::ui::field("Second phrase"));
    rt.frame(0.);
    click(&mut rt, "prompt-ok");
    assert_eq!(rt.state.project().name, "Second phrase");
    shortcut(&mut rt, 'z', false);
    assert_eq!(rt.state.project().name, "Untitled");
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn native_file_actions_and_quit_share_the_unsaved_guard() {
    let mut rt = file_app(crate::application()).headless_runtime(
        (960., 520.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt.update(|s, tx| {
        assert_eq!(quit_request(s, tx), rune::QuitResponse::Quit);
        s.apply(Command::RenameProject("Keep me".into()));
        assert_eq!(quit_request(s, tx), rune::QuitResponse::Defer);
    });
    rt.frame(0.);
    assert!(rt.find("file-unsaved").is_some());
    click(&mut rt, "file-save");
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(0.);
    assert!(rt.state.session.is_dirty());
    assert!(rt.state.files.dialog.is_none());
    assert_eq!(rt.state.project().name, "Keep me");
}

#[test]
fn failed_save_never_abandons_an_unsaved_project() {
    let parent = tempdir().unwrap();
    fs::create_dir(parent.path().join("Existing")).unwrap();
    fs::write(parent.path().join("Existing/untouched"), "Keep").unwrap();
    let mut rt = run_workspace();
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Keep me".into()));
    });
    click(&mut rt, "project");
    click(&mut rt, "project-blank");
    click(&mut rt, "file-save");
    rt.resolve_file_dialog(Some(parent.path().to_owned()))
        .unwrap();
    rt.frame(0.);
    name_project(&mut rt, "Existing");
    assert_eq!(rt.state.project().name, "Keep me");
    assert!(rt.state.session.is_dirty() && rt.state.session.can_undo());
    assert!(rt.state.files.project.root().is_none());
    assert!(rt.state.notice.as_ref().unwrap().contains("failed"));
    assert_eq!(
        fs::read_to_string(parent.path().join("Existing/untouched")).unwrap(),
        "Keep"
    );
}

#[test]
fn closing_a_dirty_project_with_output_settings_open_defers_without_stacking_a_second_modal() {
    let mut rt = run_workspace();
    rt.update(|s, tx| {
        s.apply(Command::RenameProject("Keep this draft".into()));
        s.open_output(tx);
        assert_eq!(close_request(s, tx), rune::CloseResponse::Defer);
        assert!(s.files.dialog.is_none());
        assert_eq!(quit_request(s, tx), rune::QuitResponse::Defer);
        assert!(s.files.dialog.is_none());
    });
    rt.frame(0.);
    assert!(rt.find("audio-settings").is_some());
    assert!(rt.state.session.is_dirty());
}
