use crate::project::Source;
use crate::{ProjectFiles, Result, StorageError};
use diva_domain::{Asset, AssetKind, Id, Patch, Project};
use sha2::{Digest, Sha256};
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
    pub paths: BTreeMap<Id, PathBuf>,
}

impl DependencyReport {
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

fn digest(path: &Path) -> Result<(u64, String)> {
    let mut reader = File::open(path)?;
    let mut hash = Sha256::new();
    let bytes = io::copy(&mut reader, &mut hash)?;
    Ok((bytes, format!("{:x}", hash.finalize())))
}

pub(crate) fn verify(asset: &Asset, path: &Path) -> Result<()> {
    let meta = fs::metadata(path)?;
    let mismatch = |reason: &str| StorageError::Asset(path.into(), reason.into());
    if !meta.is_file() || meta.len() != asset.bytes {
        return Err(mismatch("Unexpected file type or byte length"));
    }
    if !digest(path)?.1.eq_ignore_ascii_case(&asset.checksum) {
        return Err(mismatch("SHA-256 checksum mismatch"));
    }
    Ok(())
}

pub(crate) fn copy_verified(
    asset: &Asset,
    source: &Path,
    target: &Path,
    repair: bool,
) -> Result<()> {
    if !repair && target.try_exists()? {
        // A cancelled save may have already published an immutable copy.
        return verify(asset, target);
    }
    let parent = target.parent().expect("collected asset directory");
    fs::create_dir_all(parent)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    io::copy(&mut File::open(source)?, &mut temporary)?;
    temporary.as_file().sync_all()?;
    verify(asset, temporary.path())?;
    if repair {
        temporary.persist(target)?;
    } else {
        temporary.persist_noclobber(target)?;
    }
    Ok(())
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
            let (bytes, checksum) = digest(&path)?;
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

    pub fn locate(&self, project: &Project, asset_id: Id, replacement: &Path) -> Result<()> {
        let asset = project
            .assets
            .iter()
            .find(|a| a.id == asset_id)
            .ok_or(StorageError::Invalid("Choose an asset from this project"))?;
        let target = safe_path(self.asset_root(asset_id)?, &asset.path)?;
        copy_verified(asset, replacement, &target, true)
    }

    pub fn check(&self, project: &Project) -> DependencyReport {
        let mut report = DependencyReport::default();
        let mut blocked = HashSet::new();
        for asset in &project.assets {
            let result = self
                .asset_root(asset.id)
                .and_then(|root| safe_path(root, &asset.path))
                .and_then(|path| verify(asset, &path));
            if let Err(error) = result {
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
            match self
                .asset_root(patch.definition)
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
            report.issues.push(DependencyIssue {
                asset: None,
                expected: format!(
                    "{} · {} ({})",
                    requirement.name, requirement.vendor, requirement.product_id
                ),
                version: requirement.version.clone(),
                reason: format!("Diva does not support {} hosting", requirement.kind),
                nodes: requirement.nodes.clone(),
            });
        }
        if !report.is_ready() {
            report.paths.clear();
        }
        report
    }
}
