//! Shared macOS VST3 adapter. Discovery is isolated from live project state.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vst3::Steinberg::Vst::{BusDirections_, MediaTypes_};

mod activation;
mod events;
mod host;
mod render;
pub use render::{Fault, Instance, Mode, Note, Setup, Tail, Transport};
mod bundle;
mod module;
mod scan;
mod state;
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
    pub arrangement: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Class {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub sample32: bool,
    pub buses: Vec<Bus>,
}

/// A local path is never part of a portable requirement.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installed {
    pub module: PathBuf,
    pub class: Class,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Failure {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Scan {
    pub classes: Vec<Installed>,
    pub failures: Vec<Failure>,
}
