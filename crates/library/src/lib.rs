//! The local sound catalog and reference songs supplied with Diva.
mod first_light;
mod night_drive;
mod song;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("Invalid sound catalog. {0}")]
    Json(#[from] serde_json::Error),
    #[error("Invalid sound catalog entry {0}")]
    Entry(String),
    #[error(transparent)]
    Storage(#[from] diva_storage::StorageError),
    #[error(transparent)]
    Domain(#[from] diva_domain::Error),
}

#[derive(Clone, Debug, Deserialize)]
pub struct Sound {
    pub id: String,
    pub name: String,
    pub category: String,
    /// Alternate names and abbreviations for library search.
    #[serde(default)]
    pub aliases: Vec<String>,
    pub version: String,
    pub sfz: PathBuf,
    pub low: u8,
    pub high: u8,
    /// Omit this list for continuous mappings, including chromatic instruments.
    #[serde(default)]
    pub keys: Vec<u8>,
    #[serde(default)]
    pub hits: BTreeMap<u8, String>,
}

impl Sound {
    pub fn supports(&self, pitch: u8) -> bool {
        (self.low..=self.high).contains(&pitch)
            && (self.keys.is_empty() || self.keys.contains(&pitch))
    }

    fn validate(&self) -> bool {
        self.low <= self.high
            && self.high <= 127
            && self.supports(self.low)
            && self.supports(self.high)
            && self.keys.iter().all(|&pitch| self.supports(pitch))
            && self
                .hits
                .iter()
                .all(|(&pitch, name)| self.supports(pitch) && !name.trim().is_empty())
            && [&self.name, &self.id, &self.category, &self.version]
                .iter()
                .all(|s| !s.trim().is_empty())
            && self
                .sfz
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
    }
}

#[derive(Debug, Clone)]
pub struct Library {
    pub sounds: Vec<Sound>,
}

impl Library {
    pub fn bundled() -> Result<Self, LibraryError> {
        let exe = std::env::current_exe()?;
        if let Some(bin) = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS")) {
            return Self::open(&bin.join("../Resources/sounds"));
        }
        Self::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds"))
    }

    pub fn open(root: &Path) -> Result<Self, LibraryError> {
        let root = root.canonicalize()?;
        let mut sounds: Vec<Sound> = serde_json::from_slice(&fs::read(root.join("catalog.json"))?)?;
        let mut ids = HashSet::new();
        for sound in &mut sounds {
            if !sound.validate() || !ids.insert(sound.id.clone()) {
                return Err(LibraryError::Entry(sound.id.clone()));
            }
            sound.sfz = root.join(&sound.sfz).canonicalize()?;
            if !sound.sfz.starts_with(&root) || !sound.sfz.is_file() {
                return Err(LibraryError::Entry(sound.id.clone()));
            }
        }
        Ok(Self { sounds })
    }

    pub fn sound(&self, id: &str) -> Option<&Sound> {
        self.sounds.iter().find(|sound| sound.id == id)
    }
}
