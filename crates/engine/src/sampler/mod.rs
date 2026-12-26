//! Local sample preparation and voice ownership. The graph only sees an Instrument.
pub(crate) mod native;
use crate::EngineError;
use diva_sfz::Bank;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Mono,
    Stereo,
}

pub trait Instrument: Send {
    fn layout(&self) -> Layout;
    fn note_on(&mut self, pitch: u8, velocity: u8, attack_ms: f32, release_ms: f32);
    /// Implementations with editable layers read per-layer automation at
    /// onset and report whether any layer started. Existing Instruments
    /// accept the note and use only their shared envelope controls.
    fn note_on_with_layers(
        &mut self,
        pitch: u8,
        velocity: u8,
        attack_ms: f64,
        release_ms: f64,
        _controls: &dyn Fn(usize, diva_domain::Param) -> f64,
    ) -> bool {
        self.note_on(pitch, velocity, attack_ms as f32, release_ms as f32);
        true
    }
    fn note_off(&mut self, pitch: u8);
    /// A patch may have no modulation or pressure destinations.
    fn expression(&mut self, _lane: diva_domain::ExpressionLane, _value: u16) {}
    fn render(&mut self, out: &mut [[f32; 2]]);
    fn active_voices(&self) -> u32;
    /// Return the current display mask and consume new starts since the
    /// previous render. Each bit refers to a slot in prepared layer order.
    fn take_layer_activity(&mut self) -> Option<(u64, u64)> {
        None
    }
    fn reset(&mut self);
}

#[derive(Clone, Copy, Debug)]
pub struct PatchInfo {
    pub samples: usize,
    pub regions: usize,
    pub layout: Layout,
}

/// Validate a complete collected patch before activating its node.
pub fn inspect_patch(path: &Path) -> Result<PatchInfo, EngineError> {
    Ok(Sampler::load(path, 48_000)?.info)
}

pub struct Sampler {
    voices: native::Synth,
    controls: [u8; 2],
    info: PatchInfo,
}

pub(crate) fn read_bank(path: &Path) -> Result<Bank, EngineError> {
    let root = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(diva_sfz::open(root, path)?)
}

impl Sampler {
    pub fn load(path: &Path, rate: u32) -> Result<Self, EngineError> {
        let invalid = |reason: &str| EngineError::Patch {
            path: path.into(),
            reason: reason.into(),
        };
        if !(8000..=384_000).contains(&rate) {
            return Err(invalid("unsupported sample rate"));
        }
        let bank = read_bank(path)?;
        let info = inspect_files(&bank)?;
        let controls = envelope_controls(&bank.playback)
            .ok_or_else(|| invalid("no two spare controllers for Attack and Release"))?;
        let text = patch_text(&bank.playback, controls);
        let voices = native::Synth::load(&bank.files[0].source, &text, rate, bank.regions)?;
        Ok(Self {
            voices,
            controls,
            info,
        })
    }
}

fn envelope_controls(text: &str) -> Option<[u8; 2]> {
    let mut free = [73, 72]
        .into_iter()
        .chain(20..32)
        .chain(102..120)
        .filter(|cc| !text.contains(&format!("cc{cc}")));
    Some([free.next()?, free.next()?])
}

// Both old scales (300 and 1200 ms) grow by a power of two. This preserves
// the original floating-point envelope products while covering six seconds.
const ENVELOPE_SECONDS: f32 = 9.6;
const ENVELOPE_MS: f32 = ENVELOPE_SECONDS * 1000.;

pub(crate) fn envelope_events(
    [attack, release]: [u8; 2],
    attack_ms: f32,
    release_ms: f32,
) -> [(u8, f32); 2] {
    [
        (attack, (attack_ms / ENVELOPE_MS).clamp(0., 1.)),
        // sfizz treats zero as a 50 ms fade. Use its shortest exponential release.
        (release, release_ms.clamp(6., ENVELOPE_MS) / ENVELOPE_MS),
    ]
}

fn patch_text(text: &str, [attack, release]: [u8; 2]) -> String {
    // Preload sample data off the audio thread. User controls own the two envelope
    // stages at note onset. Preserve velocity layers, looping, mapping and variations.
    let mut result = String::from("<control> hint_ram_based=1\n");
    let stages = format!(
        "ampeg_attack=0 ampeg_release=0 ampeg_attack_oncc{attack}={ENVELOPE_SECONDS} ampeg_release_oncc{release}={ENVELOPE_SECONDS}\n"
    );
    for line in text.lines() {
        if line.starts_with("ampeg_attack")
            || line.starts_with("ampeg_release")
            || line.starts_with("hint_ram_based=")
        {
            continue;
        }
        result.push_str(line);
        result.push('\n');
        if line == "<region>" {
            result.push_str(&stages);
        }
    }
    result
}

fn inspect_files(bank: &Bank) -> Result<PatchInfo, EngineError> {
    let mut samples = 0;
    let mut stereo = bank
        .playback
        .lines()
        .any(|line| line.starts_with("pan=") || line.starts_with("position="));
    for file in bank.files.iter().filter(|f| f.definition.is_none()) {
        samples += 1;
        match channels(&file.source) {
            Ok(1) => (),
            Ok(2) => stereo = true,
            _ => {
                return Err(EngineError::Patch {
                    path: file.source.clone(),
                    reason: "invalid mono or stereo WAV/FLAC sample".into(),
                });
            }
        }
    }
    Ok(PatchInfo {
        samples,
        regions: bank.regions,
        layout: if stereo { Layout::Stereo } else { Layout::Mono },
    })
}

mod audio_file;
use audio_file::channels;
pub(crate) use audio_file::read_recording;
pub use audio_file::{
    RecordingInfo, decode_recording, decode_verified_recording, inspect_recording,
};

impl Instrument for Sampler {
    fn layout(&self) -> Layout {
        self.info.layout
    }
    fn note_on(&mut self, pitch: u8, velocity: u8, attack_ms: f32, release_ms: f32) {
        if pitch > 127
            || !(1..=127).contains(&velocity)
            || !attack_ms.is_finite()
            || !release_ms.is_finite()
        {
            return;
        }
        self.voices.note_on(
            pitch,
            velocity,
            envelope_events(self.controls, attack_ms, release_ms),
        )
    }
    fn note_off(&mut self, pitch: u8) {
        if pitch <= 127 {
            self.voices.note_off(pitch);
        }
    }
    fn expression(&mut self, lane: diva_domain::ExpressionLane, value: u16) {
        if lane.accepts(value) {
            self.voices.expression(lane, value);
        }
    }
    fn render(&mut self, out: &mut [[f32; 2]]) {
        self.voices.render(out)
    }
    fn active_voices(&self) -> u32 {
        self.voices.active_voices()
    }
    fn reset(&mut self) {
        self.voices.reset();
    }
}
