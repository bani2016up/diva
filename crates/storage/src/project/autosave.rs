//! Immutable, project-relative copies. The manual manifest remains under explicit Save.
use super::*;

const DIRECTORY: &str = "Autosave";
const SUFFIX: &str = ".diva.json";

pub(super) fn reserved_manifest(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes()
        .to_ascii_lowercase()
        .ends_with(SUFFIX.as_bytes())
}

/// The sequence orders successful publications even if the wall clock moves backwards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Autosave {
    pub path: PathBuf,
    pub sequence: u64,
    pub timestamp_ms: u64,
}

impl Autosave {
    // A filename alone is never evidence of a published revision. Recovery
    // still needs to see unreadable candidates so it can report a fallback.
    fn validated(&self, id: Id) -> std::io::Result<Option<(Project, &Path)>> {
        // A readable malformed document is not a snapshot. A temporarily
        // unreadable file might be newer than every other publication.
        fn checked<T>(value: Result<T>) -> std::io::Result<Option<T>> {
            match value {
                Ok(v) => Ok(Some(v)),
                Err(StorageError::Io(e)) => Err(e),
                Err(StorageError::Json(e)) if e.is_io() => Err(e.into()),
                Err(_) => Ok(None),
            }
        }
        let root = self
            .path
            .parent()
            .and_then(Path::parent)
            .expect("snapshot path");
        let Some(order) = checked(read_order(&self.path))? else {
            return Ok(None);
        };
        if order.save_sequence != self.sequence || order.saved_at_ms != self.timestamp_ms {
            return Ok(None);
        }
        let Some(p) = checked(read_manifest(&self.path))? else {
            return Ok(None);
        };
        Ok((p.id == id && checked(check_paths(&p, root))?.is_some()).then_some((p, root)))
    }

    pub(super) fn latest(candidates: &[Self], id: Id) -> std::io::Result<Option<&Self>> {
        for candidate in candidates {
            if candidate.validated(id)?.is_some() {
                return Ok(Some(candidate));
            }
        }
        Ok(None)
    }

    fn parse(path: &Path, id: Id) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let fields = name
            .strip_prefix(&format!("Diva-{id}-"))?
            .strip_suffix(SUFFIX)?;
        let (order, stamp) = fields.split_once('-')?;
        if order.len() != 20
            || stamp.len() != 20
            || !order
                .bytes()
                .chain(stamp.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some(Self {
            path: path.to_owned(),
            sequence: order.parse().ok()?,
            timestamp_ms: stamp.parse().ok()?,
        })
    }
}

pub(super) struct OpenLocation {
    pub root: PathBuf,
    pub manifest: PathBuf,
    pub manual_order: Option<u64>,
    pub protected: bool,
}

// Opening an autosave resolves Assets/ from the parent project. Explicit Save targets
// project.diva.json only if it belongs to the same song. Never overwrite a backup.
pub(super) fn open_location(path: PathBuf, id: Id, order: SaveOrder) -> Result<OpenLocation> {
    let parent = path.parent().expect("manifest has a parent");
    // A case-insensitive volume returns the original spelling on canonicalization.
    // A snapshot must never become its own manual Save destination.
    if !parent
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(DIRECTORY))
        || !path.file_name().is_some_and(|n| {
            reserved_manifest(n)
                && n.as_encoded_bytes()
                    .get(..5)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"Diva-"))
        })
    {
        return Ok(OpenLocation {
            root: parent.to_owned(),
            manifest: path,
            manual_order: Some(order.save_sequence),
            protected: false,
        });
    }
    let snapshot = Autosave::parse(&path, id).ok_or(StorageError::Invalid(
        "This autosave belongs to another project",
    ))?;
    if snapshot.sequence != order.save_sequence || snapshot.timestamp_ms != order.saved_at_ms {
        return Err(StorageError::Invalid(
            "The autosave filename and saved order disagree. Open another copy.",
        ));
    }
    let root = parent
        .parent()
        .ok_or_else(|| StorageError::UnsafePath(path.clone()))?;
    let manifest = root.join(MANIFEST);
    // A broken sibling manifest must not prevent opening a healthy copy.
    // The caller protects that file and offers Save As instead of replacing it.
    let manual = matching_order(&manifest, id);
    Ok(OpenLocation {
        root: root.to_owned(),
        manifest,
        protected: manual.is_err(),
        manual_order: manual.unwrap_or(None),
    })
}

fn broken_document(error: &StorageError, manifest: &Path) -> bool {
    matches!(
        error,
        StorageError::Json(_) | StorageError::Domain(_) | StorageError::Definition(_)
    ) || matches!(error, StorageError::UnsafePath(path) if path != manifest)
}

pub(super) fn matching_order(path: &Path, id: Id) -> Result<Option<u64>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => Err(StorageError::UnsafePath(path.into())),
        Ok(_) => {
            let project = read_manifest(path)?;
            if project.id != id {
                return Err(StorageError::Invalid(
                    "The folder now contains a different project",
                ));
            }
            check_paths(
                &project,
                path.parent()
                    .ok_or_else(|| StorageError::UnsafePath(path.into()))?,
            )?;
            Ok(Some(read_order(path)?.save_sequence))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

// Both publication and stand-alone retention modify the snapshot history.
fn check_destination(loc: &Location) -> Result<Option<u64>> {
    loc.check_identity()?;
    match matching_order(&loc.manifest, loc.project_id) {
        Err(error) if loc.protected && broken_document(&error, &loc.manifest) => {
            // Validate ownership separately when an edit or newer schema
            // prevents the regular document decoder from reading the song.
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Identity {
                id: Id,
                schema_version: u32,
            }
            let bytes = fs::read(&loc.manifest)?;
            match serde_json::from_slice::<Identity>(&bytes) {
                Ok(doc) if doc.id == loc.project_id && doc.schema_version == 1 => Ok(None),
                Err(e) if e.is_syntax() || e.is_eof() => Ok(None),
                _ => Err(StorageError::Invalid(
                    "The manual file belongs to a different project or version. Use Save As.",
                )),
            }
        }
        result => result,
    }
}

fn directory(root: &Path, create: bool) -> Result<Option<PathBuf>> {
    if root.canonicalize()? != root {
        return Err(StorageError::UnsafePath(root.into()));
    }
    let path = root.join(DIRECTORY);
    if create
        && let Err(e) = fs::create_dir(&path)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(e.into());
    }
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() => Ok(Some(path)),
        Ok(_) => Err(StorageError::UnsafePath(path)),
        Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

// A cleanup pass can span many large banks. Recheck the filesystem objects
// it relied on after cancellable work, including in-place manifest edits.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl Stamp {
    fn read(path: &Path) -> std::io::Result<Self> {
        let m = fs::symlink_metadata(path)?;
        Ok(Self {
            len: m.len(),
            modified: m.modified()?,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (m.dev(), m.ino(), m.ctime(), m.ctime_nsec())
            },
        })
    }

    fn recheck(self, path: &Path) -> std::io::Result<()> {
        if Self::read(path)? != self {
            return Err(std::io::Error::other(
                "The autosave files changed during verification",
            ));
        }
        Ok(())
    }
}

// A file checksum alone does not prove that the manifest lists every
// dependency reachable from an SFZ definition. Reuse a bank check only for
// the same declaration and its entire membership within this pass.
#[derive(Default)]
struct VerifiedAssets {
    files: HashMap<String, (Asset, PathBuf, Stamp)>,
    banks: HashMap<Id, (diva_domain::Patch, Vec<Asset>)>,
}

impl VerifiedAssets {
    fn recheck(&self, root: &Path) -> std::io::Result<()> {
        for (asset, path, stamp) in self.files.values() {
            if root.join(&asset.path).canonicalize()? != *path {
                return Err(std::io::Error::other("The asset destination changed"));
            }
            stamp.recheck(path)?;
        }
        Ok(())
    }

    fn check(
        &mut self,
        project: &Project,
        root: &Path,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<()> {
        for asset in &project.assets {
            if cancelled() {
                return Err(StorageError::Cancelled);
            }
            if self.files.get(&asset.path).map(|v| &v.0) != Some(asset) {
                let path = safe_path(root, &asset.path)?.canonicalize()?;
                let stamp = Stamp::read(&path)?;
                verify(asset, &path)?;
                stamp.recheck(&path)?;
                self.files
                    .insert(asset.path.clone(), (asset.clone(), path, stamp));
            }
        }
        let mut seen = HashSet::new();
        for patch in project.nodes.iter().filter_map(|node| node.patch.as_ref()) {
            if !seen.insert(patch.id) {
                continue;
            }
            if cancelled() {
                return Err(StorageError::Cancelled);
            }
            let members = || {
                project
                    .assets
                    .iter()
                    .filter(|a| a.patches.contains(&patch.id))
            };
            if let Some((prior, assets)) = self.banks.get(&patch.id)
                && prior == patch
                && assets.iter().eq(members())
            {
                continue;
            }
            verify_bank(project, patch, root)?;
            self.banks
                .insert(patch.id, (patch.clone(), members().cloned().collect()));
        }
        Ok(())
    }
}

// Retry a previous incomplete rotation even when this interval has no
// new content. Never count unrelated, unreadable or partial snapshots.
fn remove_snapshot(loc: &Location, path: &Path) -> std::io::Result<()> {
    // Cleanup can outlive a folder swap while the worker checks large assets.
    check_destination(loc).map_err(std::io::Error::other)?;
    let dir = directory(&loc.root, false).map_err(std::io::Error::other)?;
    if dir.as_deref() != path.parent() {
        return Err(std::io::Error::other(
            "The snapshot folder changed during cleanup",
        ));
    }
    fs::remove_file(path)
}

fn rotate(
    older: Vec<Autosave>,
    id: Id,
    keep: usize,
    mut cancelled: impl FnMut() -> bool,
    mut remove: impl FnMut(&Path) -> std::io::Result<()>,
) -> Result<()> {
    if older.len() <= keep {
        return Ok(());
    }
    // Check each immutable recording only once across all retained
    // versions in this pass. A missing take cannot displace a usable one.
    let mut verified = VerifiedAssets::default();
    let mut retained = Vec::new();
    let dir = older[0]
        .path
        .parent()
        .expect("autosave directory")
        .to_owned();
    let mut folder = Stamp::read(&dir).map_err(StorageError::Retention)?;
    let interrupted = || StorageError::Retention(std::io::ErrorKind::Interrupted.into());
    for previous in older {
        if cancelled() {
            return Err(interrupted());
        }
        let stamp = Stamp::read(&previous.path).map_err(StorageError::Retention)?;
        let Some((project, root)) = previous.validated(id).map_err(StorageError::Retention)? else {
            continue;
        };
        match verified.check(&project, root, &mut cancelled) {
            Ok(()) => (),
            Err(StorageError::Cancelled) => return Err(interrupted()),
            Err(
                StorageError::Io(error)
                | StorageError::Definition(diva_sfz::SfzError::Read { source: error, .. }),
            ) if !matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
            ) =>
            {
                return Err(StorageError::Retention(error));
            }
            Err(_) => continue,
        }
        if retained.len() < keep {
            retained.push((previous.path, stamp));
            continue;
        }
        if cancelled() {
            return Err(interrupted());
        }
        verified.recheck(root).map_err(StorageError::Retention)?;
        for (path, checked) in &retained {
            checked.recheck(path).map_err(StorageError::Retention)?;
        }
        folder.recheck(&dir).map_err(StorageError::Retention)?;
        stamp
            .recheck(&previous.path)
            .map_err(StorageError::Retention)?;
        remove(&previous.path).map_err(StorageError::Retention)?;
        folder = Stamp::read(&dir).map_err(StorageError::Retention)?;
    }
    Ok(())
}

impl ProjectFiles {
    /// Newest first. Ignore unrelated files, symlinks and unpublished temporary files.
    pub fn autosaves(&self, id: Id) -> Result<Vec<Autosave>> {
        let Some(root) = self.root() else {
            return Ok(Vec::new());
        };
        let Some(dir) = directory(root, false)? else {
            return Ok(Vec::new());
        };
        let mut result = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Some(s) = Autosave::parse(&entry.path(), id)
            {
                result.push(s);
            }
        }
        result.sort_unstable_by_key(|s| std::cmp::Reverse((s.sequence, s.timestamp_ms)));
        Ok(result)
    }

    /// A failed rotation is independent of edits. An Undo to the clean
    /// manual revision must never publish another automatic copy.
    pub fn retry_retention(&self, keep: usize) -> Result<()> {
        self.retry_retention_cancellable(keep, || false)
    }

    pub fn retry_retention_cancellable(
        &self,
        keep: usize,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<()> {
        if keep == 0 {
            return Err(StorageError::Invalid("Keep at least one autosave"));
        }
        let Some(loc) = self.location.as_ref() else {
            return Ok(());
        };
        let _publication = loc.publication.lock().expect("file worker");
        if cancelled() {
            return Err(StorageError::Cancelled);
        }
        check_destination(loc)?;
        rotate(
            self.autosaves(loc.project_id)?,
            loc.project_id,
            keep,
            cancelled,
            |path| remove_snapshot(loc, path),
        )
    }

    /// Returns None when the newest snapshot already contains these edits.
    pub fn autosave(
        &self,
        project: &Project,
        keep: usize,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Option<Autosave>> {
        self.autosave_with(project, keep, cancelled, write_manifest)
    }

    fn autosave_with(
        &self,
        project: &Project,
        keep: usize,
        mut cancelled: impl FnMut() -> bool,
        write: impl FnOnce(&mut File, &Project, SaveOrder) -> Result<()>,
    ) -> Result<Option<Autosave>> {
        if keep == 0 {
            return Err(StorageError::Invalid("Keep at least one autosave"));
        }
        let loc = self
            .location
            .as_ref()
            .ok_or(StorageError::Invalid("Choose a project folder first"))?;
        if loc.project_id != project.id {
            return Err(StorageError::Invalid("Cannot autosave another song here"));
        }
        if cancelled() {
            return Err(StorageError::Cancelled);
        }
        project.validate()?;
        check_paths(project, &loc.root)?;
        let mut publication = loc.publication.lock().expect("file worker");
        let manual = check_destination(loc)?;
        let mut older = self.autosaves(project.id)?;
        let recent = Autosave::latest(&older, project.id)?;
        let last_auto = recent.map_or(0, |s| s.sequence);
        // A retained history can disappear and reappear while the document is open.
        // A matching edit from another session must still be committed by this session.
        let foreign = if let (Some(active), Some(snapshot)) = (publication.recovery_session, recent)
        {
            read_order(&snapshot.path)?.recovery_session != Some(active)
        } else {
            false
        };
        let latest = if foreign
            || (publication.previous > 0
                && publication.previous >= last_auto.max(manual.unwrap_or(0)))
        {
            publication
                .opened
                .as_ref()
                .or_else(|| manual.map(|_| &loc.manifest))
        } else if manual.is_some_and(|n| n >= last_auto) {
            Some(&loc.manifest)
        } else {
            recent.map(|s| &s.path)
        };
        if publication.opened_content.as_deref() == Some(project)
            || latest.is_some_and(|path| read_manifest(path).is_ok_and(|copy| copy == *project))
        {
            VerifiedAssets::default().check(project, &loc.root, &mut cancelled)?;
            // A skipped write must not evict the historical document in the
            // editor. An explicit Keep change has its own cleanup request.
            if publication.opened.is_none() || publication.opened_content.is_none() {
                rotate(older, project.id, keep, cancelled, |path| {
                    remove_snapshot(loc, path)
                })?;
            }
            return Ok(None);
        }
        let mut order = SaveOrder::next(
            last_auto
                .max(manual.unwrap_or(0))
                .max(publication.last_order)
                .max(publication.previous),
        )?;
        order.recovery_session = publication.recovery_session;
        let sequence = order.save_sequence;
        if sequence & SaveOrder::AUTOMATIC_MASK == 0 {
            return Err(StorageError::Invalid(
                "Save the project to start a new snapshot range",
            ));
        }
        let timestamp_ms = order.saved_at_ms;
        let dir = directory(&loc.root, true)?.expect("created directory");
        self.install_assets(project, &publication, &loc.root, &mut cancelled)?;
        let mut checked = VerifiedAssets::default();
        checked.check(project, &loc.root, &mut cancelled)?;
        let temp = stage_manifest(&dir, project, order, write)?;
        let folder = Stamp::read(&dir)?;
        let staged = Stamp::read(temp.path())?;
        if cancelled() {
            return Err(StorageError::Cancelled);
        }
        let path = dir.join(format!(
            "Diva-{}-{sequence:020}-{timestamp_ms:020}{SUFFIX}",
            project.id
        ));
        if manual != check_destination(loc)? || directory(&loc.root, false)?.as_ref() != Some(&dir)
        {
            return Err(StorageError::Invalid(
                "The project changed during autosave. Retry or use Save As.",
            ));
        }
        checked.recheck(&loc.root)?;
        folder.recheck(&dir)?;
        staged.recheck(temp.path())?;
        temp.persist_noclobber(&path)?;
        publication.opened_content = None;
        publication.last_order = sequence;
        publication
            .installed
            .extend(project.assets.iter().map(|a| (a.id, a.clone())));
        // Rotate only complete snapshots of this project. Assets stay available for
        // earlier revisions, references held in Undo, and the manual manifest.
        let published = Autosave {
            path,
            sequence,
            timestamp_ms,
        };
        older.insert(0, published.clone());
        rotate(older, project.id, keep, cancelled, |path| {
            remove_snapshot(loc, path)
        })?;
        Ok(Some(published))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn autosave_reports_an_incomplete_rotation_separately_and_retries_the_same_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
        let original = files.autosave(&p, 2, || false).unwrap().unwrap();
        p.name = "New".into();
        let current = files.autosave(&p, 2, || false).unwrap().unwrap();
        let result = rotate(
            files.autosaves(p.id).unwrap(),
            p.id,
            1,
            || false,
            |path| {
                assert_eq!(path, original.path);
                Err(std::io::ErrorKind::PermissionDenied.into())
            },
        );
        assert!(matches!(result, Err(StorageError::Retention(_))));
        assert_eq!(files.autosaves(p.id).unwrap().len(), 2);
        assert!(files.autosave(&p, 1, || false).unwrap().is_none());
        assert_eq!(files.autosaves(p.id).unwrap(), vec![current]);
    }
    #[test]
    fn autosave_storage_full_after_a_partial_write_keeps_the_old_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let (files, mut p) = ProjectFiles::create(dir.path(), "Song").unwrap();
        files.save(&p).unwrap();
        p.name = "One".into();
        let first = files.autosave(&p, 1, || false).unwrap().unwrap();
        p.name = "Two".into();
        let error = files
            .autosave_with(
                &p,
                1,
                || false,
                |temp, _, _| {
                    temp.write_all(b"{")?;
                    Err(std::io::Error::from(std::io::ErrorKind::StorageFull).into())
                },
            )
            .unwrap_err();
        assert!(matches!(error,StorageError::Io(e) if e.kind()==std::io::ErrorKind::StorageFull));
        assert_eq!(files.autosaves(p.id).unwrap(), vec![first.clone()]);
        assert_eq!(
            fs::read_dir(first.path.parent().unwrap()).unwrap().count(),
            1
        );
        assert_eq!(ProjectFiles::open(&first.path).unwrap().1.name, "One");
        assert_eq!(
            ProjectFiles::open(files.root().unwrap()).unwrap().1.name,
            "Song"
        );
    }
}
