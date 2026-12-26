use crate::{
    AssetKind, Controls, Division, Effect, EqBand, Id, NodeKind, PALETTE, Project, Signal, Time,
    TimeError,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Unknown {0} {1}")]
    Missing(&'static str, Id),
    #[error("Duplicate project identity {0}")]
    Duplicate(Id),
    #[error("{0}")]
    Routing(String),
    #[error(transparent)]
    Time(#[from] TimeError),
}

type Check = Result<(), Error>;

fn require(valid: bool, message: &'static str) -> Check {
    valid.then_some(()).ok_or(Error::Invalid(message))
}

fn unique<T: Eq + std::hash::Hash>(entries: &[T]) -> bool {
    entries.iter().collect::<HashSet<_>>().len() == entries.len()
}

fn controls(actual: &Controls, expected: Controls) -> Check {
    require(
        actual.keys().eq(expected.keys()),
        "Unexpected or missing parameter binding",
    )?;
    require(
        actual
            .iter()
            .all(|(param, &value)| param.spec().accepts(value)),
        "A musical control is outside its registered range",
    )
}

fn timing(controls: &Controls, sync: &BTreeMap<crate::Param, Division>) -> Check {
    require(
        sync.iter().all(|(key, division)| {
            controls.contains_key(key) && key.sync_divisions().contains(division)
        }),
        "Unexpected tempo-synced parameter",
    )
}

fn disjoint<K: Ord>(slices: &mut [(K, Time, Time)], message: &'static str) -> Check {
    slices.sort_unstable();
    require(
        slices
            .windows(2)
            .all(|pair| pair[0].0 != pair[1].0 || pair[0].2 <= pair[1].1),
        message,
    )
}

impl Project {
    pub fn validate(&self) -> Check {
        self.validated_ids().map(|_| ())
    }

    pub(crate) fn validated_ids(&self) -> Result<HashSet<Id>, Error> {
        require(
            self.format == "Diva" && self.schema_version == 1,
            "Unsupported Diva project format or schema version",
        )?;
        require(!self.name.trim().is_empty(), "Enter a project name")?;
        require(
            self.length > Time::ZERO && self.length.den() == 1,
            "A song needs a positive whole-bar length",
        )?;
        require(
            (40.0..=240.0).contains(&self.bpm),
            "Set tempo between 40 and 240 BPM",
        )?;
        require(
            self.meter.beats > 0 && matches!(self.meter.denominator, 4 | 8),
            "Use a positive meter in quarters or eighths",
        )?;
        require(self.scale.root < 12, "Invalid scale root")?;
        let range = self.loop_range;
        require(
            range.start >= Time::ZERO && range.start < range.end && range.end <= self.length,
            "Loop bounds must form a positive range in the song",
        )?;
        range.end.checked_sub(range.start)?;

        let mut ids = HashSet::new();
        let mut add = |id| {
            if ids.insert(id) {
                Ok(())
            } else {
                Err(Error::Duplicate(id))
            }
        };
        add(self.id)?;
        for node in &self.nodes {
            add(node.id)?;
            require(
                node.vst_parameters.is_empty() || node.is_vst_hosted(),
                "VST3 bindings require a hosted node",
            )?;
            require(
                node.vst_parameters.len() <= 4096
                    && node.vst_parameters.values().all(|p| {
                        (0. ..=1.).contains(&p.value)
                            && (0. ..=1.).contains(&p.default)
                            && p.name.len() <= 512
                            && p.units.len() <= 512
                            && p.steps <= i32::MAX as u32
                    }),
                "Invalid VST3 parameter binding",
            )?;
            for layer in node.layers() {
                add(layer.id)?;
            }
            for group in &node.midi_split.groups {
                add(group.id)?;
            }
            if let Some(instrument) = &node.vst_instrument {
                for output in &instrument.outputs {
                    add(output.id)?;
                }
            }
            for band in &node.bands {
                add(band.id)?;
            }
        }
        for cable in &self.connections {
            add(cable.id)?;
        }
        for group in &self.groups {
            add(group.id)?;
        }
        for pattern in &self.patterns {
            add(pattern.id)?;
            for note in &pattern.notes {
                add(note.id)?;
            }
        }
        for placement in self.placement_windows() {
            add(placement.id)?;
        }
        for curve in &self.curves {
            add(curve.id)?;
            for (index, point) in curve.points.iter().enumerate() {
                require(
                    point.bend == 0.
                        || ((-1.0..=1.0).contains(&point.bend)
                            && !curve.stepped()
                            && curve
                                .points
                                .get(index + 1)
                                .is_some_and(|next| next.time > point.time)),
                    "Use a bend between −1 and 1 on a continuous segment with positive duration",
                )?;
                if let Some(source) = &point.source {
                    let spec = curve.target.param().spec();
                    require(
                        !curve.stepped()
                            && source.start >= Time::ZERO
                            && source.end <= self.length
                            && spec.accepts(source.from)
                            && spec.accepts(source.to)
                            && (-1.0..=1.0).contains(&source.bend)
                            && curve
                                .points
                                .get(index + 1)
                                .is_some_and(|next| source.matches(point, next)),
                        "Clipped automation must agree with the original segment",
                    )?;
                }
                add(point.id)?;
            }
        }
        for asset in &self.assets {
            add(asset.id)?;
        }

        self.validate_graph()?;
        self.validate_arrangement()?;
        self.validate_curves()?;
        self.validate_dependencies(&mut ids)?;
        Ok(ids)
    }

    fn validate_graph(&self) -> Check {
        let masters = self
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Master)
            .count();
        require(masters == 1, "A project must contain exactly one Master")?;
        for node in &self.nodes {
            require(!node.name.trim().is_empty(), "Enter a node name")?;
            require(
                node.x.is_finite() && node.y.is_finite(),
                "Invalid canvas position",
            )?;
            require((node.color as usize) < PALETTE.len(), "Unknown node color")?;
            require(
                node.kind == NodeKind::Instrument || node.patch.is_none(),
                "Only Instruments can load patches",
            )?;
            require(
                !node.disabled || node.is_vst_hosted(),
                "Only hosted nodes can be disabled",
            )?;
            if let Some(instrument) = &node.vst_instrument {
                require(
                    node.kind == NodeKind::Instrument
                        && node.patch.is_none()
                        && node.recordings.is_empty(),
                    "A VST3 Instrument cannot also load local sounds",
                )?;
                require(
                    (1..=128).contains(&instrument.outputs.len())
                        && instrument.outputs.iter().enumerate().all(|(index, bus)| {
                            bus.index as usize == index
                                && matches!(bus.channels, 1 | 2)
                                && bus.arrangement.count_ones() == bus.channels
                        }),
                    "Invalid VST3 output indices or channel layout",
                )?;
            }
            require(
                (node.kind == NodeKind::VstEffect) == node.vst_effect.is_some(),
                "A VST3 Effect needs a dedicated main input and output",
            )?;
            if let Some(effect) = &node.vst_effect {
                require(
                    effect.input.valid() && effect.output.valid(),
                    "Invalid VST3 Effect main bus layout",
                )?;
            }
            if node.is_vst_hosted() {
                let mut requirements = self
                    .requirements
                    .iter()
                    .filter(|r| r.kind == "VST3" && r.nodes.contains(&node.id));
                require(
                    requirements.next().is_some_and(|r| r.nodes == [node.id])
                        && requirements.next().is_none(),
                    "A hosted VST3 needs one instance requirement",
                )?;
            }
            for (&take, region) in &node.audio_loops {
                require(
                    node.kind == NodeKind::AudioPlayer && node.recordings.contains(&take),
                    "A loop belongs to a recording on this Audio Player",
                )?;
                require(
                    region.start < region.end,
                    "The loop end must follow the start",
                )?;
            }
            if let Some(response) = node.impulse_response {
                require(
                    node.kind == NodeKind::Effect(crate::Effect::ConvolutionReverb)
                        && response.valid(),
                    "Invalid Convolution Reverb response",
                )?;
            }
            if node.synth.is_some() {
                require(
                    node.kind == NodeKind::Instrument
                        && node.patch.is_none()
                        && node.sampler.is_none()
                        && node.vst_instrument.is_none()
                        && node.recordings.is_empty(),
                    "A built-in synth is an Instrument with no external sound source",
                )?;
            }
            if node.sampler.is_some() {
                require(
                    node.kind == NodeKind::Instrument
                        && node.patch.is_none()
                        && node.vst_instrument.is_none()
                        && node.recordings.is_empty(),
                    "A Sampler owns its recordings through layers only",
                )?;
                require(
                    node.layers().len() <= crate::MAX_SAMPLE_LAYERS,
                    "A Sampler can play up to 64 layers",
                )?;
                for layer in node.layers() {
                    let [low, high] = layer.keys;
                    let [soft, hard] = layer.velocity;
                    require(
                        layer.root <= 127 && low <= high && high <= 127,
                        "Use a root and ordered key range between 0 and 127",
                    )?;
                    require(
                        1 <= soft && soft <= hard && hard <= 127,
                        "Use an ordered velocity range between 1 and 127",
                    )?;
                    require(
                        layer.valid_region(u64::MAX),
                        "Keep a positive region and loop, with a fade up to half the loop",
                    )?;
                    controls(&layer.controls, crate::SampleLayer::defaults())?;
                    timing(&layer.controls, &layer.sync)?;
                }
            }
            for (&take, warp) in &node.audio_warps {
                require(
                    node.kind == NodeKind::AudioPlayer && node.recordings.contains(&take),
                    "Warp belongs to a recording on this Audio Player",
                )?;
                require(
                    (40.0..=240.0).contains(&warp.source_bpm),
                    "Set source tempo between 40 and 240 BPM",
                )?;
            }
            node.midi_split.validate(node.kind)?;
            controls(&node.controls, node.expected_controls())?;
            timing(&node.controls, &node.sync)?;
            require(
                node.bands.is_empty()
                    || matches!(node.kind, NodeKind::Effect(Effect::Eq) | NodeKind::Splitter),
                "Only EQ and Splitter can own EQ bands",
            )?;
            for band in &node.bands {
                controls(&band.controls, EqBand::defaults())?;
            }
        }
        self.topological_order()?;
        for cable in &self.connections {
            let source = self
                .node(cable.from)
                .ok_or(Error::Missing("source", cable.from))?;
            controls(&cable.controls, source.kind.sends(cable.port))?;
            require(
                cable.display.is_none() || source.output(cable.port) == Some(Signal::Audio),
                "Only audio connections can override their display",
            )?;
        }
        let mut members = HashSet::new();
        for group in &self.groups {
            require(
                !group.name.trim().is_empty() && (group.color as usize) < PALETTE.len(),
                "Invalid group name or color",
            )?;
            require(
                group.right.is_finite()
                    && group.bottom.is_finite()
                    && group.right >= 0.
                    && group.bottom >= 0.,
                "Group padding must be finite and nonnegative",
            )?;
            require(
                group.members.len() >= 2,
                "Select at least two nodes to create a group",
            )?;
            for &id in &group.members {
                require(members.insert(id), "A node can belong to only one group")?;
                self.node(id).ok_or(Error::Missing("group member", id))?;
            }
        }
        Ok(())
    }

    fn validate_arrangement(&self) -> Check {
        for pattern in &self.patterns {
            require(
                !pattern.name.trim().is_empty() && pattern.length > Time::ZERO,
                "A pattern needs a name and a positive length",
            )?;
            let mut gates = Vec::with_capacity(pattern.notes.len());
            for note in &pattern.notes {
                require(
                    note.pitch <= 127 && (1..=127).contains(&note.velocity),
                    "Invalid MIDI pitch or velocity",
                )?;
                let end = note.start.checked_add(note.duration)?;
                require(
                    note.start >= Time::ZERO && note.duration > Time::ZERO && end <= pattern.length,
                    "Keep the note inside its pattern",
                )?;
                gates.push((note.pitch, note.start, end));
            }
            disjoint(&mut gates, "Notes at the same pitch cannot overlap")?;
            let mut locations = HashSet::with_capacity(pattern.expression.len());
            for point in &pattern.expression {
                require(
                    point.time >= Time::ZERO && point.time < pattern.length,
                    "Keep expression points inside their pattern",
                )?;
                require(
                    point.lane.accepts(point.value),
                    "Invalid MIDI expression value",
                )?;
                require(
                    locations.insert((point.lane, point.time)),
                    "Use one expression point per lane at each position",
                )?;
            }
        }
        let mut slices = Vec::with_capacity(self.placements.len() + self.audio_placements.len());
        for placement in &self.audio_placements {
            let player = self
                .node(placement.player)
                .ok_or(Error::Missing("Audio Player", placement.player))?;
            placement.base_offset(self.recording_bar_ratio(player, placement.recording)?)?;
            require(
                player.kind == NodeKind::AudioPlayer
                    && player.recordings.contains(&placement.recording),
                "Choose a recording loaded on the Audio Player row",
            )?;
            let end = placement.start.checked_add(placement.duration)?;
            require(
                placement.start >= Time::ZERO
                    && end <= self.length
                    && placement.duration > Time::ZERO,
                "Keep the placement inside the song",
            )?;
            slices.push((placement.player, placement.start, end));
        }
        for placement in &self.placements {
            let pattern = self
                .pattern(placement.pattern)
                .ok_or(Error::Missing("pattern", placement.pattern))?;
            require(
                self.node(placement.oscillator)
                    .is_some_and(|node| node.kind == NodeKind::Oscillator),
                "Place patterns on an Oscillator row",
            )?;
            require(
                [Time::new(1, 2), Time::ONE, Time::bars(2)].contains(&placement.rate),
                "Use a playback rate of 0.5×, 1× or 2×",
            )?;
            let end = placement.start.checked_add(placement.duration)?;
            let source_end = placement.checked_source_end()?;
            require(
                placement.start >= Time::ZERO
                    && end <= self.length
                    && placement.duration > Time::ZERO,
                "Keep the placement inside the song",
            )?;
            require(
                placement.offset >= Time::ZERO && source_end <= pattern.length,
                "The source slice must fit its pattern",
            )?;
            slices.push((placement.oscillator, placement.start, end));
        }
        disjoint(&mut slices, "Placements cannot overlap on one row")
    }

    fn validate_curves(&self) -> Check {
        let mut targets = HashSet::new();
        for curve in &self.curves {
            require(
                targets.insert(curve.target),
                "The parameter already has a curve",
            )?;
            require(
                self.base(curve.target) == Some(curve.base)
                    && curve.synced == self.base_division(curve.target).is_some(),
                "The parameter binding or curve base is invalid",
            )?;
            require(
                curve.vst_steps == 0
                    || (matches!(curve.target, crate::Target::Vst3(..))
                        && curve.vst_steps <= i32::MAX as u32),
                "Invalid VST3 automation step count",
            )?;
            let key = curve.target.param();
            let accepts = |value, synced| {
                if synced {
                    key.sync_division(value).is_some()
                } else {
                    key.spec().accepts(value)
                }
            };
            require(
                curve
                    .override_value
                    .map_or(!curve.override_synced, |value| {
                        accepts(value, curve.override_synced)
                    }),
                "The override is outside the parameter range",
            )?;
            require(
                !curve.points.is_empty(),
                "Hide the row or remove the curve instead of deleting its last point",
            )?;
            let mut last = None;
            let mut paired = false;
            for point in &curve.points {
                require(
                    point.time >= Time::ZERO
                        && point.time <= self.length
                        && last.is_none_or(|time| time <= point.time),
                    "Keep curve points in time order inside the song",
                )?;
                let same_time = last == Some(point.time);
                require(
                    !same_time || (!paired && !curve.stepped()),
                    "Only continuous parameters allow two points at one time. Move or remove an endpoint first.",
                )?;
                paired = same_time;
                require(
                    accepts(point.value, curve.synced),
                    "The point is outside the parameter range",
                )?;
                last = Some(point.time);
            }
        }
        Ok(())
    }

    fn validate_dependencies(&self, ids: &mut HashSet<Id>) -> Check {
        let mut patches = HashMap::new();
        for patch in self.nodes.iter().filter_map(|node| node.patch.as_ref()) {
            if let Some(other) = patches.insert(patch.id, patch) {
                require(
                    other == patch,
                    "A shared patch must identify the same bank and definition",
                )?;
                continue;
            }
            if !ids.insert(patch.id) {
                return Err(Error::Duplicate(patch.id));
            }
            require(
                !patch.bank.trim().is_empty() && !patch.version.trim().is_empty(),
                "The patch needs a bank name and version",
            )?;
            require(
                self.assets.iter().any(|a| {
                    a.id == patch.definition
                        && a.kind == AssetKind::Definition
                        && a.patches.contains(&patch.id)
                }),
                "The patch definition is missing from the asset manifest",
            )?;
        }
        let mut recordings = HashSet::new();
        for node in self
            .nodes
            .iter()
            .filter(|node| !node.recordings.is_empty() || node.sampler.is_some())
        {
            require(
                node.kind.is_audio_source() && node.patch.is_none(),
                "Choose a recording consumer without an SFZ patch",
            )?;
            require(
                unique(&node.recordings),
                "A node can load each recording only once",
            )?;
        }
        recordings.extend(self.nodes.iter().flat_map(crate::Node::recording_ids));
        let mut paths = HashSet::new();
        for asset in &self.assets {
            require(
                !asset.path.is_empty() && paths.insert(&asset.path),
                "Asset paths must be unique",
            )?;
            require(
                asset.checksum.len() == 64 && asset.checksum.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid SHA-256 asset checksum",
            )?;
            if asset.kind == AssetKind::Recording {
                require(
                    asset.bytes > 0 && asset.patches.is_empty() && recordings.remove(&asset.id),
                    "A recording needs audio data and a direct consumer",
                )?;
                continue;
            }
            require(
                !asset.patches.is_empty()
                    && unique(&asset.patches)
                    && asset.patches.iter().all(|id| patches.contains_key(id)),
                "The asset must reference existing patches",
            )?;
        }
        if let Some(id) = recordings.into_iter().next() {
            return Err(Error::Missing("recording", id));
        }
        for dependency in &self.requirements {
            require(
                [
                    &dependency.kind,
                    &dependency.product_id,
                    &dependency.name,
                    &dependency.vendor,
                    &dependency.version,
                ]
                .iter()
                .all(|value| !value.trim().is_empty()),
                "Incomplete external requirement",
            )?;
            require(
                !dependency.nodes.is_empty()
                    && unique(&dependency.nodes)
                    && dependency.nodes.iter().all(|&id| self.node(id).is_some()),
                "The external requirement must reference existing nodes",
            )?;
        }
        Ok(())
    }
}
