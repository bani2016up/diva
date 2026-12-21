use super::*;
use diva_storage::MANIFEST;
use std::fs;
use tempfile::tempdir;

fn project() -> (tempfile::TempDir, Runtime<Workspace>) {
    let dir = tempdir().unwrap();
    let (files, p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let mut rt = run_workspace();
    rt.update(|s, tx| {
        s.install_project(Loaded::new(files, p, Time::ZERO));
        s.check_autosave(0., tx);
    });
    (dir, rt)
}

fn tick(rt: &mut Runtime<Workspace>, now: f64) {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        rt.update(|s, tx| {
            s.check_autosave(now, tx);
        });
        if !rt.state.files.autosave.busy() {
            break;
        }
        assert!(Instant::now() < deadline, "autosave stalled");
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn copies(rt: &Runtime<Workspace>) -> usize {
    rt.state
        .files
        .project
        .autosaves(rt.state.project().id)
        .unwrap()
        .len()
}

#[test]
fn autosave_clock_writes_one_snapshot_for_fifteen_idle_minutes_and_no_navigation() {
    let (_dir, mut rt) = project();
    assert_eq!(rt.state.files.autosave.settings.minutes, 5);
    assert_eq!(rt.state.files.autosave.settings.keep, 100);
    rt.update(|s, _| {
        s.status.playing = true;
        s.transport.cursor = Time::ONE;
        s.apply(Command::RenameProject("Changed".into()));
    });
    let revision = rt.state.session.revision();
    tick(&mut rt, 299.);
    assert_eq!(copies(&rt), 0);
    for now in [300., 600., 900.] {
        tick(&mut rt, now);
        assert_eq!(copies(&rt), 1);
    }
    assert!(rt.state.status.playing && rt.state.session.is_dirty());
    assert_eq!(rt.state.session.revision(), revision);
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Other".into()));
        s.apply(Command::RenameProject("Changed".into()));
    });
    tick(&mut rt, 1200.);
    assert_eq!(copies(&rt), 1);
    rt.update(|s, _| {
        s.apply(Command::SetTempo(161.));
    });
    tick(&mut rt, 1500.);
    assert_eq!(copies(&rt), 2);
    rt.update(|s, _| s.history(false));
    assert_ne!(rt.state.project().bpm, 161.);
    assert!(rt.state.session.can_redo());
    let saved = ProjectFiles::open(rt.state.files.project.root().unwrap())
        .unwrap()
        .1;
    assert_eq!(saved.name, "Song");
}

#[test]
fn autosave_keeps_the_manual_destination_separate_across_save_as_and_newer_edits() {
    let (dir, mut rt) = project();
    let original = rt.state.files.project.root().unwrap().to_owned();
    tick(&mut rt, 300.);
    assert_eq!(copies(&rt), 0);
    rt.update(|s, tx| {
        s.apply(Command::SetTempo(145.));
        s.check_autosave(600., tx);
        assert!(s.files.autosave.busy());
        s.apply(Command::SetTempo(146.));
        s.save_snapshot(Some((dir.path().to_owned(), "New".into())), None);
        s.apply(Command::SetTempo(147.));
    });
    drain(&mut rt);
    tick(&mut rt, 601.);
    tick(&mut rt, 901.);
    assert_eq!(rt.state.project().bpm, 147.);
    assert!(rt.state.session.is_dirty());
    let new_root = rt.state.files.project.root().unwrap();
    assert_eq!(new_root, dir.path().join("New").canonicalize().unwrap());
    assert_eq!(ProjectFiles::open(new_root).unwrap().1.bpm, 146.);
    let latest = rt
        .state
        .files
        .project
        .autosaves(rt.state.project().id)
        .unwrap();
    assert_eq!(latest.len(), 1);
    assert_eq!(ProjectFiles::open(&latest[0].path).unwrap().1.bpm, 147.);
    let (old, manual) = ProjectFiles::open(&original).unwrap();
    assert_ne!(manual.bpm, 145.);
    for snapshot in old.autosaves(manual.id).unwrap() {
        assert_eq!(ProjectFiles::open(&snapshot.path).unwrap().1.bpm, 145.);
    }
}

#[test]
fn autosave_errors_do_not_clear_history_or_halt_playback_and_retry_on_the_next_interval() {
    let (_dir, mut rt) = project();
    let root = rt.state.files.project.root().unwrap().to_owned();
    let manual = fs::read(root.join(MANIFEST)).unwrap();
    fs::write(root.join("Autosave"), b"occupied").unwrap();
    rt.update(|s, _| {
        s.apply(Command::SetTempo(145.));
        s.status.playing = true;
    });
    tick(&mut rt, 300.);
    assert!(
        rt.state
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("Autosave failed"))
    );
    assert!(rt.state.status.playing && rt.state.session.is_dirty() && rt.state.session.can_undo());
    assert_eq!(fs::read(root.join(MANIFEST)).unwrap(), manual);
    fs::rename(root.join("Autosave"), root.join("occupied")).unwrap();
    tick(&mut rt, 600.);
    assert_eq!(copies(&rt), 1);
    assert!(rt.state.notice.is_none(), "{:?}", rt.state.notice);
}

#[test]
fn autosave_is_driven_by_rune_and_respects_the_configured_interval_without_user_input() {
    let (_dir, mut rt) = project();
    rt.update(|s, tx| {
        s.files.autosave.configure(AutosaveSettings {
            minutes: 1,
            keep: 1,
        });
        s.apply(Command::RenameProject("Take one".into()));
        s.poll_files(tx);
    });
    rt.frame(59.);
    assert_eq!(copies(&rt), 0);
    rt.frame(2.);
    let deadline = Instant::now() + Duration::from_secs(5);
    while rt.state.files.autosave.busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(4));
        rt.frame(0.06);
    }
    assert_eq!(copies(&rt), 1);
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Take two".into()));
    });
    rt.frame(61.);
    while rt.state.files.autosave.busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(4));
        rt.frame(0.06);
    }
    let snapshots = rt
        .state
        .files
        .project
        .autosaves(rt.state.project().id)
        .unwrap();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(
        ProjectFiles::open(&snapshots[0].path).unwrap().1.name,
        "Take two"
    );
}

#[test]
fn autosave_applies_lower_retention_even_without_a_new_edit() {
    let (_dir, mut rt) = project();
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Take one".into()));
    });
    tick(&mut rt, 300.);
    rt.update(|s, _| {
        s.apply(Command::RenameProject("Take two".into()));
    });
    tick(&mut rt, 600.);
    assert_eq!(copies(&rt), 2);
    let latest = rt
        .state
        .files
        .project
        .autosaves(rt.state.project().id)
        .unwrap()[0]
        .clone();
    rt.update(|s, _| {
        s.files.autosave.configure(AutosaveSettings {
            minutes: 5,
            keep: 1,
        })
    });
    tick(&mut rt, 601.);
    tick(&mut rt, 901.);
    assert_eq!(
        rt.state
            .files
            .project
            .autosaves(rt.state.project().id)
            .unwrap(),
        vec![latest]
    );
}

#[test]
fn autosave_undo_to_a_rotated_copy_still_prompts_for_save_and_can_be_snapshotted() {
    let (_dir, mut rt) = project();
    let manual = rt.state.project().clone();
    let path = rt.state.files.project.root().unwrap().join(MANIFEST);
    let initial = fs::read(&path).unwrap();
    let mut a = manual.clone();
    a.bpm = 130.;
    let mut b = manual.clone();
    b.bpm = 140.;
    let files = rt.state.files.project.clone();
    let first = files.autosave(&a, 2, || false).unwrap().unwrap();
    let next = files.autosave(&b, 2, || false).unwrap().unwrap();
    rt.update(|s, tx| {
        s.files.autosave.configure(AutosaveSettings {
            minutes: 5,
            keep: 1,
        });
        s.change(Change::Open(first.path.clone()), tx);
    });
    drain(&mut rt);
    tick(&mut rt, 0.);
    tick(&mut rt, 300.);
    assert_eq!(rt.state.project(), &a);
    assert_eq!(
        files.autosaves(a.id).unwrap(),
        [next, first.clone()],
        "No duplicate on open"
    );
    rt.update(|s, _| assert!(s.apply(Command::SetTempo(142.))));
    tick(&mut rt, 600.);
    assert!(!first.path.exists());
    assert_eq!(copies(&rt), 1);
    rt.update(|s, _| s.history(false));
    assert_eq!(rt.state.project(), &a);
    assert!(rt.state.session.is_dirty());
    tick(&mut rt, 900.);
    let latest = files.autosaves(a.id).unwrap().remove(0);
    assert_eq!(ProjectFiles::open(&latest.path).unwrap().1, a);
    assert_eq!(fs::read(path).unwrap(), initial);
    rt.update(|s, tx| s.change(Change::Close, tx));
    assert!(matches!(
        rt.state.files.dialog,
        Some(Dialog::Unsaved(Change::Close))
    ));
}

#[test]
fn autosave_keep_change_does_not_promote_an_opened_old_snapshot() {
    let (_dir, mut rt) = project();
    let files = rt.state.files.project.clone();
    let mut a = rt.state.project().clone();
    a.bpm = 145.;
    let mut b = a.clone();
    b.bpm = 146.;
    let first = files.autosave(&a, 2, || false).unwrap().unwrap();
    let newest = files.autosave(&b, 2, || false).unwrap().unwrap();
    rt.update(|s, tx| s.change(Change::Open(first.path), tx));
    drain(&mut rt);
    tick(&mut rt, 0.);
    rt.update(|s, _| {
        s.files.autosave.configure(AutosaveSettings {
            minutes: 5,
            keep: 1,
        })
    });
    tick(&mut rt, 1.);
    tick(&mut rt, 301.);
    tick(&mut rt, 601.);
    assert_eq!(files.autosaves(b.id).unwrap(), [newest]);
    assert_eq!(rt.state.project(), &a);
    assert!(rt.state.session.is_dirty());
    rt.update(|s, _| assert!(s.apply(Command::SetTempo(147.))));
    tick(&mut rt, 901.);
    let latest = files.autosaves(a.id).unwrap().remove(0);
    assert_eq!(ProjectFiles::open(&latest.path).unwrap().1.bpm, 147.);
}

#[test]
fn autosave_does_not_promote_an_opened_snapshot_when_edits_cancel_out() {
    for failed in [false, true] {
        let (_dir, mut rt) = project();
        let files = rt.state.files.project.clone();
        let mut a = rt.state.project().clone();
        a.bpm = 110.;
        let mut b = a.clone();
        b.bpm = 120.;
        let first = files.autosave(&a, 2, || false).unwrap().unwrap();
        let newest = files.autosave(&b, 2, || false).unwrap().unwrap();
        rt.update(|s, tx| {
            s.files.autosave.configure(AutosaveSettings {
                minutes: 5,
                keep: 1,
            });
            s.change(Change::Open(first.path.clone()), tx);
        });
        drain(&mut rt);
        tick(&mut rt, 0.);
        rt.update(|s, _| assert!(s.apply(Command::SetTempo(142.))));
        if failed {
            let folder = first.path.parent().unwrap();
            let temp = folder.with_file_name("Unmounted");
            fs::rename(folder, &temp).unwrap();
            fs::write(folder, b"busy").unwrap();
            tick(&mut rt, 300.);
            fs::remove_file(folder).unwrap();
            fs::rename(temp, folder).unwrap();
            rt.update(|s, _| s.history(false));
        } else {
            rt.update(|s, _| assert!(s.apply(Command::SetTempo(110.))));
        }
        assert_eq!(rt.state.project(), &a);
        tick(&mut rt, 600.);
        assert_eq!(files.autosaves(b.id).unwrap(), [newest, first]);
        assert!(rt.state.session.is_dirty());
    }
}

#[test]
fn autosave_does_not_replace_newer_work_after_returning_to_the_opened_manual_file() {
    let (_dir, mut rt) = project();
    let files = rt.state.files.project.clone();
    let manual = files.root().unwrap().join(MANIFEST);
    let initial = rt.state.project().clone();
    let mut other = initial.clone();
    other.bpm = 145.;
    let newest = files.autosave(&other, 1, || false).unwrap().unwrap();
    rt.update(|s, tx| {
        s.files.autosave.configure(AutosaveSettings {
            minutes: 5,
            keep: 1,
        });
        s.change(Change::Open(manual), tx);
    });
    drain(&mut rt);
    tick(&mut rt, 0.);
    rt.update(|s, _| {
        assert!(s.apply(Command::SetTempo(130.)));
        assert!(s.apply(Command::SetTempo(initial.bpm)));
    });
    tick(&mut rt, 300.);
    assert_eq!(files.autosaves(other.id).unwrap(), [newest]);
    assert_eq!(rt.state.project(), &initial);
    rt.update(|s, _| assert!(s.apply(Command::SetTempo(158.))));
    tick(&mut rt, 600.);
    let latest = files.autosaves(other.id).unwrap().remove(0);
    assert_eq!(ProjectFiles::open(&latest.path).unwrap().1.bpm, 158.);
}

#[test]
fn autosave_lower_keep_applies_after_manual_save_and_on_reopened_clean_projects() {
    for reopen in [false, true] {
        let (_dir, mut rt) = project();
        for (now, bpm) in [(300., 144.), (600., 166.)] {
            rt.update(|s, _| assert!(s.apply(Command::SetTempo(bpm))));
            tick(&mut rt, now);
        }
        let files = rt.state.files.project.clone();
        let latest = files.autosaves(rt.state.project().id).unwrap()[0].clone();
        assert_eq!(copies(&rt), 2);
        rt.update(|s, _| {
            s.save_snapshot(None, None);
        });
        drain(&mut rt);
        if reopen {
            let path = files.root().unwrap().join(MANIFEST);
            rt.update(|s, tx| s.change(Change::Open(path), tx));
            drain(&mut rt);
        }
        assert!(!rt.state.session.is_dirty());
        rt.update(|s, _| {
            s.files.autosave.configure(AutosaveSettings {
                minutes: 5,
                keep: 1,
            })
        });
        tick(&mut rt, 601.);
        tick(&mut rt, 901.);
        assert_eq!(files.autosaves(rt.state.project().id).unwrap(), [latest]);
        assert!(!rt.state.session.is_dirty());
    }
}

#[test]
fn autosave_clean_open_reconciles_keep_changed_before_the_timer_fired() {
    let (_dir, mut rt) = project();
    for (now, bpm) in [(300., 143.), (600., 158.)] {
        rt.update(|s, _| assert!(s.apply(Command::SetTempo(bpm))));
        tick(&mut rt, now);
    }
    rt.update(|s, _| s.save_snapshot(None, None));
    drain(&mut rt);
    let files = rt.state.files.project.clone();
    let path = files.root().unwrap().join(MANIFEST);
    let original = fs::read(&path).unwrap();
    let latest = files.autosaves(rt.state.project().id).unwrap()[0].clone();
    assert_eq!(copies(&rt), 2);
    rt.update(|s, tx| {
        s.files.autosave.configure(AutosaveSettings {
            minutes: 5,
            keep: 1,
        });
        s.change(Change::Open(path.clone()), tx);
    });
    drain(&mut rt);
    tick(&mut rt, 601.);
    tick(&mut rt, 901.);
    assert_eq!(files.autosaves(rt.state.project().id).unwrap(), [latest]);
    assert_eq!(fs::read(path).unwrap(), original);
    assert!(!rt.state.session.is_dirty());
}

#[test]
fn autosave_only_rotates_an_open_snapshot_on_publication_or_an_explicit_limit_change() {
    for change_limit in [false, true] {
        let (_dir, mut rt) = project();
        let files = rt.state.files.project.clone();
        let mut a = rt.state.project().clone();
        a.bpm = 112.;
        let mut b = a.clone();
        b.bpm = 119.;
        let first = files.autosave(&a, 2, || false).unwrap().unwrap();
        let newest = files.autosave(&b, 2, || false).unwrap().unwrap();
        rt.update(|s, tx| {
            s.files.autosave.configure(AutosaveSettings {
                minutes: 5,
                keep: if change_limit { 2 } else { 1 },
            });
            s.change(Change::Open(first.path.clone()), tx);
        });
        drain(&mut rt);
        rt.update(|s, _| {
            s.files.autosave.configure(AutosaveSettings {
                minutes: 5,
                keep: 1,
            });
            assert!(s.apply(Command::SetTempo(b.bpm)));
        });
        tick(&mut rt, 0.);
        tick(&mut rt, 300.);
        let expected = if change_limit {
            vec![newest]
        } else {
            vec![newest, first]
        };
        assert_eq!(files.autosaves(b.id).unwrap(), expected);
        rt.update(|s, _| assert!(s.apply(Command::SetTempo(139.))));
        tick(&mut rt, 600.);
        let history = files.autosaves(b.id).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(ProjectFiles::open(&history[0].path).unwrap().1.bpm, 139.);
    }
}
