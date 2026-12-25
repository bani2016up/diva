use crate::assets::{check_paths, copy_verified, safe_path, verify, verify_bank};
use crate::{Result, StorageError};
use diva_domain::{Asset, AssetKind, Id, Project};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::{NamedTempFile, TempDir};

mod autosave;
mod recovery;
pub use autosave::Autosave;
pub use recovery::{Recovered, Recovery};

pub const MANIFEST: &str = "project.diva.json";

/// Clones used by a worker keep all staged assets alive, including resources retained for Undo.
#[derive(Default, Debug, Clone)]
pub struct ProjectFiles {
    location: Option<Location>,
    pub(crate) vst_scan: Arc<diva_vst3::Scan>,
    pub(crate) sources: HashMap<Id, Source>,
    // Pin import/open identity even for staged and Undo-only recordings outside the publication.
    pub(crate) recordings: HashMap<Id, Arc<Asset>>,
}

#[derive(Clone, Debug)]
pub(crate) enum Source {
    Collected(Arc<TempDir>),
    Previous(PathBuf),
    History(Arc<TempDir>),
}

impl Source {
    pub fn path(&self) -> &Path {
        match self {
            Self::Collected(directory) | Self::History(directory) => directory.path(),
            Self::Previous(path) => path,
        }
    }

    fn copy_to(&self, asset: &Asset, root: &Path) -> Result<()> {
        let from = safe_path(self.path(), &asset.path)?;
        let to = safe_path(root, &asset.path)?;
        if !matches!(self, Source::Collected(_))
            && (!from.try_exists()?
                || matches!(verify(asset, &from), Err(StorageError::Asset(_, _))))
        {
            // Previously saved dependencies remain repairable even when a file is missing.
            return Ok(());
        }
        copy_verified(asset, &from, &to, false).map(|_| ())
    }
}

#[derive(Clone, Debug)]
struct Location {
    root: PathBuf,
    identity: FolderIdentity,
    manifest: PathBuf,
    project_id: Id,
    protected: bool,
    publication: Arc<Mutex<Publication>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FolderIdentity(u64, u64);

impl FolderIdentity {
    fn read(path: &Path) -> Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_dir() {
            return Err(StorageError::UnsafePath(path.into()));
        }
        Ok(Self(meta.dev(), meta.ino()))
    }
}

impl Location {
    fn check_identity(&self) -> Result<()> {
        if FolderIdentity::read(&self.root)? != self.identity {
            return Err(StorageError::Invalid(
                "The project folder moved or was replaced. Reconnect it or use Save As.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Publication {
    // Never fall back to a temporary copy when the musician has lost a saved asset.
    installed: HashMap<Id, Asset>,
    exists: bool,
    last_order: u64,
    previous: u64,
    recovery_session: Option<Id>,
    opened: Option<PathBuf>,
    // Either an opened manual file or a snapshot can be older than another copy.
    opened_content: Option<Arc<Project>>,
}

fn destination(parent: &Path, name: &str, project_id: Id) -> Result<Location> {
    if name.trim().is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', ':', '\0'])
    {
        return Err(StorageError::Invalid("Enter a single project folder name"));
    }
    let root = parent.canonicalize()?.join(name);
    match fs::create_dir(&root) {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(&root)?.is_dir() || fs::read_dir(&root)?.next().is_some() {
                return Err(StorageError::Invalid(
                    "Choose a new or empty project folder",
                ));
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(Location {
        identity: FolderIdentity::read(&root)?,
        manifest: root.join(MANIFEST),
        root,
        project_id,
        protected: false,
        publication: Arc::default(),
    })
}

fn read_manifest(path: &Path) -> Result<Project> {
    let project: Project = serde_json::from_reader(BufReader::new(File::open(path)?))?;
    project.validate()?;
    Ok(project)
}

impl ProjectFiles {
    /// An explicit local scan is independent of every portable project file.
    pub fn set_vst_scan(&mut self, scan: Arc<diva_vst3::Scan>) {
        self.vst_scan = scan;
    }

    pub fn vst_scan(&self) -> &Arc<diva_vst3::Scan> {
        &self.vst_scan
    }

    pub fn scratch() -> Self {
        Self::default()
    }

    pub fn create(parent: &Path, name: &str) -> Result<(Self, Project)> {
        let project = Project::new(name);
        let files = Self {
            location: Some(destination(parent, name, project.id)?),
            ..Self::default()
        };
        Ok((files, project))
    }

    /// Compare against the document as presented in the editor, including initial layout rounding.
    pub fn align_opened_content(&self, project: Arc<Project>) {
        if let Some(loc) = &self.location
            && loc.project_id == project.id
        {
            let mut publication = loc.publication.lock().expect("file worker");
            if publication.opened_content.is_some() {
                publication.opened_content = Some(project);
            }
        }
    }

    pub fn opened_snapshot(&self) -> bool {
        self.location.as_ref().is_some_and(|location| {
            location
                .publication
                .lock()
                .expect("file worker")
                .opened
                .is_some()
        })
    }

    pub fn needs_save_as(&self) -> bool {
        self.location.as_ref().is_none_or(|loc| loc.protected)
    }

    pub fn root(&self) -> Option<&Path> {
        self.location
            .as_ref()
            .map(|location| location.root.as_path())
    }

    /// Scratch projects provide a filename to the native picker. Saved projects also have a
    /// project-local Exports folder, created lazily after render preflight.
    pub fn suggested_wav(&self, project: &Project) -> PathBuf {
        let safe = project.name.trim().replace(['/', '\\', ':', '\0'], "-");
        let stem: String = safe.trim_matches([' ', '.']).chars().take(60).collect();
        let stem = if stem.is_empty() { "Untitled" } else { &stem };
        let folder = self
            .root()
            .map(|root| root.join("Exports"))
            .unwrap_or_default();
        folder.join(format!("{stem}.wav"))
    }

    pub(crate) fn export_parent(&self, parent: &Path, create: bool) -> Result<PathBuf> {
        let Some(root) = self.root().filter(|root| root.join("Exports") == parent) else {
            return Ok(parent.canonicalize()?);
        };
        if root.canonicalize()? != root {
            return Err(StorageError::UnsafePath(root.into()));
        }
        match fs::symlink_metadata(parent) {
            Ok(meta) if !meta.is_dir() => return Err(StorageError::UnsafePath(parent.into())),
            Ok(_) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if create {
                    fs::create_dir(parent)?;
                }
            }
            Err(error) => return Err(error.into()),
        }
        Ok(parent.into())
    }

    pub(crate) fn export_path(&self, target: &Path, replace: bool) -> Result<PathBuf> {
        let name = target
            .file_name()
            .ok_or(StorageError::Invalid("Choose a WAV filename"))?;
        let parent = target
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent = self.export_parent(parent, false)?;
        let destination = parent.join(name);
        let under_assets = |root: &Path| {
            destination
                .strip_prefix(root)
                .ok()
                .and_then(|path| path.iter().next())
                .is_some_and(|part| part.eq_ignore_ascii_case("Assets"))
        };
        if autosave::reserved_manifest(name)
            || self.location.as_ref().is_some_and(|location| {
                destination
                    .as_os_str()
                    .eq_ignore_ascii_case(location.manifest.as_os_str())
                    || under_assets(&location.root)
            })
            || self
                .sources
                .values()
                .any(|source| under_assets(source.path()))
        {
            return Err(StorageError::Invalid(
                "Choose a destination outside project manifests, autosaves and Assets",
            ));
        }
        if destination.try_exists()? {
            if !fs::symlink_metadata(&destination)?.is_file() {
                return Err(StorageError::UnsafePath(destination));
            }
            if !replace {
                return Err(StorageError::NeedsReplacement);
            }
        }
        Ok(destination)
    }

    pub fn open(path: &Path) -> Result<(Self, Project)> {
        let manifest = if path.is_dir() {
            path.join(MANIFEST)
        } else {
            path.to_owned()
        };
        if !fs::symlink_metadata(&manifest)?.is_file() {
            return Err(StorageError::UnsafePath(manifest));
        }
        let manifest = manifest.canonicalize()?;
        let project = read_manifest(&manifest)?;
        let selected = manifest.clone();
        let order = read_order(&manifest)?;
        let selected_order = order.save_sequence;
        let autosave::OpenLocation {
            root,
            manifest,
            manual_order,
            protected,
        } = autosave::open_location(manifest, project.id, order)?;
        let backup = (selected != manifest).then_some(selected);
        let (files, project) = Self::from_manifest(
            project,
            root,
            manifest,
            manual_order.is_some(),
            selected_order.max(manual_order.unwrap_or(0)),
            protected,
        )?;
        if let Some(loc) = &files.location {
            loc.publication.lock().expect("file worker").opened = backup;
        }
        Ok((files, project))
    }

    fn from_manifest(
        project: Project,
        root: PathBuf,
        manifest: PathBuf,
        exists: bool,
        last_order: u64,
        protected: bool,
    ) -> Result<(Self, Project)> {
        check_paths(&project, &root)?;
        let publication = Publication {
            installed: project.assets.iter().map(|a| (a.id, a.clone())).collect(),
            exists,
            opened_content: Some(Arc::new(project.clone())),
            opened: None,
            last_order,
            previous: 0,
            recovery_session: None,
        };
        let files = Self {
            location: Some(Location {
                identity: FolderIdentity::read(&root)?,
                root,
                manifest,
                project_id: project.id,
                protected,
                publication: Arc::new(Mutex::new(publication)),
            }),
            recordings: project
                .assets
                .iter()
                .filter(|asset| asset.kind == AssetKind::Recording)
                .map(|asset| (asset.id, Arc::new(asset.clone())))
                .collect(),
            ..Self::default()
        };
        Ok((files, project))
    }

    fn check_recording_identity(&self, asset: &Asset) -> Result<()> {
        let expected = self.recordings.get(&asset.id).map(Arc::as_ref);
        if expected != (asset.kind == AssetKind::Recording).then_some(asset) {
            return Err(StorageError::Invalid("A recording cannot change in place"));
        }
        Ok(())
    }

    pub(crate) fn asset_root(&self, asset: &Asset) -> Result<&Path> {
        self.check_recording_identity(asset)?;
        if let Some(location) = &self.location
            && location
                .publication
                .lock()
                .expect("file worker")
                .installed
                .contains_key(&asset.id)
        {
            return Ok(&location.root);
        }
        self.sources
            .get(&asset.id)
            .map(Source::path)
            .ok_or(StorageError::Invalid(
                "Asset was not collected by this project",
            ))
    }

    pub fn save_as(&mut self, project: &Project, parent: &Path, name: &str) -> Result<()> {
        self.save_as_cancellable(project, parent, name, || false)
    }

    pub fn save_as_cancellable(
        &mut self,
        project: &Project,
        parent: &Path,
        name: &str,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<()> {
        project.validate()?;
        let location = destination(parent, name, project.id)?;
        // A cancelled first save must leave the chosen folder empty so it can be used again.
        let staging = tempfile::tempdir_in(&location.root)?;
        let mut next = Self {
            location: Some(location),
            sources: self.sources.clone(),
            recordings: self.recordings.clone(),
            vst_scan: Arc::clone(&self.vst_scan),
        };
        let active: HashSet<_> = project.assets.iter().map(|a| a.id).collect();
        if let Some(previous) = &self.location {
            let publication = previous.publication.lock().expect("file worker");
            let source = Source::Previous(previous.root.clone());
            let mut hidden = None;
            for (&id, asset) in &publication.installed {
                if active.contains(&id) {
                    next.sources.insert(id, source.clone());
                    continue;
                }
                // A later Undo or Locate must never depend on or write back into the old project.
                if cancelled() {
                    return Err(StorageError::Cancelled);
                }
                if hidden.is_none() {
                    let parent = std::env::temp_dir().canonicalize()?;
                    hidden = Some(Arc::new(tempfile::tempdir_in(parent)?));
                }
                let directory = hidden.as_ref().unwrap();
                source.copy_to(asset, directory.path())?;
                next.sources
                    .insert(id, Source::History(Arc::clone(directory)));
            }
        }
        next.publish(project, Some(staging.path()), cancelled)?;
        next.sources.retain(|id, _| !active.contains(id));
        *self = next;
        Ok(())
    }

    pub fn save(&self, project: &Project) -> Result<()> {
        self.save_cancellable(project, || false)
    }

    /// Publish immutable asset copies before the manifest. Earlier revisions remain readable
    /// if a worker fails or is cancelled after preparing only some of the new files.
    pub fn save_cancellable(
        &self,
        project: &Project,
        cancelled: impl FnMut() -> bool,
    ) -> Result<()> {
        self.publish(project, None, cancelled)
    }

    fn install_assets(
        &self,
        project: &Project,
        publication: &Publication,
        asset_root: &Path,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<()> {
        let mut new_patches = HashSet::new();
        for asset in &project.assets {
            if cancelled() {
                return Err(StorageError::Cancelled);
            }
            self.check_recording_identity(asset)?;
            if publication.installed.contains_key(&asset.id) {
                continue;
            }
            let source = self.sources.get(&asset.id).ok_or(StorageError::Invalid(
                "Asset was not collected by this project",
            ))?;
            source.copy_to(asset, asset_root)?;
            if matches!(source, Source::Collected(_)) {
                new_patches.extend(asset.patches.iter().copied());
            }
        }
        for node in &project.nodes {
            if let Some(patch) = &node.patch
                && new_patches.remove(&patch.id)
            {
                verify_bank(project, patch, asset_root)?;
            }
        }
        Ok(())
    }

    fn publish(
        &self,
        project: &Project,
        staging: Option<&Path>,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<()> {
        let location = self
            .location
            .as_ref()
            .ok_or(StorageError::Invalid("Choose a project folder first"))?;
        if location.protected {
            return Err(StorageError::Invalid(
                "Cannot safely replace the manual file. Use Save As to preserve it.",
            ));
        }
        project.validate()?;
        check_paths(project, &location.root)?;
        let asset_root = staging.unwrap_or(&location.root);
        let mut publication = location.publication.lock().expect("file worker");
        // A recovered copy can outlive a folder replacement. Check before
        // installing files and again just before replacing the manual manifest.
        let verify_owner = || {
            location.check_identity()?;
            if !matches!(autosave::matching_order(&location.manifest, project.id),
                    Ok(order) if order.is_some() == publication.exists)
            {
                return Err(StorageError::Invalid(
                    "The manual file changed or is unavailable. Use Save As to preserve it.",
                ));
            }
            Ok(())
        };
        verify_owner()?;
        self.install_assets(project, &publication, asset_root, &mut cancelled)?;
        // A blocked Autosave directory must never prevent an explicit manual Save.
        // A manual save starts a new range even when the previous automatic
        // copies are temporarily unavailable. The clock may have moved back.
        let backups = self
            .autosaves(project.id)
            .and_then(|list| Ok(Autosave::latest(&list, project.id)?.map_or(0, |s| s.sequence)));
        let previous = backups
            .as_ref()
            .copied()
            .unwrap_or(0)
            .max(publication.last_order)
            .max(publication.previous);
        let order = if previous == 0 && !publication.exists && backups.is_ok() {
            SaveOrder::next(0)?
        } else {
            SaveOrder::next(previous | SaveOrder::AUTOMATIC_MASK)?
        };
        let temporary = stage_manifest(&location.root, project, order, write_manifest)?;
        if cancelled() {
            return Err(StorageError::Cancelled);
        }
        if let Some(directory) = staging {
            let assets = directory.join("Assets");
            let target = location.root.join("Assets");
            if assets.try_exists()? {
                if target.try_exists()? {
                    return Err(StorageError::Invalid(
                        "The project folder is no longer empty",
                    ));
                }
                fs::rename(assets, target)?;
            }
        }
        verify_owner()?;
        if publication.exists {
            temporary.persist(&location.manifest)?;
        } else {
            temporary.persist_noclobber(&location.manifest)?;
        }
        publication.exists = true;
        publication.opened = None;
        publication.opened_content = None;
        publication.last_order = order.save_sequence;
        publication
            .installed
            .extend(project.assets.iter().map(|a| (a.id, a.clone())));
        Ok(())
    }
}

/// File metadata orders a manual save relative to autosaves. It never enters history,
/// project equality, the audio snapshot or the editable document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct SaveOrder {
    save_sequence: u64,
    saved_at_ms: u64,
    // Snapshot provenance is independent of the editable project and wall clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery_session: Option<Id>,
}

impl SaveOrder {
    // The high half orders manual saves. The low half orders edits between them.
    const AUTOMATIC_MASK: u64 = u32::MAX as u64;

    fn next(previous: u64) -> Result<Self> {
        Ok(Self {
            save_sequence: previous
                .checked_add(1)
                .ok_or(StorageError::Invalid("The save sequence is full"))?,
            recovery_session: None,
            saved_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        })
    }
}

fn read_order(path: &Path) -> Result<SaveOrder> {
    Ok(serde_json::from_reader(BufReader::new(File::open(path)?))?)
}

fn write_manifest(target: &mut File, project: &Project, order: SaveOrder) -> Result<()> {
    #[derive(Serialize)]
    struct Manifest<'a> {
        #[serde(flatten)]
        project: &'a Project,
        #[serde(flatten)]
        order: SaveOrder,
    }
    let mut writer = BufWriter::new(target);
    serde_json::to_writer_pretty(&mut writer, &Manifest { project, order })?;
    writer.flush()?;
    Ok(())
}

fn stage_manifest(
    directory: &Path,
    project: &Project,
    order: SaveOrder,
    write: impl FnOnce(&mut File, &Project, SaveOrder) -> Result<()>,
) -> Result<NamedTempFile> {
    let mut temporary = NamedTempFile::new_in(directory)?;
    write(temporary.as_file_mut(), project, order)?;
    temporary.as_file().sync_all()?;
    if &read_manifest(temporary.path())? != project || read_order(temporary.path())? != order {
        return Err(StorageError::Invalid(
            "The staged manifest did not match the saved revision",
        ));
    }
    Ok(temporary)
}
