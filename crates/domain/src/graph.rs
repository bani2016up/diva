use crate::{Division, Id, Param, Patch, Target};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Project swatches in creation order, independent of UI theme colors.
pub const PALETTE: [u32; 32] = [
    0xAF52FF, 0x18F58A, 0xFF7700, 0x1A9FFF, 0xFF389E, 0xFFDA00, 0x00E4FF, 0xFF5144, 0xC781FF,
    0x65FDAA, 0xFF9947, 0x65BBFF, 0xFF76B6, 0xFFE65E, 0x61EBFF, 0xFF7B71, 0xD8AAFF, 0xA2F6CC,
    0xFFBF8B, 0x9DD4FF, 0xFFA4D2, 0xFFF096, 0x9FF3FF, 0xFFAAA2, 0x9853D4, 0x12BB74, 0xE46100,
    0x3184DB, 0xE53E8D, 0xDCB024, 0x18BACA, 0xE34B40,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Eq,
    Reverb,
    Delay,
    Compressor,
    Saturator,
}

impl Effect {
    pub const ALL: [Self; 5] = [
        Self::Eq,
        Self::Reverb,
        Self::Delay,
        Self::Compressor,
        Self::Saturator,
    ];

    /// Selectable processor ownership excludes the node's Bypass and selector.
    pub fn owns(self, target: Target) -> bool {
        match target {
            Target::Node(_, key) => self.params().contains(&key),
            Target::Band(_, _, key) => self == Self::Eq && EqBand::PARAMS.contains(&key),
            Target::Connection(..) => false,
        }
    }

    /// Fixed controls in editor order. Processors read them by name.
    pub const fn params(self) -> &'static [Param] {
        match self {
            Self::Eq => &[Param::LowCut, Param::HighShelf, Param::ShelfFrequency],
            Self::Reverb => &[Param::Decay, Param::ReverbMix],
            Self::Delay => &[Param::Time, Param::Feedback],
            Self::Compressor => &[Param::Threshold, Param::Ratio],
            Self::Saturator => &[Param::Drive, Param::SaturatorMix],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Oscillator,
    AudioPlayer,
    MidiCombiner,
    Arpeggiator,
    Instrument,
    Effect(Effect),
    Blender,
    Splitter,
    Master,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Port {
    Out,
    A,
    B,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Signal {
    Midi,
    Audio,
}

pub type Controls = BTreeMap<Param, f64>;

impl NodeKind {
    pub const fn is_audio_source(self) -> bool {
        matches!(self, Self::Instrument | Self::AudioPlayer)
    }

    pub const fn has_placements(self) -> bool {
        matches!(self, Self::Oscillator | Self::AudioPlayer)
    }

    pub const fn input(self) -> Option<Signal> {
        match self {
            Self::Oscillator | Self::AudioPlayer => None,
            Self::MidiCombiner | Self::Arpeggiator | Self::Instrument => Some(Signal::Midi),
            _ => Some(Signal::Audio),
        }
    }

    pub const fn output(self, port: Port) -> Option<Signal> {
        match (self, port) {
            (Self::Splitter, Port::A | Port::B) => Some(Signal::Audio),
            (Self::Oscillator | Self::MidiCombiner | Self::Arpeggiator, Port::Out) => {
                Some(Signal::Midi)
            }
            (Self::Instrument | Self::AudioPlayer | Self::Effect(_) | Self::Blender, Port::Out) => {
                Some(Signal::Audio)
            }
            _ => None,
        }
    }

    pub fn control_default(self, key: Param) -> f64 {
        match (self, key) {
            (Self::Splitter, Param::LowCut) => 90.,
            (Self::Splitter, Param::HighShelf) => 0.,
            _ => key.spec().default,
        }
    }

    pub(crate) fn controls(self) -> Controls {
        let keys: &[Param] = match self {
            Self::Oscillator => &[Param::VelocityScale, Param::Mute, Param::Solo],
            Self::Arpeggiator => &[Param::Direction, Param::Bypass],
            Self::AudioPlayer => &[Param::Volume, Param::Pan, Param::Mute, Param::Solo],
            Self::Instrument => &[
                Param::Volume,
                Param::Pan,
                Param::Attack,
                Param::Release,
                Param::Mute,
                Param::Solo,
            ],
            Self::Effect(_) => &[Param::Bypass],
            Self::Splitter => &[Param::Effect, Param::Bypass],
            Self::Master => &[Param::Volume],
            Self::Blender | Self::MidiCombiner => &[],
        };
        let mut controls: Controls = keys.iter().map(|&key| (key, key.spec().default)).collect();
        for effect in Effect::ALL {
            if self == Self::Effect(effect) || self == Self::Splitter {
                controls.extend(
                    effect
                        .params()
                        .iter()
                        .map(|&p| (p, self.control_default(p))),
                );
            }
        }
        controls
    }

    pub(crate) fn sends(self, port: Port) -> Controls {
        let mut controls = Controls::new();
        if self.output(port) == Some(Signal::Audio) {
            controls.insert(Param::Send, Param::Send.spec().default);
            if self.is_audio_source() {
                controls.insert(Param::Tap, Param::Tap.spec().default);
            }
        }
        controls
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub id: Id,
    pub controls: Controls,
}

impl EqBand {
    pub const PARAMS: &'static [Param] = &[Param::Frequency, Param::Gain];

    pub(crate) fn defaults() -> Controls {
        Self::PARAMS
            .iter()
            .map(|&p| (p, p.spec().default))
            .collect()
    }
}

impl Default for EqBand {
    fn default() -> Self {
        Self {
            id: Id::new(),
            controls: Self::defaults(),
        }
    }
}

// Older schema 1 EQ and Splitter nodes use the original fixed 5 kHz shelf.
fn read_node_controls<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Controls, D::Error> {
    let mut controls = Controls::deserialize(d)?;
    if controls.contains_key(&Param::HighShelf) {
        controls
            .entry(Param::ShelfFrequency)
            .or_insert(Param::ShelfFrequency.spec().default);
    }
    Ok(controls)
}

/// Source frame limits are independent of project tempo and output sample rate.
/// A binding is local to one Audio Player and one of its collected recordings.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AudioLoop {
    pub enabled: bool,
    pub start: u64,
    pub end: u64,
    pub smooth: bool,
}

impl AudioLoop {
    pub fn whole(frames: u64) -> Self {
        Self {
            enabled: false,
            start: 0,
            end: frames,
            smooth: false,
        }
    }
}

/// One constant-tempo map for all uses of a recording on this player.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioWarp {
    pub enabled: bool,
    pub source_bpm: f64,
    /// Absolute frame of beat one at the recording's native rate.
    pub first_beat: u64,
}

impl AudioWarp {
    /// A loop that excludes the downbeat starts at In. Editing the loop
    /// never mutates the downbeat remembered for the recording.
    pub fn first_frame(self, cycle: Option<AudioLoop>) -> u64 {
        match cycle {
            Some(r) if r.enabled && !(r.start..r.end).contains(&self.first_beat) => r.start,
            _ => self.first_beat,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: Id,
    pub name: String,
    pub kind: NodeKind,
    pub patch: Option<Patch>,
    /// Project-owned recording IDs loaded by this node. Playback settings stay on the consumer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recordings: Vec<Id>,
    #[serde(
        default,
        rename = "audioLoops",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub audio_loops: BTreeMap<Id, AudioLoop>,
    #[serde(
        default,
        rename = "audioWarps",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub audio_warps: BTreeMap<Id, AudioWarp>,
    #[serde(deserialize_with = "read_node_controls")]
    pub controls: Controls,
    /// A missing entry selects the original physical control, including every legacy project.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sync: BTreeMap<Param, Division>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<EqBand>,
    pub x: f64,
    pub y: f64,
    pub color: u8,
}

impl Node {
    pub fn active_warp(&self, recording: Id) -> Option<AudioWarp> {
        self.audio_warps
            .get(&recording)
            .copied()
            .filter(|w| w.enabled)
    }

    pub fn active_loop(&self, recording: Id) -> Option<AudioLoop> {
        self.audio_loops
            .get(&recording)
            .copied()
            .filter(|r| r.enabled)
    }

    /// Discover every automatable target, including inactive Splitter settings.
    pub fn targets(&self) -> impl Iterator<Item = Target> + '_ {
        let fixed = self.controls.keys().map(|&key| Target::Node(self.id, key));
        fixed.chain(self.bands.iter().flat_map(|band| {
            band.controls
                .keys()
                .map(|&key| Target::Band(self.id, band.id, key))
        }))
    }

    pub fn new(kind: NodeKind, name: impl Into<String>, x: f64, y: f64) -> Self {
        let controls = kind.controls();
        let sync = controls
            .keys()
            .filter_map(|&key| Some((key, key.timing()?.default)))
            .collect();
        Self {
            id: Id::new(),
            name: name.into(),
            kind,
            patch: None,
            recordings: Vec::new(),
            audio_loops: BTreeMap::new(),
            audio_warps: BTreeMap::new(),
            controls,
            sync,
            bands: Vec::new(),
            x,
            y,
            color: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SignalDisplay {
    SpectrumPeak,
    Spectrum,
    Peak,
    Wire,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: Id,
    pub from: Id,
    pub port: Port,
    pub to: Id,
    /// MIDI Combiner has inputs 0 and 1. Summing nodes share one input, numbered 0.
    pub input: u8,
    pub controls: Controls,
    pub display: Option<SignalDisplay>,
}

impl Connection {
    pub fn new(from: &Node, port: Port, to: &Node, input: u8) -> Self {
        Self {
            id: Id::new(),
            from: from.id,
            port,
            to: to.id,
            input,
            controls: from.kind.sends(port),
            display: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: Id,
    pub name: String,
    pub color: u8,
    pub members: Vec<Id>,
    pub right: f64,
    pub bottom: f64,
}

impl Group {
    pub fn new(name: impl Into<String>, color: u8, members: Vec<Id>) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            color,
            members,
            right: 0.,
            bottom: 0.,
        }
    }
}
