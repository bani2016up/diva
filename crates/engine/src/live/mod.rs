//! Control and render sides communicate exclusively by ownership transfer and
//! numeric snapshots. The device adapter handles output formats and route events.
mod callback;
mod capture;
pub use capture::{CaptureClock, CaptureStamp};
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
    /// Read the last completed render block without waiting for the UI poll.
    pub capture_clock: Option<CaptureClock>,
    pub playing: bool,
    /// Song time in zero-based bars, read from the render thread.
    pub position: f64,
    pub device: Option<DeviceInfo>,
    pub error: Option<String>,
    pub master: MeterReading,
    pub programme: crate::MasterReading,
    pub programme_held: bool,
    pub signals: BTreeMap<Id, MeterReading>,
    pub equalizer: Option<crate::EqReading>,
    /// Positive gain reduction in dB, before makeup and parallel mix.
    pub compressor_reduction: BTreeMap<Id, f32>,
    /// Gate state and linked gain from the latest completed block.
    pub gates: BTreeMap<Id, crate::GateReading>,
    pub modulation: BTreeMap<Id, crate::ModulationReading>,
    /// Latest decimated Envelope Follower output by node, oldest point first.
    pub envelopes: BTreeMap<Id, Vec<f32>>,
    /// Latest rendered LFO phase, measured in cycles, including phase offset.
    pub lfo_phases: BTreeMap<Id, f64>,
    pub saturators: BTreeMap<Id, crate::SaturatorReading>,
    pub multiband: BTreeMap<Id, crate::MultibandReading>,
    /// Linear envelopes of the modulator filter bank for each live Vocoder.
    pub vocoders: BTreeMap<Id, crate::VocoderReading>,
    /// Latest settings applied to the Auto Filter sample, including cutoff slew.
    pub auto_filters: BTreeMap<Id, crate::AutoFilterResponse>,
    /// Sampler voice counts. VST3 output activity is measured per connection.
    pub voices: BTreeMap<Id, u32>,
    /// Stable layer IDs for sounding voices and recent short attacks.
    pub triggered_layers: std::collections::BTreeSet<Id>,
    pub midi: BTreeMap<Id, Vec<MidiGate>>,
    pub skipped_analysis: u64,
    pub xruns: u64,
}

/// Exercise the live callback and its published meters without an audio device.
#[cfg(feature = "vst3-test")]
impl AudioStatus {
    #[doc(hidden)]
    pub fn render_fixture(
        project: &diva_domain::Project,
        instruments: &diva_vst3::Instruments,
        rate: u32,
        samples: &mut [[f32; 2]],
    ) -> Result<Self, crate::EngineError> {
        let (mut control, mut callback) = Controller::channel(rate)?;
        control.update_with_instruments(project, &crate::PatchPaths::new(), instruments)?;
        control.action(Action::Play);
        callback.render(samples);
        let mut status = Self::default();
        control.poll(&mut status);
        Ok(status)
    }
}

#[derive(Copy, Clone)]
pub(crate) enum Action {
    Play,
    PlayFrom(Time),
    Pause,
    Stop,
    Seek(Time),
    Audition(Id, u8, u8),
    AuditionImpulse(Id),
    ListenEffect(Option<crate::EffectListen>),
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

#[derive(Debug, Default)]
struct Progress {
    capture: capture::Publication,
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
                Some(Fault::Vst) => 4,
                Some(Fault::VstLatency) => 5,
            },
            Relaxed,
        );
    }

    fn failure(&self) -> Option<Fault> {
        match self.fault.load(Relaxed) {
            1 => Some(Fault::Overflow),
            2 => Some(Fault::NonFinite),
            3 => Some(Fault::Topology),
            4 => Some(Fault::Vst),
            5 => Some(Fault::VstLatency),
            _ => None,
        }
    }
}
