//! Machine-local leases for interrupted edits. All music remains in the project folder.
use super::*;
use std::fs::TryLockError;
use std::os::unix::fs::MetadataExt;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Marker {
    project: Id,
    root: PathBuf,
    device: u64,
    inode: u64,
    manifest: String,
    // Older backups may contain revisions the musician deliberately discarded.
    previous: u64,
    #[serde(default)]
    session: Option<Id>,
    opened: Option<SaveOrder>,
    scratch: bool,
}

impl Marker {
    fn path(&self, directory: &Path) -> PathBuf {
        directory.join(format!(
            "session-{}-{}-{}.json",
            self.device, self.inode, self.project
        ))
    }
    fn check(&self, directory: &Path, path: &Path) -> Result<()> {
        if self.path(directory) != path
            || self.manifest.is_empty()
            || Path::new(&self.manifest).file_name() != Some(self.manifest.as_ref())
            || self.root.canonicalize()? != self.root
        {
            return Err(StorageError::UnsafePath(path.to_owned()));
        }
        let meta = fs::metadata(&self.root)?;
        if !meta.is_dir() || self.device != meta.dev() || self.inode != meta.ino() {
            return Err(StorageError::Invalid(
                "The original project folder has moved. Open its Autosave folder or reconnect the original volume.",
            ));
        }
        Ok(())
    }
}

/// Keep the descriptor open while the document is active. Only an explicit
/// finish retires the marker. A crash or power loss releases the OS lock.
#[derive(Debug)]
pub struct Recovery {
    path: PathBuf,
    lease: File,
    history_unavailable: bool,
    location: Location,
    save_as: bool,
}

fn verify_lease(path: &Path, file: &File) -> Result<()> {
    let current = fs::symlink_metadata(path)?;
    let held = file.metadata()?;
    if current.is_file() && held.ino() == current.ino() && held.dev() == current.dev() {
        Ok(())
    } else {
        Err(StorageError::Invalid("The recovery marker changed"))
    }
}

fn update_marker(path: &Path, marker: &Marker, lease: &mut File) -> Result<()> {
    let directory = path.parent().expect("recovery marker");
    marker.check(directory, path)?;
    let mut staging = NamedTempFile::new_in(directory)?;
    serde_json::to_writer(&mut staging, marker)?;
    staging.as_file().sync_all()?;
    staging.as_file().lock()?;
    verify_lease(path, lease)?;
    *lease = staging.persist(path)?;
    Ok(())
}

pub struct Recovered {
    pub session: Recovery,
    pub files: ProjectFiles,
    pub project: Project,
    pub timestamp_ms: u64,
    pub autosave: bool,
    pub fallback: bool,
}

impl Recovery {
    pub fn start(directory: &Path, files: &ProjectFiles, id: Id) -> Result<Self> {
        fs::create_dir_all(directory)?;
        let directory = directory.canonicalize()?;
        let location = match files.location.as_ref() {
            Some(loc) if loc.project_id == id => loc.clone(),
            Some(_) => return Err(StorageError::Invalid("Cannot track a different song here")),
            None => {
                let examples = directory.join("Examples");
                fs::create_dir_all(&examples)?;
                if examples.canonicalize()? != examples {
                    return Err(StorageError::UnsafePath(examples));
                }
                destination(&examples, &Id::new().to_string(), id)?
            }
        };
        location.check_identity()?;
        let meta = fs::metadata(&location.root)?;
        let (opened, manual) = {
            let publication = location.publication.lock().expect("file worker");
            (
                publication.opened.as_deref().map(read_order).transpose()?,
                publication.last_order,
            )
        };
        let history = files
            .autosaves(id)
            .and_then(|list| Ok(Autosave::latest(&list, id)?.map_or(0, |s| s.sequence)));
        let history_unavailable = history.is_err();
        let marker = Marker {
            project: id,
            root: location.root.clone(),
            device: meta.dev(),
            inode: meta.ino(),
            manifest: location
                .manifest
                .file_name()
                .and_then(|f| f.to_str())
                .ok_or_else(|| StorageError::UnsafePath(location.manifest.clone()))?
                .to_owned(),
            session: Some(Id::new()),
            previous: manual.max(history.unwrap_or(0)),
            opened,
            scratch: files.location.is_none(),
        };
        let path = marker.path(&directory);
        marker.check(&directory, &path)?;
        let mut staging = NamedTempFile::new_in(&directory)?;
        serde_json::to_writer(&mut staging, &marker)?;
        staging.as_file().sync_all()?;
        staging.as_file().lock()?;
        let lease = staging.persist_noclobber(&path).map_err(|error| {
            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                StorageError::Invalid(
                    "Another session is open or awaiting recovery for this folder. Use Save As for an independent copy.",
                )
            } else {
                error.into()
            }
        })?;
        let session = Self {
            path,
            lease,
            history_unavailable,
            location,
            save_as: marker.scratch,
        };
        session.register_history(&marker);
        Ok(session)
    }

    fn register_history(&self, marker: &Marker) {
        let mut publication = self.location.publication.lock().expect("file worker");
        publication.previous = marker.previous;
        publication.recovery_session = marker.session;
    }

    pub fn history_unavailable_at_open(&self) -> bool {
        self.history_unavailable
    }

    pub fn needs_save_as(&self) -> bool {
        self.save_as
    }

    /// Give an otherwise temporary example a permanent source for its snapshots.
    /// The editable document still has no manual Save destination.
    pub fn autosave_files(&self, files: &ProjectFiles) -> Result<ProjectFiles> {
        if files.root().is_some_and(|root| root != self.location.root) {
            return Err(StorageError::Invalid(
                "Autosave belongs to a different project",
            ));
        }
        let mut copy = files.clone();
        if copy.location.is_none() {
            copy.location = Some(self.location.clone());
        }
        Ok(copy)
    }

    pub fn finish(self) -> Result<()> {
        self.try_finish()
    }

    pub fn try_finish(&self) -> Result<()> {
        verify_lease(&self.path, &self.lease)?;
        fs::remove_file(&self.path)?;
        Ok(())
    }

    /// Reopen at most one interrupted project per launch. Do not lose other
    /// sessions when a volume is unavailable or another process has the lease.
    pub fn resume(directory: &Path) -> Result<Option<Recovered>> {
        if !directory.try_exists()? {
            return Ok(None);
        }
        let directory = directory.canonicalize()?;
        let mut pending = Vec::new();
        for entry in fs::read_dir(&directory)? {
            let item = entry?;
            if item.file_type()?.is_file()
                && item
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.starts_with("session-") && s.ends_with(".json"))
            {
                pending.push((item.metadata()?.modified()?, item.path()));
            }
        }
        pending.sort_unstable_by(|a, b| b.cmp(a));
        let mut failure = None;
        for (_, path) in pending {
            match Self::claim(&directory, path, None) {
                Ok(Some(recovered)) => return Ok(Some(recovered)),
                Ok(None) => (),
                Err(e) => failure = Some(e),
            }
        }
        failure.map_or(Ok(None), Err)
    }

    /// A musician can reconnect a renamed project by opening that folder.
    /// A copy on a different volume has a distinct identity. Never infer a
    /// move just because two documents happen to share the same project ID.
    pub fn resume_at(directory: &Path, selection: &Path) -> Result<Option<Recovered>> {
        if !directory.try_exists()? {
            return Ok(None);
        }
        let (root, manifest) = if selection.is_dir() {
            (selection, MANIFEST)
        } else {
            let Some(name) = selection.file_name().and_then(|n| n.to_str()) else {
                return Ok(None);
            };
            let parent = selection
                .parent()
                .ok_or_else(|| StorageError::UnsafePath(selection.into()))?;
            if parent
                .file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case("Autosave"))
                && name.starts_with("Diva-")
            {
                // A selected snapshot always requests the exact version.
                return Ok(None);
            }
            (parent, name)
        };
        let root = root.canonicalize()?;
        let directory = directory.canonicalize()?;
        let meta = fs::metadata(&root)?;
        let prefix = format!("session-{}-{}-", meta.dev(), meta.ino());
        for entry in fs::read_dir(&directory)? {
            let item = entry?;
            if item.file_type()?.is_file()
                && item
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.starts_with(&prefix) && s.ends_with(".json"))
                && let Some(recovered) =
                    Self::claim(&directory, item.path(), Some((&root, manifest)))?
            {
                return Ok(Some(recovered));
            }
        }
        Ok(None)
    }

    fn claim(
        directory: &Path,
        path: PathBuf,
        selected: Option<(&Path, &str)>,
    ) -> Result<Option<Recovered>> {
        let file = File::open(&path)?;
        match file.try_lock() {
            Ok(()) => (),
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
        // A normal close may have won the race between open and try_lock.
        if !path.try_exists()? {
            return Ok(None);
        }
        let current = fs::symlink_metadata(&path)?;
        let held = file.metadata()?;
        if !current.is_file() || held.ino() != current.ino() || held.dev() != current.dev() {
            return Ok(None);
        }
        let mut marker: Marker = serde_json::from_reader(BufReader::new(&file))?;
        let moved = selected.is_some_and(|(root, _)| root != marker.root);
        if let Some((root, name)) = selected {
            if marker.manifest != name {
                return Ok(None);
            }
            marker.root = root.to_owned();
        }
        marker.check(directory, &path)?;
        if selected.is_some() {
            let manifest = marker.root.join(&marker.manifest);
            if fs::symlink_metadata(&manifest).is_ok_and(|m| m.is_file())
                && let Ok(project) = read_manifest(&manifest)
                && project.id != marker.project
            {
                return Ok(None);
            }
        }
        let mut result = Self::find_revision(path, file, &marker)?;
        if moved && let Some(recovered) = &mut result {
            // Publish the new path only after the directory, project identity
            // and candidate have passed validation, while holding both locks.
            update_marker(
                &recovered.session.path,
                &marker,
                &mut recovered.session.lease,
            )?;
        }
        Ok(result)
    }

    fn find_revision(path: PathBuf, file: File, marker: &Marker) -> Result<Option<Recovered>> {
        let manifest = marker.root.join(&marker.manifest);
        let location = Location {
            root: marker.root.clone(),
            identity: FolderIdentity(marker.device, marker.inode),
            manifest: manifest.clone(),
            project_id: marker.project,
            protected: false,
            publication: Arc::default(),
        };
        let session = Self {
            path,
            lease: file,
            history_unavailable: false,
            location: location.clone(),
            save_as: marker.scratch,
        };
        let files = ProjectFiles {
            location: Some(location),
            ..Default::default()
        };
        let mut fallback = false;
        let mut protect = false;
        let manual = match fs::symlink_metadata(&manifest) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
            Ok(meta) if !meta.is_file() => return Err(StorageError::UnsafePath(manifest)),
            Ok(meta) => {
                match read_manifest(&manifest).and_then(|p| Ok((p, read_order(&manifest)?))) {
                    Ok((p, _)) if p.id != marker.project => {
                        return Err(StorageError::Invalid(
                            "The folder now belongs to another project",
                        ));
                    }
                    Ok((p, order)) if check_paths(&p, &marker.root).is_ok() => {
                        let time = if order.saved_at_ms != 0 {
                            order.saved_at_ms
                        } else {
                            meta.modified()?
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64
                        };
                        Some((order.save_sequence, time, manifest.clone(), false))
                    }
                    Ok(_) | Err(_) => {
                        fallback = true;
                        protect = true;
                        None
                    }
                }
            }
        };
        let has_manual = manual.is_some();
        let selected = |order: u64, time: u64| {
            marker
                .opened
                .is_some_and(|s| s.save_sequence == order && s.saved_at_ms == time)
        };
        let mut candidates = Vec::new();
        if let Some(item) = manual {
            candidates.push(item);
        }
        match files.autosaves(marker.project) {
            Ok(backups) => candidates.extend(
                backups
                    .into_iter()
                    .filter(|s| {
                        if selected(s.sequence, s.timestamp_ms) {
                            return read_order(&s.path)
                                .map_or(true, |order| Some(order) == marker.opened);
                        }
                        s.sequence > marker.previous
                            && (marker.session.is_none()
                                || read_order(&s.path)
                                    .map_or(true, |order| order.recovery_session == marker.session))
                    })
                    .map(|s| (s.sequence, s.timestamp_ms, s.path, true)),
            ),
            Err(error) if candidates.is_empty() => return Err(error),
            Err(_) => fallback = true,
        }
        if candidates.is_empty() && !fallback {
            // The project was closed by a crash before its first publication.
            session.finish()?;
            return Ok(None);
        }
        candidates.sort_unstable_by_key(|(order, stamp, _, auto)| {
            // New saves first, then the exact revision deliberately opened,
            // then the older manual manifest as a fallback.
            (
                *order <= marker.previous,
                !(*auto && selected(*order, *stamp)),
                std::cmp::Reverse(*order),
                *auto,
            )
        });
        let mut repair = None;
        let mut valid = None;
        for (sequence, timestamp, candidate, auto) in candidates {
            let parsed = (|| -> Result<_> {
                let project = read_manifest(&candidate)?;
                let saved = read_order(&candidate)?;
                if project.id != marker.project
                    || saved.save_sequence != sequence
                    || (auto && saved.saved_at_ms != timestamp)
                {
                    return Err(StorageError::Invalid(
                        "The snapshot does not match the recorded project and save order",
                    ));
                }
                let loaded = ProjectFiles::from_manifest(
                    project,
                    marker.root.clone(),
                    manifest.clone(),
                    has_manual,
                    sequence.max(marker.previous),
                    protect,
                )?;
                if let Some(loc) = &loaded.0.location {
                    let mut publication = loc.publication.lock().expect("file worker");
                    if auto {
                        publication.opened = Some(candidate.clone());
                    }
                }
                Ok((loaded, timestamp, auto, fallback))
            })();
            let Ok(item) = parsed else {
                fallback = true;
                continue;
            };
            let ((files, project), ..) = &item;
            if files
                .check(project)
                .issues
                .iter()
                .any(|issue| issue.asset.is_some())
            {
                // A missing external plugin remains actionable in the normal
                // report. Prefer a complete project over a damaged asset copy.
                repair.get_or_insert(item);
                fallback = true;
                continue;
            }
            valid = Some(item);
            break;
        }
        let Some(((files, project), timestamp_ms, autosave, fallback)) = valid.or(repair) else {
            return Err(StorageError::Invalid(
                "No complete project revision is available. Inspect the project and its Autosave folder.",
            ));
        };
        let mut session = session;
        session.location = files.location.clone().expect("recovered project");
        session.register_history(marker);
        session.save_as |= protect;
        Ok(Some(Recovered {
            session,
            files,
            project,
            timestamp_ms,
            autosave,
            fallback,
        }))
    }
}
