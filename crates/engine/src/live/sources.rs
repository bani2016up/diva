//! Storage validates the collected manifest and checksums. Before reusing a
//! processor, detect in-place edits and same-path replacements of any source.
use crate::asset::Stamp;
use crate::{EngineError, PatchPaths, render::Slots, sampler::read_bank, with_verified_asset};
use diva_domain::{Asset, AssetKind, AudioInput, Effect, Id, NodeKind, Project};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(PartialEq, Eq)]
struct Version {
    definition: PathBuf,
    files: Vec<(PathBuf, Stamp)>,
}

fn recording(project: &Project, id: Id) -> Option<&Asset> {
    project
        .assets
        .iter()
        .find(|a| a.id == id && a.kind == AssetKind::Recording)
}

/// A live revision needs a binding for every recording, even before an
/// output is available. File inspection happens when preparing a live plan.
pub(crate) fn require_recording_paths(
    project: &Project,
    paths: &PatchPaths,
) -> Result<(), EngineError> {
    for asset in &project.assets {
        if asset.kind == AssetKind::Recording
            && paths
                .get(&asset.id)
                .is_none_or(|path| path.as_os_str().is_empty())
        {
            return Err(EngineError::Dependency(format!("Recording {}", asset.id)));
        }
    }
    Ok(())
}

impl Version {
    fn inspect(path: &Path, project: &Project, id: Id) -> Result<Self, EngineError> {
        if let Some(asset) = recording(project, id) {
            // Placed or mapped takes are verified during PCM preparation. For every
            // other take, cache the stamp of the verified file without decoding.
            let stamp = if project
                .audio_placements
                .iter()
                .any(|clip| clip.recording == id)
                || project
                    .nodes
                    .iter()
                    .any(|node| node.layers().iter().any(|layer| layer.recording == id))
            {
                Stamp::at(path)?
            } else {
                with_verified_asset(asset, path, |file| Ok(Stamp::from(&file.metadata()?)))
                    .map_err(|error| EngineError::Patch {
                        path: path.into(),
                        reason: error.to_string(),
                    })?
            };
            return Ok(Self {
                definition: path.into(),
                files: vec![(path.into(), stamp)],
            });
        }
        let bank = read_bank(path)?;
        let mut files = Vec::with_capacity(bank.files.len());
        for file in bank.files {
            let stamp = Stamp::at(&file.source)?;
            files.push((file.source, stamp));
        }
        Ok(Self {
            definition: path.to_owned(),
            files,
        })
    }

    fn current(&self, path: &Path) -> bool {
        self.definition == path
            && self
                .files
                .iter()
                .all(|(file, stamp)| Stamp::at(file).is_ok_and(|new| new == *stamp))
    }
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct Sources(BTreeMap<Id, Arc<Version>>);

impl Sources {
    pub fn inspect(
        project: &Project,
        paths: &PatchPaths,
        previous: Option<(&Self, &Project)>,
    ) -> Result<Self, EngineError> {
        require_recording_paths(project, paths)?;
        let same_manifest = previous.is_some_and(|(_, old)| project.assets == old.assets);
        let mut versions = BTreeMap::new();
        for (&id, path) in paths {
            let prior = previous
                .filter(|(_, old)| same_manifest || recording(old, id) == recording(project, id))
                .and_then(|(sources, _)| sources.0.get(&id));
            let version = match prior {
                Some(version) if version.current(path) => Arc::clone(version),
                _ => Arc::new(Version::inspect(path, project, id)?),
            };
            versions.insert(id, version);
        }
        Ok(Self(versions))
    }

    pub fn unchanged(&self, id: Id, previous: &Self) -> bool {
        self.0
            .get(&id)
            .is_some_and(|version| previous.0.get(&id) == Some(version))
    }

    pub fn compatible(
        &self,
        project: &Project,
        previous: &Self,
        old: &Project,
        slots: &Slots,
    ) -> Slots {
        if old.id != project.id {
            return Slots::new();
        }
        let mut reusable = Slots::new();
        for node in &project.nodes {
            let id = node.id;
            let (Some(prior), Some(slot)) = (old.node(id), slots.get(&id)) else {
                continue;
            };
            if slot.latency_changed()
                || prior.kind != node.kind
                || prior.patch != node.patch
                || prior.vst_instrument != node.vst_instrument
                || prior.vst_effect != node.vst_effect
                || prior.disabled != node.disabled
                || old.vst_requirement(id) != project.vst_requirement(id)
                || prior.bands.len() != node.bands.len()
                || prior.recordings != node.recordings
                || !prior.same_sampler_mapping(node)
                || node
                    .layers()
                    .iter()
                    .any(|layer| !self.unchanged(layer.recording, previous))
                || crate::dsp::split_choices(project, node) != crate::dsp::split_choices(old, prior)
                || crate::dsp::compressor_lookahead(project, node)
                    != crate::dsp::compressor_lookahead(old, prior)
                || self.0.get(&id) != previous.0.get(&id)
            {
                continue;
            }
            if node.audio_input(AudioInput::Sidechain.index()).is_some() {
                let vocoder = node.kind == NodeKind::Effect(Effect::Vocoder);
                // A Vocoder retains both filter banks. Reset them when either audio role
                // changes, so unplugging the Carrier also removes its synthesis tail.
                let wired = |c: &&diva_domain::Connection| {
                    c.to == id
                        && c.target.is_none()
                        && (vocoder || c.input == AudioInput::Sidechain.index())
                };
                let source = |c: &diva_domain::Connection| (c.id, c.from, c.port, c.input);
                if old.connections.iter().filter(wired).map(source).ne(project
                    .connections
                    .iter()
                    .filter(wired)
                    .map(source))
                {
                    continue;
                }
            }
            if let Some(patch) = &node.patch {
                let used = |asset: &&diva_domain::Asset| asset.patches.contains(&patch.id);
                if old
                    .assets
                    .iter()
                    .filter(used)
                    .ne(project.assets.iter().filter(used))
                {
                    continue;
                }
            }
            reusable.insert(id, slot.clone());
        }
        reusable
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{render::Plan, same_schedule};
    use diva_domain::{Asset, AssetKind, Connection, Node, NodeKind, Port};

    #[test]
    fn changing_which_node_uses_a_recording_invalidates_only_that_processor() {
        let mut old = Project::new("Takes");
        let mut one = Node::new(NodeKind::Instrument, "Left", 0., 0.);
        let mut two = Node::new(NodeKind::Instrument, "Right", 0., 0.);
        let id = Id::new();
        old.assets.push(Asset {
            id,
            kind: AssetKind::Recording,
            path: format!("Assets/{id}/hit.wav"),
            bytes: 48,
            checksum: "a".repeat(64),
            patches: vec![],
        });
        one.recordings.push(id);
        two.recordings.push(id);
        let (a, b) = (one.id, two.id);
        old.connections.extend([
            Connection::new(&one, Port::Out, old.master(), 0),
            Connection::new(&two, Port::Out, old.master(), 0),
        ]);
        old.nodes.extend([one, two]);
        let slots = Plan::new(&old, &PatchPaths::new(), 48_000, None)
            .unwrap()
            .slots();
        let mut new = old.clone();
        new.nodes[1].recordings.clear();
        new.validate().unwrap();
        let sources = Sources::default();
        let reusable = sources.compatible(&new, &sources, &old, &slots);
        assert!(reusable.contains_key(&b));
        assert!(!reusable.contains_key(&a));
        assert!(!same_schedule(&old, &new));
    }
}
