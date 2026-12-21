use diva_domain::{Command, Node, NodeKind, Project, Session};
use diva_storage::{MANIFEST, ProjectFiles, StorageError};
use std::fs;
use tempfile::tempdir;

#[test]
fn autosave_keeps_the_latest_hundred_distinct_commits_and_leaves_other_files_alone() {
    let dir = tempdir().unwrap();
    let (files, mut project) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&project).unwrap();
    let manifest = files.root().unwrap().join(MANIFEST);
    let initial = fs::read(&manifest).unwrap();
    let mut first = None;
    for n in 1..=101 {
        project.name = format!("Take {n}");
        let snapshot = files.autosave(&project, 100, || false).unwrap().unwrap();
        assert_eq!(
            snapshot.path.parent().unwrap(),
            files.root().unwrap().join("Autosave")
        );
        assert!(snapshot.timestamp_ms > 0);
        if n == 1 {
            first = Some(snapshot.path.clone());
            fs::write(snapshot.path.with_file_name("readme.txt"), "keep").unwrap();
            fs::write(
                snapshot.path.with_file_name("unfinished.pending"),
                "staging",
            )
            .unwrap();
        }
    }
    let (reopened, manual) = ProjectFiles::open(&manifest).unwrap();
    assert_eq!(manual.name, "Song");
    assert_eq!(fs::read(&manifest).unwrap(), initial);
    assert!(!first.unwrap().exists());
    let snapshots = reopened.autosaves(project.id).unwrap();
    assert_eq!(snapshots.len(), 100);
    assert_eq!(
        ProjectFiles::open(&snapshots[0].path).unwrap().1.name,
        "Take 101"
    );
    assert_eq!(
        ProjectFiles::open(&snapshots[99].path).unwrap().1.name,
        "Take 2"
    );
    assert!(
        reopened
            .autosave(&project, 100, || false)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        fs::read_to_string(snapshots[0].path.with_file_name("readme.txt")).unwrap(),
        "keep"
    );
    assert!(
        snapshots[0]
            .path
            .with_file_name("unfinished.pending")
            .is_file()
    );
    project.name = "Reduced".into();
    reopened.autosave(&project, 2, || false).unwrap();
    assert_eq!(reopened.autosaves(project.id).unwrap().len(), 2);
}

#[test]
fn autosave_cancel_before_publication_preserves_the_manual_save_and_prior_revisions() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 123.;
    let prior = files.autosave(&p, 1, || false).unwrap().unwrap();
    p.bpm = 132.;
    let mut calls = 0;
    let result = files.autosave(&p, 1, || {
        calls += 1;
        calls == 2
    });
    assert!(matches!(result, Err(StorageError::Cancelled)));
    assert_eq!(files.autosaves(p.id).unwrap(), vec![prior.clone()]);
    assert_eq!(ProjectFiles::open(&prior.path).unwrap().1.bpm, 123.);
    assert_ne!(
        ProjectFiles::open(files.root().unwrap()).unwrap().1.bpm,
        132.
    );
    assert!(files.autosave(&p, 0, || false).is_err());
    assert!(prior.path.exists());
}

#[test]
fn autosave_requires_a_local_snapshot_directory_and_the_matching_project_identity() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    assert!(
        files
            .autosave(&Project::new("Other"), 100, || false)
            .is_err()
    );
    p.bpm = 117.;
    let outside = tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), files.root().unwrap().join("Autosave")).unwrap();
    assert!(files.autosave(&p, 100, || false).is_err());
    assert!(files.autosaves(p.id).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn autosave_reuses_project_assets_and_the_old_bank_survives_replacement_and_transfer() {
    let dir = tempdir().unwrap();
    let (mut files, p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let mut session = Session::new(p).unwrap();
    let instrument = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let id = instrument.id;
    session.execute(Command::AddNode(instrument)).unwrap();
    let library = tempdir().unwrap();
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let first_bytes = fs::read(&sample).unwrap();
    let second_bytes = fs::read(sample.with_file_name("Kick04.wav")).unwrap();
    fs::copy(sample, library.path().join("tone.wav")).unwrap();
    let definition = library.path().join("tone.sfz");
    let replace = |files: &mut ProjectFiles, session: &mut Session, pitch: u8| {
        fs::write(&definition, format!("<region> key={pitch} sample=tone.wav")).unwrap();
        let (patch, assets) = files.collect(&definition, "Instrument", "1").unwrap();
        session
            .execute(Command::SetPatch(id, patch, assets))
            .unwrap();
    };
    replace(&mut files, &mut session, 60);
    let old = session.snapshot();
    let first = files.autosave(&old, 3, || false).unwrap().unwrap();
    let first_asset = files.root().unwrap().join(&old.assets[0].path);
    let meta = fs::metadata(&first_asset).unwrap();
    session.execute(Command::SetTempo(141.)).unwrap();
    files.autosave(session.project(), 3, || false).unwrap();
    assert_eq!(
        meta.modified().unwrap(),
        fs::metadata(&first_asset).unwrap().modified().unwrap()
    );
    assert!(
        fs::read_dir(first.path.parent().unwrap())
            .unwrap()
            .all(|e| e.unwrap().file_type().unwrap().is_file())
    );
    fs::write(library.path().join("tone.wav"), &second_bytes).unwrap();
    replace(&mut files, &mut session, 72);
    drop(library);
    files.autosave(session.project(), 3, || false).unwrap();
    assert!(session.is_dirty() && session.can_undo());
    files.save(session.project()).unwrap();
    assert!(session.undo());
    assert!(files.check(session.project()).is_ready());
    let moved = dir.path().join("Another Mac");
    fs::rename(files.root().unwrap(), &moved).unwrap();
    drop(files);
    let (recovered, project) =
        ProjectFiles::open(&moved.join("Autosave").join(first.path.file_name().unwrap())).unwrap();
    assert_eq!(recovered.root().unwrap(), moved.canonicalize().unwrap());
    assert_eq!(&project, &*old);
    assert!(recovered.check(&project).is_ready());
    let (latest, current) = ProjectFiles::open(&moved).unwrap();
    assert!(latest.check(&current).is_ready());
    let bytes = |p: &Project| {
        let asset = p
            .assets
            .iter()
            .find(|a| a.kind == diva_domain::AssetKind::Sample)
            .unwrap();
        fs::read(moved.join(&asset.path)).unwrap()
    };
    assert_ne!(first_bytes, second_bytes);
    assert!(bytes(&project) == first_bytes);
    assert!(bytes(&current) == second_bytes);
    let backup = fs::read(moved.join("Autosave").join(first.path.file_name().unwrap())).unwrap();
    recovered.save(&project).unwrap();
    assert_eq!(ProjectFiles::open(&moved).unwrap().1, project);
    assert_eq!(
        fs::read(moved.join("Autosave").join(first.path.file_name().unwrap())).unwrap(),
        backup
    );
}

#[test]
fn autosave_compares_with_the_most_recent_manual_or_automatic_save() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    assert!(files.autosave(&p, 5, || false).unwrap().is_none());
    p.name = "Keep".into();
    files.autosave(&p, 5, || false).unwrap().unwrap();
    p.name = "Manual".into();
    files.save(&p).unwrap();
    let (files, _) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert!(files.autosave(&p, 5, || false).unwrap().is_none());
    p.name = "Keep".into();
    let newer = files.autosave(&p, 5, || false).unwrap().unwrap();
    assert_eq!(files.autosaves(p.id).unwrap()[0], newer);
    assert_eq!(files.autosaves(p.id).unwrap().len(), 2);
}

#[test]
fn autosave_never_publishes_or_rotates_a_mismatched_staged_manifest() {
    let dir = tempdir().unwrap();
    let (files, mut project) = ProjectFiles::create(dir.path(), "Song").unwrap();
    project.name = "First".into();
    let previous = files.autosave(&project, 1, || false).unwrap().unwrap();
    fs::write(
        previous.path.with_file_name("Diva-incomplete.diva.json"),
        b"{",
    )
    .unwrap();
    let bytes = fs::read(&previous.path).unwrap();
    let mut invalid = project.clone();
    invalid.bpm = f64::INFINITY;
    assert!(files.autosave(&invalid, 1, || false).is_err());
    assert_eq!(files.autosaves(project.id).unwrap(), vec![previous.clone()]);
    assert_eq!(fs::read(&previous.path).unwrap(), bytes);
    assert_eq!(ProjectFiles::open(&previous.path).unwrap().1, project);
    assert!(!files.root().unwrap().join(MANIFEST).exists());
}
#[test]
fn autosave_can_be_opened_and_copied_out_even_with_a_corrupt_manual_file() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 178.;
    let copy = files.autosave(&p, 3, || false).unwrap().unwrap();
    let manual = files.root().unwrap().join(MANIFEST);
    fs::write(&manual, b"{").unwrap();
    let (mut restored, project) = ProjectFiles::open(&copy.path).unwrap();
    assert_eq!(project, p);
    assert!(restored.needs_save_as());
    assert!(restored.save(&project).is_err());
    assert_eq!(fs::read(&manual).unwrap(), b"{");
    let mut continuation = project.clone();
    continuation.name = "Recovered phrase".into();
    assert!(
        restored
            .autosave(&continuation, 3, || false)
            .unwrap()
            .is_some()
    );
    restored.save_as(&project, dir.path(), "Rescued").unwrap();
    assert_eq!(ProjectFiles::open(restored.root().unwrap()).unwrap().1, p);
    assert_eq!(fs::read(&manual).unwrap(), b"{");
}

#[test]
fn autosave_retries_retention_after_publication_without_writing_duplicate_snapshots() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    for tempo in [103., 121., 163.] {
        p.bpm = tempo;
        files.autosave(&p, 3, || false).unwrap();
    }
    let newest = files.autosaves(p.id).unwrap()[0].clone();
    assert!(files.autosave(&p, 1, || false).unwrap().is_none());
    assert_eq!(files.autosaves(p.id).unwrap(), vec![newest]);
}

#[test]
fn autosave_does_not_use_an_unrelated_filename_as_a_committed_save_sequence() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.name = "A".into();
    let a = files.autosave(&p, 2, || false).unwrap().unwrap();
    for (n, data) in [
        (u64::MAX, Vec::new()),
        (u64::MAX - 1, fs::read(&a.path).unwrap()),
    ] {
        let path = a.path.with_file_name(format!(
            "Diva-{}-{n:020}-00000000000000000000.diva.json",
            p.id
        ));
        fs::write(&path, data).unwrap();
    }
    assert!(files.autosave(&p, 2, || false).unwrap().is_none());
    p.name = "B".into();
    files.save(&p).unwrap();
    p.name = "C".into();
    let c = files.autosave(&p, 1, || false).unwrap().unwrap();
    // A real manual save reserves a new range. Neither forged number can influence it.
    assert_eq!(a.sequence, 2);
    assert_eq!(c.sequence, (1_u64 << 32) + 1);
    assert!(!a.path.exists());
    assert_eq!(fs::read_dir(c.path.parent().unwrap()).unwrap().count(), 3);
}

#[test]
fn autosave_retry_retention_does_not_publish_a_clean_manual_revision() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let manual = files.root().unwrap().join(MANIFEST);
    let bytes = fs::read(&manual).unwrap();
    p.name = "A".into();
    files.autosave(&p, 2, || false).unwrap();
    p.name = "B".into();
    let b = files.autosave(&p, 2, || false).unwrap().unwrap();
    assert!(files.retry_retention(0).is_err());
    assert_eq!(files.autosaves(p.id).unwrap().len(), 2);
    files.retry_retention(1).unwrap();
    assert_eq!(files.autosaves(p.id).unwrap(), vec![b]);
    assert_eq!(fs::read(manual).unwrap(), bytes);
}

#[test]
fn autosave_does_not_skip_repeated_content_after_save_during_a_directory_failure() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.name = "A".into();
    files.autosave(&p, 5, || false).unwrap();
    p.name = "B".into();
    let b = files.autosave(&p, 5, || false).unwrap().unwrap();
    let root = files.root().unwrap();
    let (again, mut edit) = ProjectFiles::open(root).unwrap();
    fs::rename(root.join("Autosave"), root.join("Away")).unwrap();
    fs::write(root.join("Autosave"), b"occupied").unwrap();
    edit.name = "Manual".into();
    again.save(&edit).unwrap();
    fs::rename(root.join("Autosave"), root.join("occupied")).unwrap();
    fs::rename(root.join("Away"), root.join("Autosave")).unwrap();
    let (next, manual) = ProjectFiles::open(root).unwrap();
    assert_eq!(manual, edit);
    let n = next
        .autosave(&p, 5, || false)
        .unwrap()
        .expect("B is a new revision after Manual");
    assert!(n.sequence > b.sequence);
}

#[test]
fn autosave_keeps_the_order_after_an_absent_directory_on_a_first_manual_save() {
    for legacy in [true, false] {
        let dir = tempdir().unwrap();
        let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
        let root = files.root().unwrap();
        if legacy {
            fs::write(root.join(MANIFEST), serde_json::to_vec(&p).unwrap()).unwrap();
        }
        p.name = "First".into();
        files.autosave(&p, 5, || false).unwrap();
        p.name = "Second".into();
        let b = files.autosave(&p, 5, || false).unwrap().unwrap();
        let (again, mut manual) = ProjectFiles::open(if legacy { root } else { &b.path }).unwrap();
        fs::rename(root.join("Autosave"), root.join("Away")).unwrap();
        manual.name = "Manual".into();
        again.save(&manual).unwrap();
        fs::rename(root.join("Away"), root.join("Autosave")).unwrap();
        let (reopened, document) = ProjectFiles::open(root).unwrap();
        assert_eq!(document, manual);
        let c = reopened.autosave(&p, 5, || false).unwrap();
        assert!(
            c.is_some_and(|s| s.sequence > b.sequence),
            "legacy={legacy}"
        );
    }
}

#[test]
fn autosave_open_rejects_an_order_or_timestamp_inconsistent_with_the_filename() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 167.;
    let copy = files.autosave(&p, 1, || false).unwrap().unwrap();
    let bytes = fs::read(&copy.path).unwrap();
    for key in ["saveSequence", "savedAtMs"] {
        let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        json[key] = u64::MAX.into();
        fs::write(&copy.path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(ProjectFiles::open(&copy.path).is_err(), "{key}");
    }
    fs::write(&copy.path, bytes).unwrap();
    let (reopened, original) = ProjectFiles::open(&copy.path).unwrap();
    assert_eq!(original, p);
    reopened.save(&original).unwrap();
}

#[test]
fn autosave_opened_copy_never_overwrites_a_replaced_or_damaged_original() {
    for different_song in [true, false] {
        let dir = tempdir().unwrap();
        let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
        files.save(&p).unwrap();
        p.name = "Restore me".into();
        let copy = files.autosave(&p, 2, || false).unwrap().unwrap();
        let (mut restored, original) = ProjectFiles::open(&copy.path).unwrap();
        assert!(!restored.needs_save_as());
        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
        let asset = restored.collect_recording(&sample).unwrap();
        let path = files.root().unwrap().join(&asset.path);
        let mut edited = Session::new(original).unwrap();
        let inst = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
        let id = inst.id;
        edited
            .execute(Command::Compound(vec![
                Command::AddNode(inst),
                Command::SetRecordings(id, vec![asset.id], vec![asset]),
            ]))
            .unwrap();
        let original = edited.snapshot();
        let manual = files.root().unwrap().join(MANIFEST);
        let replacement = if different_song {
            serde_json::to_vec(&Project::new("Other song")).unwrap()
        } else {
            b"{".to_vec()
        };
        fs::write(&manual, &replacement).unwrap();
        let failure = restored
            .save(&original)
            .expect_err("must preserve the replacement");
        assert!(failure.to_string().contains("Save As"));
        assert!(!path.exists());
        assert_eq!(fs::read(&manual).unwrap(), replacement);
        restored.save_as(&original, dir.path(), "Rescued").unwrap();
        assert_eq!(
            ProjectFiles::open(restored.root().unwrap()).unwrap().1,
            *original
        );
        assert_eq!(fs::read(&manual).unwrap(), replacement);
    }
}

#[test]
fn autosave_can_cancel_slow_rotation_after_publication_and_retry_without_rewriting() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 109.;
    let first = files.autosave(&p, 1, || false).unwrap().unwrap();
    p.bpm = 111.;
    let result = files.autosave(&p, 1, || files.autosaves(p.id).unwrap().len() > 1);
    assert!(
        matches!(result,Err(StorageError::Retention(error)) if error.kind()==std::io::ErrorKind::Interrupted)
    );
    let snapshots = files.autosaves(p.id).unwrap();
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[1], first);
    assert_eq!(ProjectFiles::open(&snapshots[0].path).unwrap().1, p);
    files.retry_retention(1).unwrap();
    assert_eq!(files.autosaves(p.id).unwrap(), [snapshots[0].clone()]);
}

#[test]
fn autosave_restore_handles_the_directory_spelling_returned_by_the_volume() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let root = files.root().unwrap();
    fs::create_dir(root.join("autosave")).unwrap();
    p.bpm = 117.;
    let copy = files.autosave(&p, 2, || false).unwrap().unwrap();
    let bytes = fs::read(&copy.path).unwrap();
    let (restored, mut loaded) = ProjectFiles::open(&copy.path).unwrap();
    assert!(restored.opened_snapshot());
    assert_eq!(restored.root(), Some(root));
    loaded.bpm = 154.;
    restored.save(&loaded).unwrap();
    assert_eq!(fs::read(&copy.path).unwrap(), bytes);
    assert_eq!(ProjectFiles::open(root).unwrap().1, loaded);
}

#[test]
fn autosave_restore_can_rescue_a_snapshot_beside_another_song() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 117.;
    let copy = files.autosave(&p, 2, || false).unwrap().unwrap();
    let mut newer = p.clone();
    newer.bpm = 177.;
    let previous = files.autosave(&newer, 2, || false).unwrap().unwrap();
    let manual = files.root().unwrap().join(MANIFEST);
    let replacement = serde_json::to_vec(&Project::new("Other song")).unwrap();
    fs::write(&manual, &replacement).unwrap();
    let (mut restored, mut loaded) = ProjectFiles::open(&copy.path).unwrap();
    assert!(restored.needs_save_as());
    assert_eq!(loaded, p);
    loaded.name = "New edits".into();
    assert!(restored.save(&loaded).is_err());
    assert!(restored.autosave(&loaded, 2, || false).is_err());
    assert!(restored.retry_retention(1).is_err());
    assert!(copy.path.exists());
    assert!(previous.path.exists());
    assert!(files.retry_retention(1).is_err());
    assert!(copy.path.exists());
    restored.save_as(&loaded, dir.path(), "Recovered").unwrap();
    assert_eq!(fs::read(&manual).unwrap(), replacement);
    assert_eq!(
        ProjectFiles::open(restored.root().unwrap()).unwrap().1,
        loaded
    );
}

#[test]
fn autosave_restore_can_rescue_a_snapshot_beside_an_unreadable_manual_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let manual = files.root().unwrap().join(MANIFEST);
    let original = fs::read(&manual).unwrap();
    p.bpm = 117.;
    let copy = files.autosave(&p, 2, || false).unwrap().unwrap();
    let permissions = fs::metadata(&manual).unwrap().permissions();
    fs::set_permissions(&manual, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&manual).is_err() {
        let (mut restored, loaded) = ProjectFiles::open(&copy.path).unwrap();
        assert_eq!(loaded, p);
        assert!(restored.needs_save_as());
        assert!(restored.save(&loaded).is_err());
        restored.save_as(&loaded, dir.path(), "Recovered").unwrap();
        assert_eq!(ProjectFiles::open(restored.root().unwrap()).unwrap().1, p);
    }
    fs::set_permissions(&manual, permissions).unwrap();
    assert_eq!(fs::read(&manual).unwrap(), original);
}

#[test]
fn autosave_restore_distinguishes_an_unsupported_or_invalid_sibling_from_a_damaged_copy() {
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    p.bpm = 177.;
    let first = files.autosave(&p, 2, || false).unwrap().unwrap();
    p.bpm = 178.;
    let second = files.autosave(&p, 2, || false).unwrap().unwrap();
    p.bpm = 179.;
    let manual = files.root().unwrap().join(MANIFEST);
    for kind in ["future", "invalid", "unknown"] {
        let mut other = serde_json::to_value(Project::new("Other song")).unwrap();
        match kind {
            "future" => other["schemaVersion"] = 2.into(),
            "invalid" => other["name"] = "".into(),
            _ => other["nodes"] = "unsupported".into(),
        };
        fs::write(&manual, serde_json::to_vec(&other).unwrap()).unwrap();
        let (restored, _) = ProjectFiles::open(&first.path).unwrap();
        assert!(restored.needs_save_as());
        assert!(restored.retry_retention(1).is_err(), "{kind}");
        assert!(restored.autosave(&p, 1, || false).is_err(), "{kind}");
        assert!(first.path.exists() && second.path.exists());
        assert_eq!(files.autosaves(p.id).unwrap().len(), 2);
    }
}

#[test]
fn autosave_rechecks_project_identity_after_staging_and_before_every_removal() {
    for rotation in [false, true] {
        let dir = tempdir().unwrap();
        let (files, mut song) = ProjectFiles::create(dir.path(), "Song").unwrap();
        files.save(&song).unwrap();
        song.bpm = 177.;
        files.autosave(&song, 3, || false).unwrap();
        if rotation {
            song.bpm = 166.;
            files.autosave(&song, 3, || false).unwrap();
        }
        let older = files.autosaves(song.id).unwrap();
        let manual = files.root().unwrap().join(MANIFEST);
        let replacement = serde_json::to_vec(&Project::new("Other song")).unwrap();
        song.bpm = 188.;
        let mut calls = 0;
        let mut replace_during_check = || {
            calls += 1;
            if calls == 2 {
                fs::write(&manual, &replacement).unwrap();
            }
            false
        };
        let result = if rotation {
            files.retry_retention_cancellable(1, &mut replace_during_check)
        } else {
            files
                .autosave(&song, 1, &mut replace_during_check)
                .map(|_| ())
        };
        assert!(calls >= 2);
        assert!(result.is_err(), "rotation {rotation}");
        assert_eq!(files.autosaves(song.id).unwrap(), older);
        assert_eq!(fs::read(manual).unwrap(), replacement);
    }
}

#[test]
fn autosave_does_not_remove_replacements_or_count_lost_snapshots_during_rotation() {
    for action in ["folder", "replacement", "edited", "lost", "newest"] {
        let dir = tempdir().unwrap();
        let (files, mut song) = ProjectFiles::create(dir.path(), "Song").unwrap();
        files.save(&song).unwrap();
        song.bpm = 177.;
        let first = files.autosave(&song, 3, || false).unwrap().unwrap().path;
        song.bpm = 166.;
        let latest = files.autosave(&song, 3, || false).unwrap().unwrap().path;
        let parent = first.parent().unwrap();
        let replacement = serde_json::to_vec(&Project::new("Other song")).unwrap();
        let mut calls = 0;
        let result = files.retry_retention_cancellable(1, || {
            calls += 1;
            if calls == 3 && action == "folder" {
                let moved = dir.path().join("Moved");
                fs::rename(parent, &moved).unwrap();
                fs::create_dir(parent).unwrap();
                fs::copy(moved.join(first.file_name().unwrap()), &first).unwrap();
            }
            if calls == 4 {
                match action {
                    "replacement" => {
                        fs::rename(&first, dir.path().join("first")).unwrap();
                        fs::write(&first, &replacement).unwrap();
                    }
                    "edited" => fs::write(&first, &replacement).unwrap(),
                    "lost" => fs::remove_file(&latest).unwrap(),
                    "newest" => fs::write(&latest, &replacement).unwrap(),
                    _ => {}
                }
            }
            false
        });
        assert!(result.is_err() && first.is_file(), "{action}: {result:?}");
        if matches!(action, "replacement" | "edited") {
            assert_eq!(fs::read(&first).unwrap(), replacement);
        }
    }
}

#[test]
fn autosave_does_not_replace_a_playable_version_if_a_new_take_vanishes_after_staging() {
    let dir = tempdir().unwrap();
    let (mut files, mut song) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&song).unwrap();
    song.bpm = 177.;
    let first = files.autosave(&song, 1, || false).unwrap().unwrap().path;
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let asset = files.collect_recording(&sample).unwrap();
    let path = files.root().unwrap().join(&asset.path);
    let mut edited = Session::new(song).unwrap();
    let inst = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let id = inst.id;
    edited
        .execute(Command::Compound(vec![
            Command::AddNode(inst),
            Command::SetRecordings(id, vec![asset.id], vec![asset]),
        ]))
        .unwrap();
    let mut calls = 0;
    let result = files.autosave(edited.project(), 1, || {
        calls += 1;
        if calls == 4 {
            fs::rename(&path, dir.path().join("moved.wav")).unwrap();
        }
        false
    });
    assert!(calls >= 4);
    assert!(result.is_err() && first.is_file(), "{result:?}");
}

#[cfg(unix)]
#[test]
fn autosave_does_not_assign_a_lower_order_or_prune_while_newer_files_are_unreadable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&p).unwrap();
    let mut list = Vec::new();
    for title in ["A", "B", "C"] {
        p.name = title.into();
        list.push(files.autosave(&p, 100, || false).unwrap().unwrap());
    }
    let perms = fs::metadata(&list[2].path).unwrap().permissions();
    for item in &list[1..] {
        fs::set_permissions(&item.path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    let (reopened, mut song) = ProjectFiles::open(files.root().unwrap()).unwrap();
    song.name = "D".into();
    let failed = reopened.autosave(&song, 100, || false);
    let retention = reopened.retry_retention(1);
    for item in &list[1..] {
        fs::set_permissions(&item.path, perms.clone()).unwrap();
    }
    assert!(
        failed.is_err(),
        "published with ambiguous order: {failed:?}"
    );
    assert!(matches!(retention, Err(StorageError::Retention(_))));
    assert_eq!(reopened.autosaves(song.id).unwrap().len(), 3);
    let newest = reopened.autosave(&song, 100, || false).unwrap().unwrap();
    assert!(newest.sequence > list[2].sequence);
    reopened.retry_retention(1).unwrap();
    assert_eq!(reopened.autosaves(song.id).unwrap(), [newest]);
}

#[cfg(unix)]
#[test]
fn autosave_reports_an_inaccessible_recording_and_retries_retention() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let (mut files, mut song) = ProjectFiles::create(dir.path(), "Song").unwrap();
    files.save(&song).unwrap();
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/studio-kit/samples/ClosedHiHat01-01.wav");
    let asset = files.collect_recording(&sample).unwrap();
    let path = files.root().unwrap().join(&asset.path);
    let mut edited = Session::new(song.clone()).unwrap();
    let inst = Node::new(NodeKind::Instrument, "Keys", 0., 0.);
    let id = inst.id;
    edited
        .execute(Command::Compound(vec![
            Command::AddNode(inst),
            Command::SetRecordings(id, vec![asset.id], vec![asset]),
        ]))
        .unwrap();
    let first = files
        .autosave(edited.project(), 2, || false)
        .unwrap()
        .unwrap();
    song.bpm = 153.;
    let newest = files.autosave(&song, 2, || false).unwrap().unwrap();
    let perms = fs::metadata(&path).unwrap().permissions();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let retry = files.retry_retention(1);
    fs::set_permissions(&path, perms).unwrap();
    assert!(
        matches!(retry, Err(StorageError::Retention(_))),
        "{retry:?}"
    );
    assert!(first.path.exists() && newest.path.exists());
    files.retry_retention(1).unwrap();
    assert_eq!(files.autosaves(song.id).unwrap(), [newest]);
}

#[test]
fn autosave_cleanup_error_does_not_claim_publication() {
    let error = StorageError::Retention(std::io::ErrorKind::PermissionDenied.into());
    assert!(!error.to_string().contains("Snapshot saved"));
}
