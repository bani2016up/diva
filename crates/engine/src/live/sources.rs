//! Storage validates the collected manifest and checksums. Before reusing a
//! processor, detect in-place edits and same-path replacements of any source.
use crate::{EngineError, PatchPaths, render::Slots, sampler::read_bank};
use diva_domain::{Id, Project};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    volume: u64,
    inode: u64,
    bytes: u64,
    changed: (i64, i64),
    modified: (i64, i64),
}

impl Stamp {
    fn at(path: &Path) -> Result<Self, EngineError> {
        let metadata = fs::metadata(path).map_err(|error| EngineError::Patch {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })?;
        Ok(Self {
            volume: metadata.dev(),
            inode: metadata.ino(),
            bytes: metadata.len(),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        })
    }
}

#[derive(PartialEq, Eq)]
struct Version {
    definition: PathBuf,
    files: Vec<(PathBuf, Stamp)>,
}

impl Version {
    fn inspect(path: &Path) -> Result<Self, EngineError> {
        let bank = read_bank(path)?;
        let mut files = Vec::with_capacity(bank.files.len());
        for file in bank.files {
            let stamp = Stamp::at(&file.source)?;
            files.push((file.source, stamp));
        }
        Ok(Self {
            definition: path.to_owned(),
            files,
        })
    }

    fn current(&self, path: &Path) -> bool {
        self.definition == path
            && self
                .files
                .iter()
                .all(|(file, stamp)| Stamp::at(file).is_ok_and(|new| new == *stamp))
    }
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct Sources(BTreeMap<Id, Arc<Version>>);

impl Sources {
    pub fn inspect(paths: &PatchPaths, previous: Option<&Self>) -> Result<Self, EngineError> {
        let mut versions = BTreeMap::new();
        for (&id, path) in paths {
            let version = match previous.and_then(|old| old.0.get(&id)) {
                Some(version) if version.current(path) => Arc::clone(version),
                _ => Arc::new(Version::inspect(path)?),
            };
            versions.insert(id, version);
        }
        Ok(Self(versions))
    }

    pub fn compatible(
        &self,
        project: &Project,
        previous: &Self,
        old: &Project,
        slots: &Slots,
    ) -> Slots {
        if old.id != project.id {
            return Slots::new();
        }
        let mut reusable = Slots::new();
        for node in &project.nodes {
            let id = node.id;
            let (Some(prior), Some(&slot)) = (old.node(id), slots.get(&id)) else {
                continue;
            };
            if prior.kind != node.kind
                || prior.patch != node.patch
                || prior.bands.len() != node.bands.len()
                || self.0.get(&id) != previous.0.get(&id)
            {
                continue;
            }
            if let Some(patch) = &node.patch {
                let used = |asset: &&diva_domain::Asset| asset.patches.contains(&patch.id);
                if old
                    .assets
                    .iter()
                    .filter(used)
                    .ne(project.assets.iter().filter(used))
                {
                    continue;
                }
            }
            reusable.insert(id, slot);
        }
        reusable
    }
}
