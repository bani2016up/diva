//! Shared file identity checks for project storage and worker-side PCM preparation.
use crate::EngineError;
use diva_domain::Asset;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Seek};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    volume: u64,
    inode: u64,
    bytes: u64,
    changed: (i64, i64),
    modified: (i64, i64),
}

impl Stamp {
    pub fn at(path: &Path) -> Result<Self, EngineError> {
        let metadata = fs::metadata(path).map_err(|error| EngineError::Patch {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })?;
        Ok(Self::from(&metadata))
    }
}

impl From<&fs::Metadata> for Stamp {
    fn from(metadata: &fs::Metadata) -> Self {
        Self {
            volume: metadata.dev(),
            inode: metadata.ino(),
            bytes: metadata.len(),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        }
    }
}

fn digest(file: &mut File) -> io::Result<(u64, String)> {
    let mut hash = Sha256::new();
    let bytes = io::copy(file, &mut hash)?;
    Ok((bytes, format!("{:x}", hash.finalize())))
}

/// Hash the complete on-disk bytes for a project manifest.
pub fn asset_digest(path: &Path) -> io::Result<(u64, String)> {
    digest(&mut File::open(path)?)
}

/// Verify the manifest and read the same open file. Reject edits or replacements
/// during preparation before any provisional result can become visible.
pub fn with_verified_asset<T>(
    asset: &Asset,
    path: &Path,
    read: impl FnOnce(&File) -> io::Result<T>,
) -> io::Result<T> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() != asset.bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected file type or byte length",
        ));
    }
    let stamp = Stamp::from(&metadata);
    let mut file = File::open(path)?;
    let (bytes, checksum) = digest(&mut file)?;
    if bytes != asset.bytes || !checksum.eq_ignore_ascii_case(&asset.checksum) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SHA-256 checksum mismatch",
        ));
    }
    file.rewind()?;
    let result = read(&file)?;
    if Stamp::from(&file.metadata()?) != stamp || Stamp::from(&fs::metadata(path)?) != stamp {
        return Err(io::Error::other(
            "The collected file changed during preparation",
        ));
    }
    Ok(result)
}

#[test]
fn audio_player_discards_prepared_output_if_the_verified_file_changes_during_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let (project, paths) = crate::audio_player_tests::song(dir.path());
    let asset = &project.assets[0];
    let path = &paths[&asset.id];
    let changed = dir.path().join("replacement.wav");
    fs::copy(&paths[&project.assets[1].id], &changed).unwrap();
    let result = with_verified_asset(asset, path, |_| {
        fs::rename(&changed, path)?;
        Ok(())
    });
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("changed during preparation")
    );
}
