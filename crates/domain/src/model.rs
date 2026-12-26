use crate::{
    AudioPlacement, Connection, Curve, Division, Error, Group, LoopRange, Meter, Metronome, Mode,
    Node, NodeKind, Pattern, Placement, PlacementWindow, Rhythm, Scale, Target, Time,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Id(Uuid);

impl Id {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub(crate) const fn fixed(value: u128) -> Self {
        Self(Uuid::from_u128(value))
    }
}

impl Default for Id {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Two Instruments can reference one definition while retaining separate voices.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "implementation", rename = "sfizz")]
pub struct Patch {
    pub id: Id,
    pub bank: String,
    pub version: String,
    pub definition: Id,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AssetKind {
    Definition,
    Include,
    Sample,
    /// Standalone audio referenced directly by consuming nodes.
    Recording,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: Id,
    pub kind: AssetKind,
    pub path: String,
    pub bytes: u64,
    pub checksum: String,
    pub patches: Vec<Id>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    pub kind: String,
    pub product_id: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub nodes: Vec<Id>,
    pub state: Option<String>,
}

/// The portable document. Only drafts are mutable outside the command dispatcher.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub format: String,
    pub schema_version: u32,
    pub id: Id,
    pub name: String,
    pub length: Time,
    pub bpm: f64,
    pub meter: Meter,
    pub loop_range: LoopRange,
    pub scale: Scale,
    pub metronome: Metronome,
    pub nodes: Vec<Node>,
    pub connections: Vec<Connection>,
    pub groups: Vec<Group>,
    pub patterns: Vec<Pattern>,
    pub placements: Vec<Placement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_placements: Vec<AudioPlacement>,
    pub curves: Vec<Curve>,
    pub assets: Vec<Asset>,
    pub requirements: Vec<Requirement>,
    pub instrument_ordinal: u64,
}

#[cfg(feature = "test-placement-comparisons")]
thread_local! {
    static PLACEMENT_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count placement ID comparisons on this test thread during a single draw.
#[cfg(feature = "test-placement-comparisons")]
#[doc(hidden)]
pub fn count_placement_comparisons<T>(draw: impl FnOnce() -> T) -> (T, usize) {
    let before = PLACEMENT_COMPARISONS.get();
    let result = draw();
    (result, PLACEMENT_COMPARISONS.get() - before)
}

#[inline]
fn placement_id_matches(candidate: Id, requested: Id) -> bool {
    #[cfg(feature = "test-placement-comparisons")]
    PLACEMENT_COMPARISONS.set(PLACEMENT_COMPARISONS.get() + 1);
    candidate == requested
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        let length = Time::bars(32);
        Self {
            format: "Diva".into(),
            schema_version: 1,
            id: Id::new(),
            name: name.into(),
            length,
            bpm: 124.,
            meter: Meter {
                beats: 4,
                denominator: 4,
            },
            loop_range: LoopRange {
                enabled: false,
                start: Time::ZERO,
                end: length,
            },
            scale: Scale {
                enabled: false,
                root: 9,
                mode: Mode::Minor,
            },
            metronome: Metronome {
                enabled: false,
                rhythm: Rhythm::Auto,
            },
            nodes: vec![Node::new(NodeKind::Master, "Master", 1860., 396.5)],
            connections: Vec::new(),
            groups: Vec::new(),
            patterns: Vec::new(),
            placements: Vec::new(),
            audio_placements: Vec::new(),
            curves: Vec::new(),
            assets: Vec::new(),
            requirements: Vec::new(),
            instrument_ordinal: 0,
        }
    }

    /// Validated projects always have exactly one Master.
    pub fn master(&self) -> &Node {
        self.nodes
            .iter()
            .find(|node| node.kind == NodeKind::Master)
            .expect("a validated project has a Master")
    }

    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// A legacy requirement without a hosted node still needs resolution.
    pub fn vst_node(&self, requirement: &Requirement) -> Option<&Node> {
        let [id] = requirement.nodes.as_slice() else {
            return None;
        };
        self.node(*id)
            .filter(|n| requirement.kind == "VST3" && n.is_vst_hosted())
    }

    pub fn vst_requirement(&self, node: Id) -> Option<&Requirement> {
        self.requirements
            .iter()
            .find(|r| r.kind == "VST3" && r.nodes == [node])
    }

    pub fn connection(&self, id: Id) -> Option<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
    }

    pub fn group(&self, id: Id) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn placement(&self, id: Id) -> Option<&Placement> {
        self.placements
            .iter()
            .find(|p| placement_id_matches(p.id, id))
    }

    pub fn audio_placement(&self, id: Id) -> Option<&AudioPlacement> {
        self.audio_placements
            .iter()
            .find(|p| placement_id_matches(p.id, id))
    }

    pub fn placement_windows(&self) -> impl Iterator<Item = PlacementWindow> + '_ {
        self.placements
            .iter()
            .map(|p| PlacementWindow {
                id: p.id,
                node: p.oscillator,
                start: p.start,
                duration: p.duration,
            })
            .chain(self.audio_placements.iter().map(|p| PlacementWindow {
                id: p.id,
                node: p.player,
                start: p.start,
                duration: p.duration,
            }))
    }

    pub fn placement_window(&self, id: Id) -> Option<PlacementWindow> {
        self.placement_windows()
            .find(|p| placement_id_matches(p.id, id))
    }

    pub fn seconds_per_bar(&self) -> f64 {
        240. * f64::from(self.meter.beats) / (self.bpm * f64::from(self.meter.denominator))
    }

    /// Exact seconds per bar for converting between musical and source time.
    /// The stored tempo uses a 53-bit significand and at most 48 fraction bits.
    pub fn seconds_per_bar_ratio(&self) -> Result<(u128, u128), Error> {
        self.bar_ratio_at(self.bpm)
    }

    /// Source seconds consumed in one song bar. With Warp this depends
    /// only on the source tempo and the meter, even after a tempo edit.
    pub fn recording_bar_ratio(&self, player: &Node, take: Id) -> Result<(u128, u128), Error> {
        self.bar_ratio_at(player.active_warp(take).map_or(self.bpm, |w| w.source_bpm))
    }

    fn bar_ratio_at(&self, bpm: f64) -> Result<(u128, u128), Error> {
        if !(40.0..=240.0).contains(&bpm) || self.meter.beats == 0 || self.meter.denominator == 0 {
            return Err(Error::Invalid("Invalid tempo or meter"));
        }
        let bits = bpm.to_bits();
        let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
        let exponent = 1075 - (bits >> 52);
        Ok((
            (240 * u128::from(self.meter.beats)) << exponent,
            u128::from(self.meter.denominator) * u128::from(mantissa),
        ))
    }

    pub fn pattern(&self, id: Id) -> Option<&Pattern> {
        self.patterns.iter().find(|pattern| pattern.id == id)
    }

    pub fn curve(&self, target: Target) -> Option<&Curve> {
        self.curves.iter().find(|curve| curve.target == target)
    }

    fn stored_control(&self, target: Target) -> Option<(f64, Option<Division>)> {
        let (controls, sync) = match target {
            Target::Node(id, _) => {
                let node = self.node(id)?;
                (&node.controls, Some(&node.sync))
            }
            Target::Layer(id, layer, _) => {
                let layer = self.node(id)?.layer(layer)?;
                (&layer.controls, Some(&layer.sync))
            }
            Target::Vst3(..) => return self.vst_parameter(target).map(|p| (p.value, None)),
            Target::Connection(id, _) => (&self.connection(id)?.controls, None),
            Target::Band(id, band, _) => (
                &self.node(id)?.bands.iter().find(|b| b.id == band)?.controls,
                None,
            ),
        };
        let key = target.param();
        Some((
            *controls.get(&key)?,
            sync.and_then(|m| m.get(&key)).copied(),
        ))
    }

    pub fn base_division(&self, target: Target) -> Option<Division> {
        self.stored_control(target)?.1
    }

    pub fn vst_parameter(&self, target: Target) -> Option<&crate::VstParameter> {
        let Target::Vst3(node, parameter) = target else {
            return None;
        };
        self.node(node)?.vst_parameters.get(&parameter)
    }

    /// The pre-automation value in the curve's units.
    pub fn base(&self, target: Target) -> Option<f64> {
        let (free, division) = self.stored_control(target)?;
        Some(division.map_or(free, Division::fraction))
    }

    pub fn synced(&self, target: Target) -> bool {
        if target.param().timing().is_none() {
            return false;
        }
        match self.curve(target) {
            Some(curve) if curve.override_value.is_some() => curve.override_synced,
            Some(curve) => curve.synced,
            None => self.base_division(target).is_some(),
        }
    }

    pub fn division(&self, target: Target, time: Time) -> Option<Division> {
        if !self.synced(target) {
            return None;
        }
        target
            .param()
            .sync_division(self.control_value(target, time)?)
    }

    /// The editor reads whole-note fractions in Sync, physical units otherwise.
    pub fn control_value(&self, target: Target, time: Time) -> Option<f64> {
        self.curve(target)
            .map(|curve| curve.value(time))
            .or_else(|| self.base(target))
    }

    /// Always return processor units, including for tempo-synced controls.
    pub fn value(&self, target: Target, time: Time) -> Option<f64> {
        let raw = self.control_value(target, time)?;
        target.param().physical(raw, self.synced(target), self.bpm)
    }

    pub fn active_placement(&self, oscillator: Id, time: Time) -> Option<&Placement> {
        self.placements.iter().find(|slice| {
            slice.oscillator == oscillator && slice.start <= time && time < slice.end()
        })
    }

    pub fn selection_span(&self, ids: &[Id]) -> Option<(Time, Time)> {
        let first = self.placement_window(*ids.first()?)?;
        ids[1..]
            .iter()
            .try_fold((first.start, first.end()), |(start, end), &id| {
                let placement = self.placement_window(id)?;
                Some((start.min(placement.start), end.max(placement.end())))
            })
    }

    pub fn uses(&self, pattern: Id) -> usize {
        self.placements
            .iter()
            .filter(|p| p.pattern == pattern)
            .count()
    }

    pub fn next_pattern_name(&self) -> String {
        let mut serial = self.patterns.len() + 1;
        loop {
            let candidate = format!("MIDI {serial}");
            if self
                .patterns
                .iter()
                .all(|pattern| pattern.name != candidate)
            {
                return candidate;
            }
            serial += 1;
        }
    }
}
