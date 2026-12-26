use crate::{
    Asset, AssetKind, Connection, Error, Group, Id, Node, NodeKind, PALETTE, Param, Patch, Project,
    SynthPreset, Target,
};
use std::collections::HashSet;

impl Project {
    pub(super) fn node_mut(&mut self, id: Id) -> Result<&mut Node, Error> {
        self.nodes
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or(Error::Missing("node", id))
    }

    pub(super) fn connection_mut(&mut self, id: Id) -> Result<&mut Connection, Error> {
        self.connections
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(Error::Missing("connection", id))
    }

    pub(super) fn group_mut(&mut self, id: Id) -> Result<&mut Group, Error> {
        self.groups
            .iter_mut()
            .find(|group| group.id == id)
            .ok_or(Error::Missing("group", id))
    }

    pub(super) fn add_node(&mut self, mut node: Node) -> Result<(), Error> {
        if node.kind.is_audio_source() {
            let existing = self
                .nodes
                .iter()
                .filter(|n| n.kind.is_audio_source())
                .count() as u64;
            let ordinal = self.instrument_ordinal.max(existing);
            node.color = (ordinal % PALETTE.len() as u64) as u8;
            self.instrument_ordinal = ordinal
                .checked_add(1)
                .ok_or(Error::Invalid("Invalid Instrument creation ordinal"))?;
        }
        self.nodes.push(node);
        Ok(())
    }

    /// Remove parameter cables with their destinations, including any depth
    /// curves. A parameter on a surviving node keeps its independent curve.
    pub(super) fn remove_routes(&mut self, mut removed: HashSet<Id>) {
        self.connections.retain(|c| {
            if c.target.is_some_and(|t| removed.contains(&t.owner())) {
                removed.insert(c.id);
            }
            !removed.contains(&c.id)
        });
        self.curves
            .retain(|curve| !removed.contains(&curve.target.owner()));
    }

    pub(super) fn disconnect(&mut self, id: Id) -> Result<(), Error> {
        self.connection_mut(id)?;
        self.remove_routes(HashSet::from([id]));
        Ok(())
    }

    pub(super) fn delete_node(&mut self, id: Id) -> Result<(), Error> {
        if self.node_mut(id)?.kind == NodeKind::Master {
            return Err(Error::Invalid("Master cannot be deleted"));
        }
        self.nodes.retain(|node| node.id != id);
        let mut removed = HashSet::from([id]);
        removed.extend(
            self.connections
                .iter()
                .filter(|c| c.from == id || c.to == id)
                .map(|c| c.id),
        );
        self.remove_routes(removed);
        self.placements.retain(|slice| slice.oscillator != id);
        self.audio_placements.retain(|slice| slice.player != id);
        self.groups.retain_mut(|group| {
            group.members.retain(|&member| member != id);
            group.members.len() >= 2
        });
        self.requirements.retain_mut(|requirement| {
            requirement.nodes.retain(|&node| node != id);
            !requirement.nodes.is_empty()
        });
        Ok(())
    }

    pub(super) fn move_group(&mut self, id: Id, x: f64, y: f64) -> Result<(), Error> {
        let members = self.group_mut(id)?.members.clone();
        for member in members {
            let node = self.node_mut(member)?;
            node.x += x;
            node.y += y;
        }
        Ok(())
    }

    pub(super) fn bind_vst_instrument(
        &mut self,
        id: Id,
        layout: crate::VstInstrument,
        requirement: crate::Requirement,
    ) -> Result<(), Error> {
        let node = self.node_mut(id)?;
        if node.kind != NodeKind::Instrument
            || node.vst_instrument.is_some()
            || node.sampler.is_some()
            || !node.recordings.is_empty()
        {
            return Err(Error::Invalid("Choose a local sound Instrument"));
        }
        if requirement.kind != "VST3" || requirement.nodes != [id] {
            return Err(Error::Invalid(
                "The VST3 requirement belongs to a different instance",
            ));
        }
        if self.curves.iter().any(|curve| matches!(curve.target, crate::Target::Node(owner, crate::Param::Attack | crate::Param::Release) if owner == id)) {
            return Err(Error::Invalid("VST3 cannot map SFZ Attack or Release automation. Remove these curves first."));
        }
        for cable in self.connections.iter_mut().filter(|c| c.from == id) {
            let [only] = layout.outputs.as_slice() else {
                return Err(Error::Invalid(
                    "Disconnect the old audio output before choosing a multi-output Instrument.",
                ));
            };
            cable.port = crate::Port::VstBus(only.id);
        }
        self.clear_synth(id)?;
        let node = self.node_mut(id)?;
        node.patch = None;
        node.vst_instrument = Some(layout);
        for key in [crate::Param::Attack, crate::Param::Release] {
            node.controls.remove(&key);
            node.sync.remove(&key);
        }
        self.requirements.push(requirement);
        Ok(())
    }

    pub(super) fn bind_vst_effect(
        &mut self,
        id: Id,
        layout: crate::VstEffect,
        requirement: crate::Requirement,
    ) -> Result<(), Error> {
        if requirement.kind != "VST3" || requirement.nodes != [id] {
            return Err(Error::Invalid(
                "The VST3 requirement belongs to a different instance",
            ));
        }
        let node = self.node_mut(id)?;
        if node.kind != NodeKind::VstEffect {
            return Err(Error::Invalid("Choose a VST3 Effect"));
        }
        if let Some(previous) = &node.vst_effect
            && (previous.input.arrangement != layout.input.arrangement
                || previous.output.arrangement != layout.output.arrangement)
        {
            return Err(Error::Invalid(
                "The replacement has a different main bus layout",
            ));
        }
        node.vst_effect = Some(Box::new(layout));
        node.disabled = false;
        self.requirements
            .retain(|r| r.kind != "VST3" || r.nodes != [id]);
        self.requirements.push(requirement);
        Ok(())
    }

    pub(super) fn set_patch(
        &mut self,
        id: Id,
        patch: Patch,
        files: Vec<Asset>,
    ) -> Result<(), Error> {
        let node = self.node_mut(id)?;
        if node.kind != NodeKind::Instrument || node.sampler.is_some() {
            return Err(Error::Invalid("Choose an Instrument to change its patch"));
        }
        if files.iter().any(|asset| asset.kind == AssetKind::Recording) {
            return Err(Error::Invalid("A recording cannot be part of an SFZ patch"));
        }
        self.clear_synth(id)?;
        let node = self.node_mut(id)?;
        node.recordings.clear();
        node.patch = Some(patch);
        self.add_assets(files)
    }

    pub(super) fn set_synth(&mut self, id: Id, preset: SynthPreset) -> Result<(), Error> {
        let node = self.node_mut(id)?;
        if node.kind != NodeKind::Instrument
            || node.sampler.is_some()
            || node.vst_instrument.is_some()
            || !node.recordings.is_empty()
        {
            return Err(Error::Invalid("Choose a local sound Instrument"));
        }
        if node.synth == Some(preset) {
            return Ok(());
        }
        let retained: HashSet<Param> = self
            .curves
            .iter()
            .filter_map(|curve| match curve.target {
                Target::Node(owner, param) if owner == id => Some(param),
                _ => None,
            })
            .collect();
        let node = self.node_mut(id)?;
        node.patch = None;
        node.synth = Some(preset);
        for (param, value) in preset
            .controls()
            .filter(|(param, _)| !retained.contains(param))
        {
            node.controls.insert(param, value);
            if let Some(division) = preset.default_division(param) {
                node.sync.insert(param, division);
            }
        }
        Ok(())
    }

    fn clear_synth(&mut self, id: Id) -> Result<(), Error> {
        if self.node_mut(id)?.synth.is_none() {
            return Ok(());
        }
        if SynthPreset::TIMBRE
            .iter()
            .any(|&param| self.curve(Target::Node(id, param)).is_some())
        {
            return Err(Error::Invalid(
                "Remove the synth Cutoff and Motion automation before changing the Instrument type.",
            ));
        }
        let node = self.node_mut(id)?;
        node.synth = None;
        for param in SynthPreset::TIMBRE {
            node.controls.remove(&param);
        }
        Ok(())
    }

    pub(super) fn set_recordings(
        &mut self,
        id: Id,
        recordings: Vec<Id>,
        files: Vec<Asset>,
    ) -> Result<(), Error> {
        if files
            .iter()
            .any(|file| file.kind != AssetKind::Recording || !recordings.contains(&file.id))
        {
            return Err(Error::Invalid("Only supply recordings used by this node"));
        }
        let node = self.node_mut(id)?;
        node.audio_loops.retain(|key, _| recordings.contains(key));
        node.audio_warps.retain(|key, _| recordings.contains(key));
        node.recordings = recordings;
        self.add_assets(files)
    }

    pub(super) fn set_impulse_response(
        &mut self,
        id: Id,
        response: Option<crate::ImpulseResponse>,
        asset: Option<Asset>,
    ) -> Result<(), Error> {
        let node = self.node_mut(id)?;
        if node.kind != NodeKind::Effect(crate::Effect::ConvolutionReverb) {
            return Err(Error::Invalid("Choose a Convolution Reverb"));
        }
        if asset.as_ref().is_some_and(|asset| {
            asset.kind != AssetKind::Recording || response.is_none_or(|ir| ir.recording != asset.id)
        }) {
            return Err(Error::Invalid(
                "Choose a recording for this impulse response",
            ));
        }
        node.impulse_response = response;
        self.add_assets(asset.into_iter().collect())
    }

    fn sampler_layers_mut(&mut self, id: Id) -> Result<&mut Vec<crate::SampleLayer>, Error> {
        Ok(&mut self
            .node_mut(id)?
            .sampler
            .as_mut()
            .ok_or(Error::Invalid("Choose a Sampler"))?
            .layers)
    }

    pub(super) fn sample_layer_mut(
        &mut self,
        id: Id,
        layer: Id,
    ) -> Result<&mut crate::SampleLayer, Error> {
        self.sampler_layers_mut(id)?
            .iter_mut()
            .find(|l| l.id == layer)
            .ok_or(Error::Missing("layer", layer))
    }

    pub(super) fn set_sample_layer(
        &mut self,
        id: Id,
        layer: crate::SampleLayer,
        asset: Option<Asset>,
        add: bool,
    ) -> Result<(), Error> {
        if let Some(file) = asset {
            if file.kind != AssetKind::Recording || file.id != layer.recording {
                return Err(Error::Invalid("Choose a recording for this layer"));
            }
            self.add_assets(vec![file])?;
        }
        if add {
            self.sampler_layers_mut(id)?.push(layer);
        } else {
            let previous = self.sample_layer_mut(id, layer.id)?;
            if previous.controls != layer.controls || previous.sync != layer.sync {
                return Err(Error::Invalid("Use the layer controls to edit its sound"));
            }
            *previous = layer;
        }
        Ok(())
    }

    pub(super) fn delete_sample_layer(&mut self, id: Id, layer: Id) -> Result<(), Error> {
        let layers = self.sampler_layers_mut(id)?;
        let at = layers
            .iter()
            .position(|l| l.id == layer)
            .ok_or(Error::Missing("layer", layer))?;
        layers.remove(at);
        self.curves.retain(|curve| !matches!(curve.target, crate::Target::Layer(owner, l, _) if owner == id && l == layer));
        Ok(())
    }

    fn add_assets(&mut self, files: Vec<Asset>) -> Result<(), Error> {
        for asset in files {
            if let Some(original) = self.assets.iter().find(|a| a.id == asset.id) {
                if *original != asset {
                    return Err(Error::Invalid(
                        "A collected asset cannot be replaced in place",
                    ));
                }
            } else {
                self.assets.push(asset);
            }
        }
        Ok(())
    }

    /// Keep only current bindings in the manifest. The inverse command retains retired asset records.
    pub(super) fn prune_dependencies(&mut self) {
        if self.assets.is_empty() {
            return;
        }
        let used: HashSet<_> = self
            .nodes
            .iter()
            .filter_map(|node| node.patch.as_ref().map(|patch| patch.id))
            .collect();
        let recordings: HashSet<_> = self.nodes.iter().flat_map(Node::recording_ids).collect();
        self.assets.retain_mut(|asset| {
            if asset.kind == AssetKind::Recording {
                return recordings.contains(&asset.id);
            }
            asset.patches.retain(|id| used.contains(id));
            !asset.patches.is_empty()
        });
    }
}
