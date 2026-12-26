//! Diva's device-independent audio renderer and macOS output adapter.
mod asset;
pub use asset::{asset_digest, with_verified_asset};
mod analysis;
pub use analysis::{
    Analysis, ENVELOPE_TRACE_POINTS, EqReading, MasterMeter, MasterReading, MeterReading,
    SpectrumPeak,
};
mod live;
pub use live::{
    AudioStatus, CaptureClock, CaptureStamp, DeviceInfo, DeviceSettings, same_schedule,
};
mod automation_take;
pub use automation_take::AutomationTake;
mod clock;
mod device;
pub use device::{AudioEngine, CallbackTiming, list_devices};
mod dsp;
pub use dsp::{
    AutoFilterResponse, EqResponse, GateReading, GateState, MultibandReading, PhaserResponse,
    SaturatorReading, SplitPreview, SplitPreviewSettings, VocoderReading, compressor_output_db,
    guitar_amp_transfer, pitch_shifter_latency, rhythm_gains, saturator_transfer, splitter_preview,
};
mod render;
mod sampler;
mod schedule;
pub use clock::frames_for_range;
pub use render::{
    EffectListen, Fault, ModulationReading, Offline, PatchPaths, Player as Live, control_value_at,
    inspect_synth, validate_convolution_memory, validate_schedule,
};
pub use sampler::{
    Instrument, Layout, PatchInfo, RecordingInfo, Sampler, decode_recording,
    decode_verified_recording, inspect_patch, inspect_recording,
};
pub use schedule::{MidiGate, MidiPreview, midi_preview, midi_preview_with_restarts};

/// Maximum working block. Hosts may request any number of frames.
pub const BLOCK: usize = 128;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("Audio output unavailable. {0}")]
    Device(String),
    #[error("Missing or unsupported dependency: {0}")]
    Dependency(String),
    #[error("Cannot prepare {name}. {reason}")]
    VstInstrument {
        id: diva_domain::Id,
        name: String,
        reason: String,
    },
    #[error("VST3 Effect {name} ({id}): {reason}")]
    VstEffect {
        id: diva_domain::Id,
        name: String,
        reason: String,
    },
    #[error(transparent)]
    Render(#[from] Fault),
    #[error(
        "Convolution memory used by pending audio changes exceeds 256 MiB. Let audio apply the pending change, then retry."
    )]
    ConvolutionStaging,
    #[error("The Splitter preview contains nonfinite samples")]
    NonFinitePreview,
    #[error("{0}")]
    Automation(&'static str),
    #[error("Invalid project: {0}")]
    Project(#[from] diva_domain::Error),
    #[error(transparent)]
    Time(#[from] diva_domain::TimeError),
    #[error("This time, tempo, meter or rate cannot be rendered")]
    Timing,
    #[error("Loop must span distinct sample frames at the current tempo and output rate")]
    ShortLoop,
    #[error("Loop overload at this output rate. Lengthen the loop or turn Loop off.")]
    LoopOverload,
    #[error("Select a positive song range, 44.1 or 48 kHz and a tail of 0–30 seconds")]
    InvalidRange,
    #[error("The schedule exceeds {limit} MIDI transitions in a processing block")]
    Density { limit: usize },
    #[error(
        "Arpeggiator generation exceeds {limit} steps or notes. Turn off Hold, reduce Repeats, or slow the Rate."
    )]
    ArpeggiatorLimit { limit: usize },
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
mod analysis_tests;
#[cfg(test)]
mod audio_player_tests;
#[cfg(test)]
mod dsp_tests;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod graphical_eq_tests;
#[cfg(test)]
mod lfo_tests;
#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod loop_tests;
#[cfg(test)]
mod multisample_tests;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod sampler_tests;
#[cfg(test)]
mod schedule_tests;
#[cfg(test)]
mod tempo_sync_tests;
#[cfg(test)]
mod transport_tests;

#[cfg(test)]
mod modulation_tests;

#[cfg(test)]
mod envelope_follower_tests;
#[cfg(test)]
mod synth_tests;
