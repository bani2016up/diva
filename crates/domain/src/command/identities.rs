use crate::{Asset, Command, Error, Id, Patch, Project};
use std::collections::{HashMap, HashSet};

/// Check births against the original revision, even when a nested edit removes the old owner.
/// Only matching definitions and files can be shared across Instrument nodes.
#[derive(Clone, Copy, PartialEq)]
enum Claim<'a> {
    Exclusive,
    Patch(&'a Patch),
    Asset(&'a Asset),
}

impl Command {
    pub(crate) fn check_identities(
        &self,
        project: &Project,
        live: &HashSet<Id>,
        retired: &HashSet<Id>,
    ) -> Result<(), Error> {
        let mut claims = HashMap::new();
        self.visit_claims(&mut |id, claim| {
            if retired.contains(&id) {
                return Err(Error::Duplicate(id));
            }
            if live.contains(&id) {
                let shared = match claim {
                    Claim::Exclusive => false,
                    Claim::Patch(patch) => project
                        .nodes
                        .iter()
                        .any(|n| n.patch.as_ref() == Some(patch)),
                    Claim::Asset(asset) => project.assets.contains(asset),
                };
                if !shared {
                    return Err(Error::Duplicate(id));
                }
            }
            if let Some(previous) = claims.insert(id, claim)
                && (previous != claim || claim == Claim::Exclusive)
            {
                return Err(Error::Duplicate(id));
            }
            Ok(())
        })
    }

    fn visit_claims<'a>(
        &'a self,
        claim: &mut impl FnMut(Id, Claim<'a>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        match self {
            Self::Compound(commands) => {
                for command in commands {
                    command.visit_claims(claim)?;
                }
            }
            Self::ReplaceVst(binding, _) => binding.visit_claims(claim)?,
            Self::BindVstInstrument(_, layout, _) => {
                for bus in &layout.outputs {
                    claim(bus.id, Claim::Exclusive)?;
                }
            }
            Self::AddNode(node) => {
                if let Some(layout) = &node.vst_instrument {
                    for bus in &layout.outputs {
                        claim(bus.id, Claim::Exclusive)?;
                    }
                }
                claim(node.id, Claim::Exclusive)?;
                for layer in node.layers() {
                    claim(layer.id, Claim::Exclusive)?;
                }
                for group in &node.midi_split.groups {
                    claim(group.id, Claim::Exclusive)?;
                }
                for band in &node.bands {
                    claim(band.id, Claim::Exclusive)?;
                }
                if let Some(patch) = &node.patch {
                    claim(patch.id, Claim::Patch(patch))?;
                }
            }
            Self::AddPattern(pattern) => {
                claim(pattern.id, Claim::Exclusive)?;
                for note in &pattern.notes {
                    claim(note.id, Claim::Exclusive)?;
                }
            }
            Self::AddSampleLayer(_, layer, asset) | Self::EditSampleLayer(_, layer, asset) => {
                if matches!(self, Self::AddSampleLayer(..)) {
                    claim(layer.id, Claim::Exclusive)?;
                }
                if let Some(asset) = asset {
                    claim(asset.id, Claim::Asset(asset))?;
                }
            }
            Self::SetImpulseResponse(_, _, Some(asset)) => claim(asset.id, Claim::Asset(asset))?,
            Self::AddBand(_, band) => claim(band.id, Claim::Exclusive)?,
            Self::AddMidiGroup(_, group) => claim(group.id, Claim::Exclusive)?,
            Self::AddGroup(group) => claim(group.id, Claim::Exclusive)?,
            Self::AddNote(_, note) => claim(note.id, Claim::Exclusive)?,
            Self::AddPlacement(slice) => claim(slice.id, Claim::Exclusive)?,
            Self::AddAudioPlacement(slice) => claim(slice.id, Claim::Exclusive)?,
            Self::Connect(cable) => claim(cable.id, Claim::Exclusive)?,
            Self::SetPatch(_, _, assets) | Self::SetRecordings(_, _, assets) => {
                if let Self::SetPatch(_, patch, _) = self {
                    claim(patch.id, Claim::Patch(patch))?;
                }
                for asset in assets {
                    claim(asset.id, Claim::Asset(asset))?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
