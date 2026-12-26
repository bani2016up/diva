//! Shared macOS VST3 adapter. Discovery is isolated from live project state.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vst3::Steinberg::Vst::{BusDirections_, MediaTypes_};

mod activation;
mod controller;
pub use controller::ControllerEdits;
mod editor;
pub use editor::Editor;
mod effect;
mod events;
mod parameters;
pub use parameters::ParameterPoint;
mod host;
mod instrument;
pub use instrument::Instruments;
mod render;
pub use render::{
    EventBlock, Fault, Instance, LatencyChange, Mode, Note, NotePressure, Setup, Tail, Transport,
};
mod bundle;
mod module;
mod scan;
mod state;
pub use state::same_processing_state;
mod stream;
pub use scan::{command, installed_roots, scan};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Role {
    Instrument,
    Effect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(i32)]
pub enum Media {
    Audio = MediaTypes_::kAudio as i32,
    Event = MediaTypes_::kEvent as i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(i32)]
pub enum Direction {
    Input = BusDirections_::kInput as i32,
    Output = BusDirections_::kOutput as i32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    pub media: Media,
    pub direction: Direction,
    pub index: u32,
    pub name: String,
    pub channels: u32,
    pub auxiliary: bool,
    pub default_active: bool,
    #[serde(default)]
    pub control_voltage: bool,
    pub arrangement: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Class {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    /// Pipe-delimited factory subcategories in their original order.
    #[serde(default)]
    pub subcategories: Vec<String>,
    pub sample32: bool,
    pub buses: Vec<Bus>,
}

/// A local path is never part of a portable requirement.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    #[serde(with = "native_path")]
    pub module: PathBuf,
    pub class: Class,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Failure {
    #[serde(with = "native_path")]
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Scan {
    pub classes: Vec<Installed>,
    pub failures: Vec<Failure>,
}

// Keep ordinary JSON paths readable. Native names that cannot be represented
// as UTF-8 travel losslessly through both the probe and the CLI report.
mod native_path {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        match path.to_str() {
            Some(value) => serializer.serialize_str(value),
            None => serializer.serialize_bytes(path.as_os_str().as_bytes()),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Name {
            Text(String),
            Bytes(Vec<u8>),
        }
        Ok(match Name::deserialize(deserializer)? {
            Name::Text(value) => value.into(),
            Name::Bytes(value) => OsString::from_vec(value).into(),
        })
    }
}
