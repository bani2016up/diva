//! Local sample preparation and voice ownership. The graph only sees an Instrument.
mod native;
use crate::EngineError;
use diva_sfz::Bank;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Mono,
    Stereo,
}

pub trait Instrument: Send {
    fn layout(&self) -> Layout;
    fn note_on(&mut self, pitch: u8, velocity: u8, attack_ms: f32, release_ms: f32);
    fn note_off(&mut self, pitch: u8);
    fn render(&mut self, out: &mut [[f32; 2]]);
    fn active_voices(&self) -> u32;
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

impl Sampler {
    pub fn load(path: &Path, rate: u32) -> Result<Self, EngineError> {
        let invalid = |reason: &str| EngineError::Patch {
            path: path.into(),
            reason: reason.into(),
        };
        if !(8000..=384_000).contains(&rate) {
            return Err(invalid("unsupported sample rate"));
        }
        let root = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let bank = diva_sfz::open(root, path)?;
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

fn patch_text(text: &str, [attack, release]: [u8; 2]) -> String {
    // Preload sample data off the audio thread. User controls own the two envelope
    // stages at note onset. Preserve velocity layers, looping, mapping and variations.
    let mut result = String::from("<control> hint_ram_based=1\n");
    let stages = format!(
        "ampeg_attack=0 ampeg_release=0 ampeg_attack_oncc{attack}=0.3 ampeg_release_oncc{release}=1.2\n"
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

// sfizz always emits two channels. Distinguish mono material from a true stereo
// source before choosing Diva's equal-power pan or stereo balance law.
fn channels(path: &Path) -> std::io::Result<u16> {
    let mut file = BufReader::new(File::open(path)?);
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    if &header[..4] == b"fLaC" && header[4] & 0x7f == 0 {
        // STREAMINFO stores channel count minus one after its 20-bit sample rate.
        let mut tail = [0; 9];
        file.read_exact(&mut tail)?;
        return Ok(u16::from((tail[8] >> 1) & 7) + 1);
    }
    if &header[..4] == b"RIFF" && &header[8..] == b"WAVE" {
        loop {
            let mut chunk = [0; 8];
            file.read_exact(&mut chunk)?;
            let len = u32::from_le_bytes(chunk[4..].try_into().unwrap());
            if &chunk[..4] == b"fmt " && len >= 16 {
                let mut format = [0; 4];
                file.read_exact(&mut format)?;
                return Ok(u16::from_le_bytes([format[2], format[3]]));
            }
            file.seek(SeekFrom::Current(i64::from(len) + i64::from(len % 2)))?;
        }
    }
    Err(std::io::ErrorKind::InvalidData.into())
}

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
        let [a, r] = self.controls;
        self.voices.note_on(
            pitch,
            velocity,
            [
                (a, (attack_ms / 300.).clamp(0., 1.)),
                // Zero in sfizz 1.2.3 starts a 50 ms linear fade. The shortest
                // exponential release is 6 ms and leaves other voices untouched.
                (r, release_ms.clamp(6., 1200.) / 1200.),
            ],
        )
    }
    fn note_off(&mut self, pitch: u8) {
        if pitch <= 127 {
            self.voices.note_off(pitch);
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
