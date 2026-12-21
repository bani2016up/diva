//! Portable projects and bounded offline WAV export, run by the desktop file worker.
mod assets;
mod project;

pub use assets::{DependencyIssue, DependencyReport};
pub use project::{MANIFEST, ProjectFiles};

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
    #[error("Cancelled")]
    Cancelled,
}

type Result<T> = std::result::Result<T, StorageError>;

impl From<tempfile::PersistError> for StorageError {
    fn from(error: tempfile::PersistError) -> Self {
        Self::Io(error.error)
    }
}
