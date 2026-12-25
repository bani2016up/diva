//! Portable projects and bounded offline WAV export, run by the desktop file worker.
mod assets;
mod export;
mod project;
mod wave;
mod waveform;

pub use assets::{DependencyIssue, DependencyReport};
pub use export::{ExportConsent, ExportOptions, ExportReport};
pub use project::{Autosave, MANIFEST, ProjectFiles, Recovered, Recovery};
pub use wave::WaveFormat;
pub use waveform::RecordingWaveform;

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error(transparent)]
    Domain(#[from] diva_domain::Error),
    #[error(transparent)]
    Definition(#[from] diva_sfz::SfzError),
    #[error(transparent)]
    Engine(#[from] diva_engine::EngineError),
    #[error("Invalid project manifest. {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("Unsafe project path {}", .0.display())]
    UnsafePath(PathBuf),
    #[error("Cannot use {0}. {1}")]
    Asset(PathBuf, String),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Could not finish autosave cleanup. {0}")]
    Retention(std::io::Error),
    #[error("Cancelled")]
    Cancelled,
    #[error("Confirm replacement of the existing WAV file")]
    NeedsReplacement,
    #[error("The Master mix is silent")]
    Silent,
    #[error("The Master exceeds 0 dBFS. Unnormalized PCM would clip")]
    Clipping(f32),
    #[error("The requested export exceeds the RIFF size limit")]
    TooLarge,
    #[error("Cannot render this plugin offline. {0}")]
    OfflinePlugin(String),
    #[error("Resolve missing or incompatible dependencies before exporting")]
    Unresolved(Vec<DependencyIssue>),
}

type Result<T> = std::result::Result<T, StorageError>;

impl From<tempfile::PersistError> for StorageError {
    fn from(error: tempfile::PersistError) -> Self {
        Self::Io(error.error)
    }
}
