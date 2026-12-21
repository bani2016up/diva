use diva_domain::{Command::*, *};
use diva_storage::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn wave(stereo: bool) -> Vec<u8> {
    let channels = if stereo { 2_u16 } else { 1 };
    let mut wav = b"RIFF".to_vec();
    wav.extend(40_u32.to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend(channels.to_le_bytes());
    wav.extend(48_000_u32.to_le_bytes());
    wav.extend((96_000 * u32::from(channels)).to_le_bytes());
    wav.extend((2 * channels).to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data\x04\0\0\0");
    let samples = if stereo {
        [-8192_i16, 24576]
    } else {
        [16384, -16384]
    };
    wav.extend(samples.into_iter().flat_map(i16::to_le_bytes));
    wav
}

fn take(files: &mut ProjectFiles, stereo: bool) -> Asset {
    let source = tempdir().unwrap();
    let path = source.path().join("take.wav");
    let bytes = wave(stereo);
    fs::write(&path, &bytes).unwrap();
    let asset = files.collect_recording(&path).unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(asset.kind, AssetKind::Recording);
    assert_eq!(asset.path, format!("Assets/{}/take.wav", asset.id));
    assert!(asset.patches.is_empty());
    assert_eq!(asset.bytes, bytes.len() as u64);
    assert_eq!(asset.checksum, format!("{:x}", Sha256::digest(&bytes)));
    source.close().unwrap();
    asset
}

fn pair(files: &mut ProjectFiles, project: Project) -> Session {
    let a = take(files, false);
    let b = take(files, true);
    assert_ne!(a.id, b.id);
    assert_ne!(a.checksum, b.checksum);
    let mut session = Session::new(project).unwrap();
    let first = Node::new(NodeKind::Instrument, "First", 0., 0.);
    let second = Node::new(NodeKind::Instrument, "Second", 0., 0.);
    let (one, two) = (first.id, second.id);
    session
        .execute(Compound(vec![
            AddNode(first),
            AddNode(second),
            SetRecordings(one, vec![a.id, b.id], vec![a.clone(), b]),
            SetRecordings(two, vec![a.id], vec![]),
            SetValue(Target::Node(two, Param::Attack), 25.),
        ]))
        .unwrap();
    session
}

fn assert_pair(files: &ProjectFiles, project: &Project) {
    let report = files.check(project);
    assert!(report.is_ready(), "{:?}", report.issues);
    assert!(report.paths.is_empty());
    assert_eq!(report.recordings.len(), 2);
    assert_eq!(project.assets.len(), 2);
    let (a, b) = (&project.assets[0], &project.assets[1]);
    assert_eq!(project.nodes[1].recordings, [a.id, b.id]);
    assert_eq!(project.nodes[2].recordings, [a.id]);
    assert_eq!(project.nodes[1].controls[&Param::Attack], 40.);
    assert_eq!(project.nodes[2].controls[&Param::Attack], 25.);
    for (asset, stereo) in [(a, false), (b, true)] {
        let copy = &report.recordings[&asset.id];
        assert_eq!(fs::read(copy).unwrap(), wave(stereo));
        let mut frames = vec![];
        diva_engine::decode_recording(copy, |chunk| frames.extend_from_slice(chunk)).unwrap();
        if stereo {
            assert_eq!(frames, [[-0.25, 0.75]]);
        } else {
            assert_eq!(frames, [[0.5; 2], [-0.5; 2]]);
        }
    }
}

#[test]
fn same_named_takes_survive_save_as_and_offline_zip_relocation() {
    let parent = tempdir().unwrap();
    let (mut files, project) = ProjectFiles::create(parent.path(), "Draft").unwrap();
    let session = pair(&mut files, project);
    let project = session.project();
    // Both original folders were removed by take(), before the first Save.
    assert_pair(&files, project);
    files.save(project).unwrap();
    assert_pair(&files, project);
    files.save_as(project, parent.path(), "Portable").unwrap();
    assert!(
        files
            .check(project)
            .recordings
            .values()
            .all(|p| p.starts_with(files.root().unwrap()))
    );
    let archive_dir = tempdir().unwrap();
    let archive = archive_dir.path().join("Portable.zip");
    assert!(
        Command::new("zip")
            .current_dir(parent.path())
            .arg("-qr")
            .arg(&archive)
            .arg("Portable")
            .status()
            .unwrap()
            .success()
    );
    drop(files);
    parent.close().unwrap();
    let elsewhere = tempdir().unwrap();
    assert!(
        Command::new("unzip")
            .arg("-q")
            .arg(&archive)
            .arg("-d")
            .arg(elsewhere.path())
            .status()
            .unwrap()
            .success()
    );
    let (offline, reopened) = ProjectFiles::open(&elsewhere.path().join("Portable")).unwrap();
    assert_eq!(&reopened, project);
    assert_pair(&offline, &reopened);
    if let Some(path) = std::env::var_os("DIVA_HANDOFF_ZIP") {
        let mut output = fs::File::create_new(path).unwrap();
        std::io::copy(&mut fs::File::open(archive).unwrap(), &mut output).unwrap();
    }
}

#[test]
#[ignore = "Supply the extracted project folder on the receiving Mac"]
fn verify_transferred_recordings() {
    let directory = std::env::var_os("DIVA_HANDOFF_DIRECTORY").unwrap();
    let (files, project) = ProjectFiles::open(Path::new(&directory)).unwrap();
    assert_pair(&files, &project);
}

#[test]
fn failed_import_keeps_the_last_sound_and_repair_requires_the_exact_recording() {
    let parent = tempdir().unwrap();
    let (mut files, project) = ProjectFiles::create(parent.path(), "Draft").unwrap();
    let session = pair(&mut files, project);
    let project = session.project();
    let bad = parent.path().join("bad.wav");
    fs::write(&bad, b"garbage").unwrap();
    assert!(files.collect_recording(&bad).is_err());
    assert_pair(&files, project);
    files.save(project).unwrap();
    let first = &project.assets[0];
    let path = files.root().unwrap().join(&first.path);
    fs::remove_file(&path).unwrap();
    let (mut opened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    let report = opened.check(&project);
    assert_eq!(report.issues.len(), 1);
    let issue = &report.issues[0];
    assert_eq!(issue.asset, Some(first.id));
    assert_eq!(issue.expected, first.path);
    assert_eq!(issue.nodes, [project.nodes[1].id, project.nodes[2].id]);
    assert!(report.paths.is_empty() && report.recordings.is_empty());
    assert!(matches!(
        opened.export(
            &project,
            &parent.path().join("out.wav"),
            &ExportOptions::defaults(&project, &[]),
            ExportConsent::default(),
            |_| true
        ),
        Err(StorageError::Unresolved(_))
    ));
    fs::write(&bad, wave(true)).unwrap();
    assert!(opened.locate(&project, first.id, &bad).is_err());
    assert!(!path.exists());
    fs::write(&path, wave(true)).unwrap();
    assert!(opened.check(&project).issues[0].reason.contains("checksum"));
    opened.save_as(&project, parent.path(), "Recover").unwrap();
    assert!(!opened.check(&project).is_ready());
    fs::write(&bad, wave(false)).unwrap();
    opened.locate(&project, first.id, &bad).unwrap();
    assert_pair(&opened, &project);
    assert_eq!(fs::read(path).unwrap(), wave(true));
}

#[test]
fn matching_checksums_cannot_make_malformed_audio_ready_or_publish_a_bad_repair() {
    let parent = tempdir().unwrap();
    let (mut files, project) = ProjectFiles::create(parent.path(), "Draft").unwrap();
    let session = pair(&mut files, project);
    let mut edited = session.project().clone();
    files.save(&edited).unwrap();
    let bad = vec![0; 48];
    let root = files.root().unwrap();
    let asset = &mut edited.assets[0];
    let id = asset.id;
    asset.checksum = format!("{:x}", Sha256::digest(&bad));
    let path = root.join(&asset.path);
    fs::write(&path, &bad).unwrap();
    fs::write(root.join(MANIFEST), serde_json::to_vec(&edited).unwrap()).unwrap();
    let (opened, project) = ProjectFiles::open(root).unwrap();
    assert!(!opened.check(&project).is_ready());
    fs::remove_file(&path).unwrap();
    let replacement = parent.path().join("same-bytes.wav");
    fs::write(&replacement, bad).unwrap();
    assert!(opened.locate(&project, id, &replacement).is_err());
    assert!(!path.exists());
}

#[test]
fn cancelled_and_failed_saves_keep_the_old_manifest_and_history_survives_save_as() {
    let parent = tempdir().unwrap();
    let (mut files, original) = ProjectFiles::create(parent.path(), "Draft").unwrap();
    files.save(&original).unwrap();
    let old = files.root().unwrap().to_path_buf();
    let mut session = pair(&mut files, original.clone());
    let active = session.snapshot();
    let staged = files.check(&active).recordings[&active.assets[0].id].clone();
    fs::write(&staged, wave(true)).unwrap();
    assert!(files.save(&active).is_err());
    assert_eq!(ProjectFiles::open(&old).unwrap().1, original);
    fs::write(&staged, wave(false)).unwrap();
    let mut checks = 0;
    assert!(matches!(
        files.save_cancellable(&active, || {
            checks += 1;
            checks > 1
        }),
        Err(StorageError::Cancelled)
    ));
    assert_eq!(ProjectFiles::open(&old).unwrap().1, original);
    assert_pair(&files, &active);
    files.save(&active).unwrap();
    assert!(session.undo());
    assert_eq!(session.project(), &original);
    assert!(matches!(
        files.save_as_cancellable(session.project(), parent.path(), "Copy", || true),
        Err(StorageError::Cancelled)
    ));
    assert_eq!(files.root().unwrap(), old);
    files
        .save_as(session.project(), parent.path(), "Copy")
        .unwrap();
    fs::rename(old, parent.path().join("Moved")).unwrap();
    assert!(session.redo());
    assert_eq!(session.snapshot(), active);
    assert_pair(&files, session.project());
    files.save(session.project()).unwrap();
    let (reopened, project) = ProjectFiles::open(files.root().unwrap()).unwrap();
    assert_pair(&reopened, &project);
}

#[test]
fn flac_is_portable_and_cannot_escape_assets_through_a_link() {
    let parent = tempdir().unwrap();
    let (mut files, project) = ProjectFiles::create(parent.path(), "Draft").unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/upright-piano/samples/C8vL.flac");
    let asset = files.collect_recording(&sample).unwrap();
    let mut session = Session::new(project).unwrap();
    let node = Node::new(NodeKind::Instrument, "Test", 0., 0.);
    let id = node.id;
    session
        .execute(Compound(vec![
            AddNode(node),
            SetRecordings(id, vec![asset.id], vec![asset.clone()]),
        ]))
        .unwrap();
    let project = session.project();
    files.save(project).unwrap();
    let root = files.root().unwrap();
    let path = root.join(&asset.path);
    let (reopened, loaded) = ProjectFiles::open(root).unwrap();
    assert_eq!(reopened.check(&loaded).recordings[&asset.id], path);
    fs::remove_file(&path).unwrap();
    let replacement = parent.path().join("backup.bin");
    fs::copy(&sample, &replacement).unwrap();
    reopened.locate(&loaded, asset.id, &replacement).unwrap();
    assert!(reopened.check(&loaded).is_ready());
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&replacement, &path).unwrap();
    assert!(ProjectFiles::open(root).is_err());
    assert!(!files.check(project).is_ready());
    assert!(files.locate(project, asset.id, &sample).is_err());
}

#[test]
fn an_existing_recording_id_cannot_be_republished_with_other_bytes() {
    let parent = tempdir().unwrap();
    let (mut files, original) = ProjectFiles::create(parent.path(), "Draft").unwrap();
    let session = pair(&mut files, original);
    let project = session.project();
    let mut changed = project.clone();
    changed.assets[0].checksum = project.assets[1].checksum.clone();
    let wrong = parent.path().join("wrong.wav");
    fs::write(&wrong, wave(true)).unwrap();
    let reject_substitution = |files: &ProjectFiles| {
        assert!(
            files
                .locate(&changed, changed.assets[0].id, &wrong)
                .is_err()
        );
        assert!(files.save(&changed).is_err());
        assert_pair(files, project);
    };
    reject_substitution(&files);
    files.save(project).unwrap();
    reject_substitution(&files);
    let root = files.root().unwrap().to_path_buf();
    assert!(files.save_as(&changed, parent.path(), "Other").is_err());
    assert_eq!(files.root().unwrap(), root);
    let (reopened, saved) = ProjectFiles::open(&root).unwrap();
    assert_eq!(&saved, project);
    assert_pair(&reopened, &saved);
    let mut empty = project.clone();
    empty.nodes.truncate(1);
    empty.assets.clear();
    files.save_as(&empty, parent.path(), "Hidden").unwrap();
    reject_substitution(&files);
}

fn reject_inconsistent_flac(valid_prefix: usize, edit: impl FnOnce(&mut [u8])) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/sounds/clean-guitar/samples/bridge/small/C3_s2_02.flac");
    let mut bytes = fs::read(source).unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("mismatch.flac");
    edit(&mut bytes);
    fs::write(&path, bytes).unwrap();
    let imported = ProjectFiles::scratch().collect_recording(&path);
    let mut peak = 0_f32;
    let mut emitted = 0;
    let decoded = diva_engine::decode_recording(&path, |data| {
        emitted += data.len();
        for frame in data {
            peak = peak.max(frame[0].abs());
        }
    });
    assert!(
        imported.is_err() && decoded.is_err(),
        "imported={}, decoded={decoded:?}, peak={peak}",
        imported.is_ok()
    );
    assert_eq!(
        emitted, valid_prefix,
        "forwarded audio from an invalid frame"
    );
}

#[test]
fn flac_bit_depth_must_match_streaminfo() {
    reject_inconsistent_flac(0, |bytes| bytes[21] = 0x70);
}

#[test]
fn flac_rate_must_match_streaminfo() {
    reject_inconsistent_flac(0, |bytes| bytes[18] = 1);
}

#[test]
fn flac_frames_cannot_be_reordered_even_with_valid_frame_checksums() {
    // The first two complete frames of the bundled guitar recording.
    reject_inconsistent_flac(0, |bytes| bytes[8322..15774].rotate_left(11970 - 8322));
}

#[test]
fn flac_frame_order_is_checked_beyond_the_first_block() {
    reject_inconsistent_flac(4096, |bytes| bytes[11970..19433].rotate_left(15774 - 11970));
}

#[test]
fn flac_streaminfo_cannot_claim_smaller_blocks_than_the_encoded_audio() {
    reject_inconsistent_flac(0, |bytes| {
        bytes[8..10].copy_from_slice(&2048_u16.to_be_bytes());
        bytes[10..12].copy_from_slice(&2048_u16.to_be_bytes());
    });
}

// Two 4,096-sample mono frames. Each second-frame variant has its own valid
// CRC, but only the original matches the PCM digest in STREAMINFO.
fn two_frame_flac(replace_second: bool) -> Vec<u8> {
    let mut bytes = b"fLaC\x80\0\0\x22\x10\0\x10\0\0\0\x0b\0\0\x0b".to_vec();
    bytes.extend(b"\x0a\xc4\x40\xf0\0\0\x20\0");
    bytes.extend(b"\xf8\x50\xeb\x39\x98\x34\xc4\x52\x9a\xe2\x12\xae\x2e\x33\x0f\xac");
    bytes.extend(b"\xff\xf8\xc9\x08\0\x95\x01\0\x09\xa1\x9c");
    bytes.extend(if replace_second {
        b"\xff\xf8\xc9\x08\x01\x92\x01\0\x0f\xcd\xf0"
    } else {
        b"\xff\xf8\xc9\x08\x01\x92\x01\0\x09\xcd\xe4"
    });
    bytes
}

#[test]
fn flac_collection_and_decoding_reject_changed_pcm_despite_valid_frame_checksums() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("take.flac");
    fs::write(&path, two_frame_flac(true)).unwrap();
    let imported = ProjectFiles::scratch().collect_recording(&path);
    let inspected = diva_engine::inspect_recording(&path);
    let decoded = diva_engine::decode_recording(&path, |_| {});
    assert!(
        imported.is_err() && inspected.is_err() && decoded.is_err(),
        "imported={}, inspected={inspected:?}, decoded={decoded:?}",
        imported.is_ok()
    );
}

#[test]
fn flac_accepts_matching_and_omitted_pcm_checksums() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("take.flac");
    for omitted in [false, true] {
        let mut bytes = two_frame_flac(omitted);
        if omitted {
            bytes[26..42].fill(0);
        }
        fs::write(&path, bytes).unwrap();
        ProjectFiles::scratch().collect_recording(&path).unwrap();
        let mut output = Vec::new();
        let info =
            diva_engine::decode_recording(&path, |data| output.extend_from_slice(data)).unwrap();
        assert_eq!(info.frames, 8192);
        assert_eq!(output.len(), 8192);
        assert_eq!(output[0], [0.25; 2]);
        let last = if omitted { -0.25 } else { 0.25 };
        assert_eq!(output[8191], [last; 2]);
    }
}

// Constant 8-bit stereo with a 9-bit difference channel. Frame CRCs are valid.
// The reconstructed channel must fit in 8 bits before conversion or hashing.
fn stereo_difference_flac(frame: &[u8], digest: [u8; 16]) -> Vec<u8> {
    let mut bytes = b"fLaC\x80\0\0\x22\0\x10\0\x10".to_vec();
    bytes.extend([0; 6]);
    bytes.extend(b"\x0a\xc4\x42\x70\0\0\0\x10");
    bytes.extend(digest);
    bytes.extend(frame);
    bytes
}

#[test]
fn flac_preserves_signed_limits_after_stereo_reconstruction() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("limits.flac");
    for (frame, right) in [
        (b"\xff\xf8\x69\x82\0\x0f\xbc\0\x7f\0\0\x80\xb7\x5c", 126.),
        (b"\xff\xf8\x69\x82\0\x0f\xbc\0\x7f\0\x7f\x80\xb5\x5a", -128.),
    ] {
        fs::write(&path, stereo_difference_flac(frame, [0; 16])).unwrap();
        ProjectFiles::scratch().collect_recording(&path).unwrap();
        let mut output = Vec::new();
        diva_engine::decode_recording(&path, |data| output.extend_from_slice(data)).unwrap();
        assert_eq!(output, [[127. / 128., right / 128.]; 16]);
    }
}

#[test]
fn flac_rejects_out_of_range_stereo_before_emitting_any_audio() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("overflow.flac");
    let overflow = b"\xff\xf8\x69\x82\0\x0f\xbc\0\x7f\0\x80\x80\x37\x55";
    // MD5 of 16 copies of (127, 126). Truncating 382 to one byte would also match.
    let truncated = *b"\x86\x27\xf6\xc7\x45\xc3\x43\x2f\x2a\xcf\xe4\xab\x5c\xef\x6c\x85";
    for (frame, digest) in [
        (overflow, [0; 16]),
        (overflow, truncated),
        (
            b"\xff\xf8\x69\x82\0\x0f\xbc\0\x80\0\x7f\x80\xb9\x72",
            [0; 16],
        ),
        (
            b"\xff\xf8\x69\x92\0\x0f\x1e\0\x80\x80\x40\0\xa4\xd8",
            [0; 16],
        ),
    ] {
        fs::write(&path, stereo_difference_flac(frame, digest)).unwrap();
        let imported = ProjectFiles::scratch().collect_recording(&path);
        let mut output = Vec::new();
        let decoded = diva_engine::decode_recording(&path, |data| output.extend_from_slice(data));
        assert!(
            imported.is_err() && decoded.is_err() && output.is_empty(),
            "imported={}, decoded={decoded:?}, first sample={:?}",
            imported.is_ok(),
            output.first()
        );
    }
}

#[test]
fn autosave_keeps_incoming_recordings_portable_before_a_manual_save() {
    let dir = tempdir().unwrap();
    let (mut files, original) = ProjectFiles::create(dir.path(), "Unplugged").unwrap();
    files.save(&original).unwrap();
    let mut session = pair(&mut files, original.clone());
    let first = files
        .autosave(session.project(), 100, || false)
        .unwrap()
        .unwrap();
    let root = files.root().unwrap().to_owned();
    for asset in &session.project().assets {
        assert!(root.join(&asset.path).is_file());
    }
    assert_eq!(ProjectFiles::open(&root).unwrap().1, original);
    let consumer = session.project().nodes[1].id;
    let retained = session.project().assets[0].id;
    session
        .execute(SetRecordings(consumer, vec![retained], vec![]))
        .unwrap();
    files
        .autosave(session.project(), 100, || false)
        .unwrap()
        .unwrap();
    assert_eq!(fs::read_dir(root.join("Assets")).unwrap().count(), 2);
    assert_eq!(fs::read_dir(root.join("Autosave")).unwrap().count(), 2);
    drop(files);
    let moved = dir.path().join("Moved");
    fs::rename(&root, &moved).unwrap();
    let (reopened, project) =
        ProjectFiles::open(&moved.join(first.path.strip_prefix(root).unwrap())).unwrap();
    assert_pair(&reopened, &project);
    reopened.save(&project).unwrap();
    assert_pair(&reopened, &ProjectFiles::open(&moved).unwrap().1);
}

#[test]
fn autosave_refuses_to_change_an_installed_recording_in_place() {
    let dir = tempdir().unwrap();
    let (mut files, p) = ProjectFiles::create(dir.path(), "Pinned").unwrap();
    let session = pair(&mut files, p);
    files.save(session.project()).unwrap();
    let mut altered = session.project().clone();
    let take = &mut altered.assets[0];
    // Even if someone replaces the copy and supplies a consistent new digest,
    // a published ID cannot acquire different contents.
    let bytes = wave(true);
    take.checksum = format!("{:x}", Sha256::digest(&bytes));
    take.bytes = bytes.len() as u64;
    fs::write(files.root().unwrap().join(&take.path), bytes).unwrap();
    assert!(matches!(
        files.autosave(&altered, 100, || false),
        Err(StorageError::Invalid("A recording cannot change in place"))
    ));
    assert!(files.autosaves(altered.id).unwrap().is_empty());
}

#[test]
fn autosave_does_not_evict_a_usable_copy_for_one_with_an_invalid_recording_path() {
    let dir = tempdir().unwrap();
    let (mut files, p) = ProjectFiles::create(dir.path(), "Pinned").unwrap();
    let mut session = pair(&mut files, p);
    let a = files
        .autosave(session.project(), 2, || false)
        .unwrap()
        .unwrap();
    session.execute(RenameProject("Later".into())).unwrap();
    let b = files
        .autosave(session.project(), 2, || false)
        .unwrap()
        .unwrap();
    let original = &session.project().assets[0].path;
    let unsafe_copy = fs::read_to_string(&b.path)
        .unwrap()
        .replace(original, "../tone.wav");
    fs::write(&b.path, &unsafe_copy).unwrap();
    assert!(matches!(
        ProjectFiles::open(&b.path),
        Err(StorageError::UnsafePath(_))
    ));
    files.retry_retention(1).unwrap();
    assert!(a.path.exists());
    assert_eq!(fs::read_to_string(&b.path).unwrap(), unsafe_copy);
}

#[test]
fn autosave_protects_the_manual_manifest_with_an_invalid_recording_path() {
    let dir = tempdir().unwrap();
    let (mut files, p) = ProjectFiles::create(dir.path(), "Pinned").unwrap();
    let mut session = pair(&mut files, p);
    files.save(session.project()).unwrap();
    session.execute(RenameProject("Later".into())).unwrap();
    let copy = files
        .autosave(session.project(), 2, || false)
        .unwrap()
        .unwrap();
    let original = &session.project().assets[0].path;
    let manual = files.root().unwrap().join(MANIFEST);
    let broken = fs::read_to_string(&manual)
        .unwrap()
        .replace(original, "../tone.wav");
    fs::write(&manual, &broken).unwrap();
    assert!(matches!(
        ProjectFiles::open(&manual),
        Err(StorageError::UnsafePath(_))
    ));
    let (from_copy, mut restored) = ProjectFiles::open(&copy.path).unwrap();
    assert!(from_copy.needs_save_as());
    assert!(from_copy.save(&restored).is_err());
    restored.bpm = 135.;
    assert!(
        from_copy
            .autosave(&restored, 5, || false)
            .unwrap()
            .is_some()
    );
    assert_eq!(fs::read_to_string(manual).unwrap(), broken);
}

#[test]
fn autosave_does_not_count_an_incomplete_recording_as_a_replacement_for_a_healthy_take() {
    for missing in [true, false] {
        let dir = tempdir().unwrap();
        let (mut files, p) = ProjectFiles::create(dir.path(), "Song").unwrap();
        let mut session = Session::new(p).unwrap();
        let instrument = Node::new(NodeKind::Instrument, "Takes", 0., 0.);
        let id = instrument.id;
        session.execute(AddNode(instrument)).unwrap();
        let original = take(&mut files, false);
        session
            .execute(SetRecordings(id, vec![original.id], vec![original]))
            .unwrap();
        let a = files
            .autosave(session.project(), 2, || false)
            .unwrap()
            .unwrap();
        let replacement = take(&mut files, true);
        let path = files.root().unwrap().join(&replacement.path);
        session
            .execute(SetRecordings(id, vec![replacement.id], vec![replacement]))
            .unwrap();
        let b = files
            .autosave(session.project(), 2, || false)
            .unwrap()
            .unwrap();
        if missing {
            fs::rename(&path, path.with_extension("away")).unwrap();
        } else {
            let mut damaged = fs::read(&path).unwrap();
            *damaged.last_mut().unwrap() ^= 1;
            fs::write(&path, damaged).unwrap();
        }
        files.retry_retention(1).unwrap();
        assert!(a.path.exists() && b.path.exists(), "missing={missing}");
        assert!(files.autosave(session.project(), 1, || false).is_err());
        assert!(a.path.exists() && b.path.exists());
        let (restored, complete) = ProjectFiles::open(&a.path).unwrap();
        assert!(restored.check(&complete).is_ready());
    }
}
