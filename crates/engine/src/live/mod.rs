//! Control and render sides communicate exclusively by ownership transfer and
//! numeric snapshots. The device adapter handles output formats and route events.
mod callback;
mod control;
mod edits;
mod sources;
pub(crate) use callback::Callback;
pub(crate) use control::Controller;
pub(crate) use edits::Edit;
pub use edits::same_schedule;
pub(crate) use sources::require_recording_paths;

use crate::{
    Analysis, Fault, MeterReading, MidiGate,
    analysis::Levels,
    render::{Player, Score},
};
use diva_domain::{Id, Time};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

/// Machine-local only. Zero rate and buffer preserve the current hardware setting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeviceSettings {
    /// None follows the system default. Explicit IDs never automatically fall back.
    pub id: Option<String>,
    /// First channel in a contiguous stereo pair, zero based.
    pub first_channel: u16,
    pub rate: u32,
    pub buffer: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub channels: u16,
    pub first_channel: u16,
    pub rate: u32,
    pub rates: Vec<u32>,
    pub buffer: u32,
    pub format: String,
}

#[derive(Clone, Debug, Default)]
pub struct AudioStatus {
    pub playing: bool,
    /// Song time in zero-based bars, read from the render thread.
    pub position: f64,
    pub device: Option<DeviceInfo>,
    pub error: Option<String>,
    pub master: MeterReading,
    pub programme: crate::MasterReading,
    pub programme_held: bool,
    pub signals: BTreeMap<Id, MeterReading>,
    pub voices: BTreeMap<Id, u32>,
    /// Stable layer IDs for sounding voices and recent short attacks.
    pub triggered_layers: std::collections::BTreeSet<Id>,
    pub midi: BTreeMap<Id, Vec<MidiGate>>,
    pub skipped_analysis: u64,
    pub xruns: u64,
}

#[derive(Copy, Clone)]
pub(crate) enum Action {
    Play,
    PlayFrom(Time),
    Pause,
    Stop,
    Seek(Time),
    Audition(Id, u8, u8),
    Release,
    Analysis(Analysis),
    ResetClip,
    ResetMeter,
}

impl Action {
    fn clears_activity(self) -> bool {
        matches!(
            self,
            Self::Stop | Self::Pause | Self::Seek(_) | Self::PlayFrom(_)
        )
    }
}

struct Graph {
    player: Player,
    levels: Levels,
}

enum Message {
    Graph(Option<Box<Graph>>),
    Score(Box<Score>, Edit),
    Transport(Action),
}

const CAPACITY: usize = 64;
const FLUSH: u8 = 1;
const STOP: u8 = 2;
const CLEAR: u8 = 4;

#[derive(Default)]
struct Progress {
    position: AtomicU64,
    meter_resets: AtomicU64,
    activity_resets: AtomicU64,
    playing: AtomicBool,
    epoch: AtomicU64,
    skipped: AtomicU64,
    overflow: AtomicU8,
    fault: AtomicU8,
}

impl Progress {
    fn report(&self, fault: Option<Fault>) {
        self.fault.store(
            match fault {
                None => 0,
                Some(Fault::Overflow) => 1,
                Some(Fault::NonFinite) => 2,
                Some(Fault::Topology) => 3,
            },
            Relaxed,
        );
    }

    fn failure(&self) -> Option<Fault> {
        match self.fault.load(Relaxed) {
            1 => Some(Fault::Overflow),
            2 => Some(Fault::NonFinite),
            3 => Some(Fault::Topology),
            _ => None,
        }
    }
}
