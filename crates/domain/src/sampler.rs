//! An editable Instrument mapping. Layers own recording bindings directly.
use crate::{Controls, Division, Id, Node, NodeKind, Param};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One bit per layer in the live activity report.
pub const MAX_SAMPLE_LAYERS: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SamplerMap {
    pub layers: Vec<SampleLayer>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SampleLoop {
    pub start: u64,
    pub end: u64,
    pub crossfade: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleLayer {
    pub id: Id,
    pub recording: Id,
    pub root: u8,
    /// Inclusive MIDI ranges.
    pub keys: [u8; 2],
    pub velocity: [u8; 2],
    /// Native frames, end exclusive.
    pub start: u64,
    pub end: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_range: Option<SampleLoop>,
    pub controls: Controls,
    /// As on a node, an absent entry keeps the original Free value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sync: BTreeMap<Param, Division>,
}

impl SampleLayer {
    pub const PARAMS: [Param; 4] = [
        Param::Tune,
        Param::LayerGain,
        Param::AmpDecay,
        Param::Sustain,
    ];

    pub(crate) fn defaults() -> Controls {
        Self::PARAMS
            .into_iter()
            .map(|key| (key, key.spec().default))
            .collect()
    }

    pub fn new(recording: Id, frames: u64) -> Self {
        let controls = Self::defaults();
        Self {
            id: Id::new(),
            recording,
            root: 60,
            keys: [0, 127],
            velocity: [1, 127],
            start: 0,
            end: frames,
            loop_range: None,
            sync: crate::timing::default_sync(&controls),
            controls,
        }
    }

    pub fn retarget(&mut self, recording: Id, frames: u64) {
        self.recording = recording;
        self.start = 0;
        self.end = frames;
        self.loop_range = None;
    }

    pub fn matches(&self, pitch: u8, velocity: u8) -> bool {
        (self.keys[0]..=self.keys[1]).contains(&pitch)
            && (self.velocity[0]..=self.velocity[1]).contains(&velocity)
    }

    pub fn valid_region(&self, frames: u64) -> bool {
        self.start < self.end
            && self.end <= frames
            && self.loop_range.is_none_or(|r| {
                self.start <= r.start
                    && r.start < r.end
                    && r.end <= self.end
                    && r.crossfade <= (r.end - r.start) / 2
            })
    }

    /// Structural edits change the prepared processor. Control edits can
    /// replace its automation lanes while held voices keep their state.
    pub fn same_mapping(&self, other: &Self) -> bool {
        self.id == other.id
            && self.recording == other.recording
            && self.root == other.root
            && self.keys == other.keys
            && self.velocity == other.velocity
            && self.start == other.start
            && self.end == other.end
            && self.loop_range == other.loop_range
    }
}

impl Node {
    pub fn sampler(name: impl Into<String>, x: f64, y: f64) -> Self {
        let mut node = Self::new(NodeKind::Instrument, name, x, y);
        node.sampler = Some(SamplerMap::default());
        node
    }

    pub fn layers(&self) -> &[SampleLayer] {
        self.sampler.as_ref().map_or(&[], |sampler| &sampler.layers)
    }

    pub fn layer(&self, id: Id) -> Option<&SampleLayer> {
        self.layers().iter().find(|layer| layer.id == id)
    }

    /// Repeated IDs indicate multiple layers referencing one asset.
    pub fn recording_ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.recordings
            .iter()
            .copied()
            .chain(self.layers().iter().map(|l| l.recording))
            .chain(
                self.impulse_response
                    .iter()
                    .map(|response| response.recording),
            )
    }

    pub fn same_sampler_mapping(&self, other: &Self) -> bool {
        self.sampler.is_some() == other.sampler.is_some()
            && self.layers().len() == other.layers().len()
            && self
                .layers()
                .iter()
                .zip(other.layers())
                .all(|(a, b)| a.same_mapping(b))
    }
}
