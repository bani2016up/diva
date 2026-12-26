use crate::{Division, Effect, Id, Param, Patch, Target};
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
pub enum NodeKind {
    Oscillator,
    Lfo,
    AudioPlayer,
    MidiCombiner,
    Arpeggiator,
    Instrument,
    Effect(Effect),
    EnvelopeFollower,
    VstEffect,
    Blender,
    Splitter,
    Master,
    /// Deterministic sources are available only in the registry test build.
    #[cfg(feature = "registry-fixtures")]
    ModulationFixture {
        audio: bool,
        bipolar: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Port {
    Out,
    A,
    B,
    /// Project identity of one native audio output on an Instrument.
    VstBus(Id),
    /// A named MIDI Splitter output is independent of its row position.
    MidiGroup(Id),
    Remainder,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VstBus {
    pub id: Id,
    pub index: u32,
    pub name: String,
    pub channels: u32,
    pub arrangement: u64,
}

impl VstBus {
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            format!("Output {}", self.index + 1)
        } else {
            format!("{} · {}", self.index + 1, self.name)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VstInstrument {
    pub outputs: Vec<VstBus>,
}

/// The native main buses of an Effect. Diva routes a single audio mix in
/// and a single audio mix out. Auxiliary buses remain separate.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VstEffect {
    pub input: VstEffectBus,
    pub output: VstEffectBus,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VstEffectBus {
    pub index: u32,
    pub name: String,
    pub channels: u32,
    pub arrangement: u64,
}

impl VstEffectBus {
    pub(crate) fn valid(&self) -> bool {
        self.index < 128 && matches!((self.channels, self.arrangement), (1, 0x80000) | (2, 3))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Signal {
    Midi,
    Audio,
    Modulation,
}

/// Logical destination of an audio cable. Each role has its own aligned sum.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[repr(u8)]
pub enum AudioInput {
    Program = 0,
    Sidechain = 1,
}

impl AudioInput {
    pub const fn index(self) -> u8 {
        self as u8
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Program => "Program",
            Self::Sidechain => "Sidechain",
        }
    }
}

pub type Controls = BTreeMap<Param, f64>;

const MASTER_CONTROLS: &[Param] = &[
    Param::Volume,
    Param::Limiter,
    Param::LimiterDrive,
    Param::LimiterCeiling,
    Param::LimiterRelease,
];

impl NodeKind {
    pub const fn is_audio_source(self) -> bool {
        matches!(self, Self::Instrument | Self::AudioPlayer)
    }

    pub const fn has_placements(self) -> bool {
        matches!(self, Self::Oscillator | Self::AudioPlayer)
    }

    pub const fn input(self) -> Option<Signal> {
        match self {
            #[cfg(feature = "registry-fixtures")]
            Self::ModulationFixture { audio: false, .. } => None,
            Self::Oscillator | Self::Lfo | Self::AudioPlayer => None,
            Self::MidiCombiner | Self::Arpeggiator | Self::Instrument => Some(Signal::Midi),
            _ => Some(Signal::Audio),
        }
    }

    pub const fn output(self, port: Port) -> Option<Signal> {
        match (self, port) {
            #[cfg(feature = "registry-fixtures")]
            (Self::ModulationFixture { .. }, Port::Out) => Some(Signal::Modulation),
            (Self::EnvelopeFollower | Self::Lfo, Port::Out) => Some(Signal::Modulation),
            (Self::Instrument, Port::VstBus(_)) => Some(Signal::Audio),
            (Self::Splitter, Port::A | Port::B) => Some(Signal::Audio),
            (Self::Oscillator | Self::MidiCombiner | Self::Arpeggiator, Port::Out) => {
                Some(Signal::Midi)
            }
            (
                Self::Instrument
                | Self::AudioPlayer
                | Self::Effect(_)
                | Self::VstEffect
                | Self::Blender,
                Port::Out,
            ) => Some(Signal::Audio),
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
            #[cfg(feature = "registry-fixtures")]
            Self::ModulationFixture { .. } => &[Param::FixtureLevel],
            Self::Oscillator => &[Param::VelocityScale, Param::Mute, Param::Solo],
            Self::Lfo => &[
                Param::LfoRate,
                Param::LfoPhase,
                Param::LfoShape,
                Param::LfoPolarity,
            ],
            Self::Arpeggiator => crate::arpeggiator::CONTROLS,
            Self::AudioPlayer => &[Param::Volume, Param::Pan, Param::Mute, Param::Solo],
            Self::Instrument => &[
                Param::Volume,
                Param::Pan,
                Param::Attack,
                Param::Release,
                Param::Mute,
                Param::Solo,
            ],
            Self::Effect(_) | Self::VstEffect => &[Param::Bypass],
            Self::EnvelopeFollower => &[
                Param::FollowerSensitivity,
                Param::FollowerAttack,
                Param::FollowerRelease,
                Param::FollowerPolarity,
            ],
            Self::Splitter => &[Param::Effect, Param::Bypass],
            Self::Master => MASTER_CONTROLS,
            Self::Blender | Self::MidiCombiner => &[],
        };
        let mut controls: Controls = keys.iter().map(|&key| (key, key.spec().default)).collect();
        for effect in Effect::ALL {
            if self == Self::Effect(effect)
                || (self == Self::Splitter && effect.selector().is_some())
            {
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
        if self.output(port) == Some(Signal::Modulation) {
            controls.insert(Param::Depth, Param::Depth.spec().default);
        } else if self.output(port) == Some(Signal::Audio) {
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

// Keep the original volume-only representation when all limiter controls are
// at their defaults. Musical timing and curves have independent bindings.
fn write_node_controls<S: serde::Serializer>(controls: &Controls, s: S) -> Result<S::Ok, S::Error> {
    let omit_limiter = controls.len() == MASTER_CONTROLS.len()
        && controls.contains_key(&Param::Volume)
        && MASTER_CONTROLS[1..]
            .iter()
            .all(|key| controls.get(key) == Some(&key.spec().default));
    s.collect_map(
        controls
            .iter()
            .filter(|(key, _)| !omit_limiter || **key == Param::Volume),
    )
}

// Fill controls added since the original schema 1 effects shipped.
fn migrate_node_controls(node: &mut Node) {
    let controls = &mut node.controls;
    // Only the original schema-1 Master has a single Volume binding. Partial
    // limiter sets and malformed nodes still fail the exact-key validation.
    if controls.len() == 1 && controls.contains_key(&Param::Volume) {
        controls.extend(
            MASTER_CONTROLS[1..]
                .iter()
                .map(|&key| (key, key.spec().default)),
        );
    }
    // Older EQ and Splitter nodes use the original fixed 5 kHz shelf.
    if controls.contains_key(&Param::HighShelf) {
        controls
            .entry(Param::ShelfFrequency)
            .or_insert(Param::ShelfFrequency.spec().default);
    }
    if controls.contains_key(&Param::Threshold) {
        // Missing sync entries preserve the original fixed millisecond times.
        for &key in &Effect::Compressor.params()[2..] {
            controls.entry(key).or_insert(key.spec().default);
        }
    }
    if controls.contains_key(&Param::Time) && controls.contains_key(&Param::Feedback) {
        // The original keys identify Delay controls even in a legacy Splitter.
        for &key in &Effect::Delay.params()[2..] {
            controls.entry(key).or_insert(key.spec().default);
        }
    }
    if controls.contains_key(&Param::SaturatorMix) {
        for &key in &Effect::Saturator.params()[2..] {
            controls.entry(key).or_insert(key.spec().default);
        }
    }
    if controls.contains_key(&Param::Effect) {
        // Original schema-1 keys remain required. Add only settings belonging
        // to choices introduced after the original five shipped.
        for effect in &Effect::SPLITTER[5..] {
            for &key in effect.params() {
                if let std::collections::btree_map::Entry::Vacant(slot) = controls.entry(key) {
                    slot.insert(NodeKind::Splitter.control_default(key));
                    // New controls start in Sync even when added to a legacy
                    // Splitter. A stored absence still records an explicit Free choice.
                    if (matches!(effect, Effect::MultibandDynamics | Effect::Phaser)
                        || effect.flanger_keys().is_some())
                        && let Some(timing) = key.timing()
                    {
                        node.sync.entry(key).or_insert(timing.default);
                    }
                }
            }
        }
    }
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
#[serde(remote = "Self")]
pub struct Node {
    pub id: Id,
    pub name: String,
    pub kind: NodeKind,
    pub patch: Option<Patch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler: Option<crate::SamplerMap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synth: Option<crate::SynthPreset>,
    #[serde(
        default,
        rename = "impulseResponse",
        skip_serializing_if = "Option::is_none"
    )]
    pub impulse_response: Option<crate::ImpulseResponse>,
    #[serde(
        default,
        rename = "vstInstrument",
        skip_serializing_if = "Option::is_none"
    )]
    pub vst_instrument: Option<VstInstrument>,
    #[serde(
        default,
        rename = "vstParameters",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub vst_parameters: BTreeMap<u32, crate::VstParameter>,
    #[serde(default, rename = "vstEffect", skip_serializing_if = "Option::is_none")]
    pub vst_effect: Option<Box<VstEffect>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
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
    #[serde(serialize_with = "write_node_controls")]
    pub controls: Controls,
    /// A missing entry selects the original physical control, including every legacy project.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sync: BTreeMap<Param, Division>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<EqBand>,
    pub x: f64,
    pub y: f64,
    pub color: u8,
    #[serde(
        default,
        rename = "midiSplit",
        skip_serializing_if = "crate::MidiSplit::is_default"
    )]
    pub midi_split: crate::MidiSplit,
}

impl Serialize for Node {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Node::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut node = Node::deserialize(deserializer)?;
        migrate_node_controls(&mut node);
        Ok(node)
    }
}

impl Node {
    pub fn is_vst_hosted(&self) -> bool {
        self.vst_instrument.is_some() || self.vst_effect.is_some()
    }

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

    pub fn vst_bus(&self, port: Port) -> Option<&VstBus> {
        let Port::VstBus(id) = port else { return None };
        self.vst_instrument
            .as_ref()?
            .outputs
            .iter()
            .find(|output| output.id == id)
    }

    pub fn input(&self) -> Option<Signal> {
        if self.midi_split.enabled {
            Some(Signal::Midi)
        } else {
            self.kind.input()
        }
    }

    /// Check the port against the node's signal mode, even when it is disconnected.
    pub fn audio_input(&self, index: u8) -> Option<AudioInput> {
        if self.input() != Some(Signal::Audio) {
            return None;
        }
        match index {
            0 => Some(AudioInput::Program),
            1 if self.kind == NodeKind::Splitter
                || matches!(self.kind, NodeKind::Effect(fx) if fx.uses_sidechain()) =>
            {
                Some(AudioInput::Sidechain)
            }
            _ => None,
        }
    }

    pub fn audio_input_label(&self, index: u8) -> Option<&'static str> {
        let input = self.audio_input(index)?;
        Some(match (self.kind, input) {
            (NodeKind::Effect(Effect::Vocoder), AudioInput::Program) => "Carrier",
            (NodeKind::Effect(Effect::Vocoder), AudioInput::Sidechain) => "Modulator",
            (_, input) => input.label(),
        })
    }

    pub fn emits_midi(&self) -> bool {
        self.midi_split.enabled || self.output(Port::Out) == Some(Signal::Midi)
    }

    /// Check membership on the actual node, including disconnected outputs.
    pub fn output(&self, port: Port) -> Option<Signal> {
        if self.midi_split.enabled {
            return match port {
                Port::Remainder => Some(Signal::Midi),
                Port::MidiGroup(id) if self.midi_split.groups.iter().any(|g| g.id == id) => {
                    Some(Signal::Midi)
                }
                _ => None,
            };
        }
        if self.vst_instrument.is_some() {
            return self.vst_bus(port).map(|_| Signal::Audio);
        }
        if matches!(port, Port::VstBus(_)) {
            return None;
        }
        self.kind.output(port)
    }

    pub fn output_ports(&self) -> impl Iterator<Item = Port> + '_ {
        [Port::Out, Port::A, Port::B]
            .into_iter()
            .filter(|&port| self.output(port).is_some())
            .chain(
                self.midi_split
                    .groups
                    .iter()
                    .filter(|_| self.midi_split.enabled)
                    .map(|g| Port::MidiGroup(g.id)),
            )
            .chain(self.midi_split.enabled.then_some(Port::Remainder))
            .chain(
                self.vst_instrument
                    .iter()
                    .flat_map(|v| v.outputs.iter().map(|bus| Port::VstBus(bus.id))),
            )
    }

    pub(crate) fn expected_controls(&self) -> Controls {
        if self.legacy_arpeggiator() {
            return [(Param::Direction, 0.), (Param::Bypass, 0.)].into();
        }
        let mut controls = self.kind.controls();
        if let Some(preset) = self.synth {
            controls.extend(preset.controls());
        }
        if self.vst_instrument.is_some() {
            controls.remove(&Param::Attack);
            controls.remove(&Param::Release);
        }
        controls
    }

    /// Discover every automatable target, including inactive Splitter settings.
    pub fn targets(&self) -> impl Iterator<Item = Target> + '_ {
        let fixed = self.controls.keys().map(|&key| Target::Node(self.id, key));
        let bands = self.bands.iter().flat_map(|band| {
            band.controls
                .keys()
                .map(|&key| Target::Band(self.id, band.id, key))
        });
        let hosted = self
            .vst_parameters
            .iter()
            .filter(|(_, param)| param.automatable)
            .map(|(&key, _)| Target::Vst3(self.id, key));
        fixed
            .chain(bands)
            .chain(self.layers().iter().flat_map(|layer| {
                layer
                    .controls
                    .keys()
                    .map(|&key| Target::Layer(self.id, layer.id, key))
            }))
            .chain(hosted)
    }

    pub fn new(kind: NodeKind, name: impl Into<String>, x: f64, y: f64) -> Self {
        let controls = kind.controls();
        let sync = crate::timing::default_sync(&controls);
        Self {
            id: Id::new(),
            name: name.into(),
            kind,
            patch: None,
            sampler: None,
            synth: None,
            impulse_response: None,
            vst_instrument: None,
            vst_parameters: BTreeMap::new(),
            vst_effect: None,
            disabled: false,
            recordings: Vec::new(),
            audio_loops: BTreeMap::new(),
            audio_warps: BTreeMap::new(),
            controls,
            sync,
            bands: Vec::new(),
            x,
            y,
            color: 0,
            midi_split: Default::default(),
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
    /// Index into the destination node’s MIDI sockets or `AudioInput` roles.
    pub input: u8,
    /// A named parameter input replaces the numbered socket for Modulation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    pub controls: Controls,
    pub display: Option<SignalDisplay>,
}

impl Connection {
    pub fn modulation(from: &Node, to: &Node, target: Target, depth: f64) -> Self {
        let mut cable = Self::new(from, Port::Out, to, 0);
        cable.target = Some(target);
        cable.controls.insert(Param::Depth, depth);
        cable
    }

    pub fn new(from: &Node, port: Port, to: &Node, input: u8) -> Self {
        Self {
            id: Id::new(),
            from: from.id,
            port,
            to: to.id,
            input,
            target: None,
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
