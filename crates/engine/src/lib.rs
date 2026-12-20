//! Diva's device-independent audio renderer and macOS output adapter.
mod sampler;
pub use sampler::{Instrument, Layout, PatchInfo, Sampler, inspect_patch};

/// Maximum working block. Hosts may request any number of frames.
pub const BLOCK: usize = 128;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("{0}")]
    Definition(#[from] diva_sfz::SfzError),
    #[error("Cannot prepare {path}: {reason}")]
    Patch {
        path: std::path::PathBuf,
        reason: String,
    },
    #[error("Cannot load sfizz. Run crates/engine/prepare-sfizz.sh. {0}")]
    Sampler(String),
}

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod sampler_tests;
