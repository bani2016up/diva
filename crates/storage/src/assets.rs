use crate::project::Source;
use crate::{ProjectFiles, RecordingWaveform, Result, StorageError};
use diva_domain::{Asset, AssetKind, Id, Patch, Project, Requirement};
use diva_engine::{RecordingInfo, asset_digest};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::NamedTempFile;

#[derive(Clone, Debug)]
pub struct DependencyIssue {
    pub asset: Option<Id>,
    pub expected: String,
    pub version: String,
    pub reason: String,
    pub nodes: Vec<Id>,
}

#[derive(Clone, Debug, Default)]
pub struct DependencyReport {
    pub issues: Vec<DependencyIssue>,
    /// Enabled and resolved VST3 instances only. Never serialized.
    pub instruments: diva_vst3::Instruments,
    // Preserve native verification candidates behind a blocked metadata report.
    // None of these are available for playback until every blocking issue is resolved.
    native_checks: diva_vst3::Instruments,
    /// SFZ definitions keyed by Instrument node ID.
    pub paths: BTreeMap<Id, PathBuf>,
    /// Standalone copies keyed by asset ID, shared by every consumer.
    pub recordings: BTreeMap<Id, PathBuf>,
    pub waveforms: BTreeMap<Id, RecordingWaveform>,
}

impl DependencyIssue {
    pub fn external(requirement: &Requirement, reason: String) -> Self {
        Self {
            asset: None,
            expected: format!(
                "{} · {} ({})",
                requirement.name, requirement.vendor, requirement.product_id
            ),
            version: requirement.version.clone(),
            reason,
            nodes: requirement.nodes.clone(),
        }
    }
}

impl DependencyReport {
    /// Complete a metadata check on the macOS main thread. Only the user's
    /// trusted scan can supply executable paths. Check every metadata-compatible
    /// enabled instance so a missing class cannot hide a native restore error.
    pub fn verify_instruments(&mut self, project: &Project, rate: u32) {
        use diva_vst3::Mode;
        let native_checks = std::mem::take(&mut self.native_checks);
        for requirement in &project.requirements {
            let Some(node) = project.vst_node(requirement) else {
                continue;
            };
            if node.disabled {
                continue;
            }
            let Some(installed) = self
                .instruments
                .get(&node.id)
                .or_else(|| native_checks.get(&node.id))
            else {
                // Check already reported the metadata or installation failure.
                continue;
            };
            if let Err(reason) =
                installed.restore_node(node, requirement, Mode::Live, rate, diva_engine::BLOCK)
            {
                self.issues
                    .push(DependencyIssue::external(requirement, reason));
            }
        }
        self.discard_unusable();
    }

    fn discard_unusable(&mut self) {
        if !self.is_ready() {
            self.instruments.clear();
            self.paths.clear();
            self.recordings.clear();
        }
    }

    /// Node and asset identities share one project-wide namespace.
    pub fn render_paths(&self) -> diva_engine::PatchPaths {
        self.paths
            .iter()
            .chain(&self.recordings)
            .map(|(&id, path)| (id, path.clone()))
            .collect()
    }

    pub fn is_ready(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Validate existing parents even when the file itself is missing. This also protects Locate.
pub(crate) fn safe_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let parts: Vec<_> = relative.split('/').collect();
    if parts.len() < 3
        || parts[0] != "Assets"
        || parts
            .iter()
            .any(|part| matches!(*part, "" | "." | "..") || part.contains(['\\', ':', '\0']))
    {
        return Err(StorageError::UnsafePath(relative.into()));
    }
    check_root(root)?;
    let mut path = root.to_path_buf();
    for part in parts {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_symlink() => {
                if !path
                    .canonicalize()
                    .is_ok_and(|resolved| resolved.starts_with(root))
                {
                    return Err(StorageError::UnsafePath(path));
                }
            }
            Ok(_) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(path)
}

fn check_root(root: &Path) -> Result<()> {
    if root.canonicalize()? != root {
        return Err(StorageError::UnsafePath(root.into()));
    }
    Ok(())
}

/// Escaping references invalidate the document. An unavailable or incompatible patch is repairable.
pub(crate) fn check_paths(project: &Project, root: &Path) -> Result<()> {
    check_root(root)?;
    for asset in &project.assets {
        let path = safe_path(root, &asset.path)?;
        if asset.kind == AssetKind::Definition
            && path.is_file()
            && let Err(error) = diva_sfz::open(path.parent().expect("bank directory"), &path)
            && error.is_unsafe_path()
        {
            return Err(error.into());
        }
    }
    Ok(())
}

fn verify_bytes(asset: &Asset, path: &Path) -> Result<()> {
    diva_engine::with_verified_asset(asset, path, |_| Ok(())).map_err(|error| match error.kind() {
        io::ErrorKind::InvalidData => StorageError::Asset(path.into(), error.to_string()),
        _ => StorageError::Io(error),
    })
}

fn invalid_recording(path: &Path, error: io::Error) -> StorageError {
    StorageError::Asset(
        path.into(),
        format!("Invalid or unsupported mono/stereo WAV or FLAC recording. {error}"),
    )
}

pub(crate) fn verify(asset: &Asset, path: &Path) -> Result<Option<RecordingInfo>> {
    verify_bytes(asset, path)?;
    if asset.kind == AssetKind::Recording {
        return diva_engine::inspect_recording(path)
            .map(Some)
            .map_err(|error| invalid_recording(path, error));
    }
    Ok(None)
}

pub(crate) fn copy_verified(
    asset: &Asset,
    source: &Path,
    target: &Path,
    repair: bool,
) -> Result<Option<RecordingInfo>> {
    if !repair && target.try_exists()? {
        // A cancelled save may have already published an immutable copy.
        return verify(asset, target);
    }
    let parent = target.parent().expect("collected asset directory");
    fs::create_dir_all(parent)?;
    if !fs::metadata(source)?.is_file() {
        return Err(StorageError::Asset(
            source.into(),
            "Choose a regular file".into(),
        ));
    }
    let mut temporary = if asset.kind == AssetKind::Recording {
        // Validate Locate using the expected decoder even if the backup was renamed.
        let ext = target
            .extension()
            .and_then(|ext| ext.to_str())
            .ok_or_else(|| StorageError::UnsafePath(target.into()))?;
        NamedTempFile::with_suffix_in(format!(".{ext}"), parent)?
    } else {
        NamedTempFile::new_in(parent)?
    };
    io::copy(&mut File::open(source)?, &mut temporary)?;
    temporary.as_file().sync_all()?;
    let info = verify(asset, temporary.path())?;
    if repair {
        temporary.persist(target)?;
    } else {
        temporary.persist_noclobber(target)?;
    }
    Ok(info)
}

fn definition<'a>(project: &'a Project, patch: &Patch) -> Result<&'a Asset> {
    project
        .assets
        .iter()
        .find(|asset| asset.id == patch.definition)
        .ok_or(StorageError::Invalid(
            "Missing patch definition in the manifest",
        ))
}

pub(crate) fn verify_bank(project: &Project, patch: &Patch, root: &Path) -> Result<PathBuf> {
    let path = safe_path(root, &definition(project, patch)?.path)?;
    let bank = diva_sfz::open(path.parent().expect("bank directory"), &path)?;
    let declared: HashSet<_> = project
        .assets
        .iter()
        .filter(|a| a.patches.contains(&patch.id))
        .map(|a| Ok(safe_path(root, &a.path)?.canonicalize()?))
        .collect::<Result<_>>()?;
    for file in bank.files {
        if !declared.contains(&file.source) {
            return Err(StorageError::Asset(
                file.source,
                "SFZ reference is missing from this bank's asset list".into(),
            ));
        }
    }
    diva_engine::inspect_patch(&path)?;
    Ok(path)
}

impl ProjectFiles {
    /// Resolve and verify a new bank in isolation. No project revision or live processor changes here.
    pub fn collect(
        &mut self,
        sfz: &Path,
        bank: &str,
        version: &str,
    ) -> Result<(Patch, Vec<Asset>)> {
        let source = diva_sfz::collect(sfz)?;
        let staged = Arc::new(tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?);
        let patch = Patch {
            id: Id::new(),
            bank: bank.to_owned(),
            version: version.to_owned(),
            definition: Id::new(),
        };
        let mut assets = Vec::with_capacity(source.files.len());
        for (index, file) in source.files.into_iter().enumerate() {
            let relative = format!("Assets/{}/{}", patch.id, file.relative.display());
            let path = safe_path(staged.path(), &relative)?;
            fs::create_dir_all(path.parent().expect("asset path"))?;
            let (id, kind) = if let Some(text) = file.definition {
                File::create_new(&path)?.write_all(text.as_bytes())?;
                if index == 0 {
                    (patch.definition, AssetKind::Definition)
                } else {
                    (Id::new(), AssetKind::Include)
                }
            } else {
                fs::copy(file.source, &path)?;
                (Id::new(), AssetKind::Sample)
            };
            let (bytes, checksum) = asset_digest(&path)?;
            assets.push(Asset {
                id,
                kind,
                path: relative,
                bytes,
                checksum,
                patches: vec![patch.id],
            });
        }
        let main = safe_path(staged.path(), &assets[0].path)?;
        diva_engine::inspect_patch(&main)?;
        for asset in &assets {
            self.sources
                .insert(asset.id, Source::Collected(Arc::clone(&staged)));
        }
        Ok((patch, assets))
    }

    /// On a file worker, stage and verify an immutable copy before binding it with SetRecordings.
    /// No source path or dependency is retained on failure.
    pub fn collect_recording(&mut self, source: &Path) -> Result<Asset> {
        self.collect_recording_with_info(source)
            .map(|(asset, _)| asset)
    }

    /// Initialize frame ranges from the verified staged copy without
    /// reopening the original or decoding the recording a second time.
    pub fn collect_recording_with_info(&mut self, source: &Path) -> Result<(Asset, RecordingInfo)> {
        let name =
            source
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or(StorageError::Invalid(
                    "Choose a WAV or FLAC recording with a UTF-8 filename",
                ))?;
        if !fs::metadata(source)?.is_file()
            || !source.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("flac")
            })
        {
            return Err(StorageError::Asset(
                source.into(),
                "Choose a WAV or FLAC file".into(),
            ));
        }
        let id = Id::new();
        let path = format!("Assets/{id}/{name}");
        let directory = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let target = safe_path(directory.path(), &path)?;
        let (bytes, checksum) = asset_digest(source)?;
        let asset = Asset {
            id,
            kind: AssetKind::Recording,
            path,
            bytes,
            checksum,
            patches: vec![],
        };
        let info = copy_verified(&asset, source, &target, false).map_err(|error| match error {
            StorageError::Asset(_, reason) => StorageError::Asset(source.into(), reason),
            other => other,
        })?;
        self.recordings.insert(id, Arc::new(asset.clone()));
        self.sources
            .insert(id, Source::Collected(Arc::new(directory)));
        Ok((asset, info.expect("recordings are inspected on copy")))
    }

    pub fn locate(&self, project: &Project, asset_id: Id, replacement: &Path) -> Result<()> {
        let asset = project
            .assets
            .iter()
            .find(|a| a.id == asset_id)
            .ok_or(StorageError::Invalid("Choose an asset from this project"))?;
        let target = safe_path(self.asset_root(asset)?, &asset.path)?;
        copy_verified(asset, replacement, &target, true).map(|_| ())
    }

    pub fn check(&self, project: &Project) -> DependencyReport {
        self.check_for(project, diva_vst3::Mode::Live)
    }

    pub(crate) fn check_for(&self, project: &Project, mode: diva_vst3::Mode) -> DependencyReport {
        let mut report = DependencyReport::default();
        let mut blocked = HashSet::new();
        for asset in &project.assets {
            let result = self
                .asset_root(asset)
                .and_then(|root| safe_path(root, &asset.path));
            if asset.kind == AssetKind::Recording {
                match result.and_then(|path| {
                    let waveform = RecordingWaveform::read(asset, &path)
                        .map_err(|error| invalid_recording(&path, error))?;
                    Ok((path, waveform))
                }) {
                    Ok((path, waveform)) => {
                        report.waveforms.insert(asset.id, waveform);
                        report.recordings.insert(asset.id, path);
                    }
                    Err(error) => report.issues.push(DependencyIssue {
                        asset: Some(asset.id),
                        expected: asset.path.clone(),
                        version: format!("SHA-256 {:.12}", asset.checksum),
                        reason: error.to_string(),
                        nodes: project
                            .nodes
                            .iter()
                            .filter(|node| node.recording_ids().any(|id| id == asset.id))
                            .map(|node| node.id)
                            .collect(),
                    }),
                }
            } else if let Err(error) = result.and_then(|path| verify_bytes(asset, &path)) {
                let affected: Vec<_> = project
                    .nodes
                    .iter()
                    .filter_map(|n| {
                        let patch = n.patch.as_ref()?;
                        asset.patches.contains(&patch.id).then_some((n.id, patch))
                    })
                    .collect();
                blocked.extend(asset.patches.iter().copied());
                report.issues.push(DependencyIssue {
                    asset: Some(asset.id),
                    expected: asset.path.clone(),
                    version: affected
                        .first()
                        .map_or_else(String::new, |(_, patch)| patch.version.clone()),
                    reason: error.to_string(),
                    nodes: affected.iter().map(|(id, _)| *id).collect(),
                });
            }
        }
        // A valid recording may have an invalid saved region. Keep its
        // waveform available so the user can repair the mapping in place.
        for node in &project.nodes {
            for (index, layer) in node.layers().iter().enumerate() {
                if let Some(wave) = report.waveforms.get(&layer.recording)
                    && !layer.valid_region(wave.info.frames)
                {
                    report.issues.push(DependencyIssue {
                        asset: None,
                        expected: format!("Sampler layer {}",index + 1),
                        version: "Recording region".into(),
                        reason: format!("Set the layer region and loop within {} frames, or replace the layer recording.",wave.info.frames),
                        nodes: vec![node.id],
                    });
                }
            }
        }
        for node in &project.nodes {
            if let Some(response) = node.impulse_response
                && let Some(wave) = report.waveforms.get(&response.recording)
                && let Err(reason) = response.region(wave.info.frames, wave.info.sample_rate)
            {
                report.issues.push(DependencyIssue {
                    asset: None,
                    expected: "Impulse response".into(),
                    version: format!("{} source frames", wave.info.frames),
                    reason: reason.into(),
                    nodes: vec![node.id],
                });
            }
        }
        let mut checked = HashSet::new();
        for patch in project.nodes.iter().filter_map(|node| node.patch.as_ref()) {
            if blocked.contains(&patch.id) || !checked.insert(patch.id) {
                continue;
            }
            let nodes: Vec<Id> = project
                .nodes
                .iter()
                .filter(|node| node.patch.as_ref() == Some(patch))
                .map(|node| node.id)
                .collect();
            match definition(project, patch)
                .and_then(|asset| self.asset_root(asset))
                .and_then(|root| verify_bank(project, patch, root))
            {
                Ok(path) => report
                    .paths
                    .extend(nodes.into_iter().map(|id| (id, path.clone()))),
                Err(error) => report.issues.push(DependencyIssue {
                    asset: Some(patch.definition),
                    expected: definition(project, patch)
                        .map_or_else(|_| patch.bank.clone(), |asset| asset.path.clone()),
                    version: patch.version.clone(),
                    reason: error.to_string(),
                    nodes,
                }),
            }
        }
        for requirement in &project.requirements {
            let reason = if let Some(node) = project.vst_node(requirement) {
                if node.disabled {
                    continue;
                }
                match self.vst_scan.resolve(requirement).and_then(|installed| {
                    installed.check_node(node, requirement, mode)?;
                    Ok(installed)
                }) {
                    Ok(installed) => {
                        report.instruments.insert(node.id, installed.clone());
                        continue;
                    }
                    Err(reason) => reason,
                }
            } else {
                format!("Diva does not support {} hosting", requirement.kind)
            };
            report
                .issues
                .push(DependencyIssue::external(requirement, reason));
        }
        if !report.is_ready() {
            report.native_checks = std::mem::take(&mut report.instruments);
        }
        report.discard_unusable();
        report
    }
}

#[test]
fn verification_distinguishes_filesystem_failures_from_repairable_corrupt_assets() {
    // Source::copy_to can skip a corrupt previous asset on Save As. A read
    // failure must propagate so Save As cannot silently discard a good copy.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("take.wav");
    let asset = Asset {
        id: Id::new(),
        kind: AssetKind::Recording,
        path: "Assets/test/take.wav".into(),
        bytes: 4,
        checksum: "a".repeat(64),
        patches: vec![],
    };
    assert!(
        matches!(verify_bytes(&asset, &path), Err(StorageError::Io(e)) if e.kind() == io::ErrorKind::NotFound)
    );
    fs::write(&path, b"RIFF").unwrap();
    assert!(
        matches!(verify_bytes(&asset, &path), Err(StorageError::Asset(_, message)) if message.contains("checksum"))
    );
}
