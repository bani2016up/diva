//! Translate native output metadata into persistent, project-owned graph ports.

use crate::{Bus, Direction, Installed, Media, Mode, Role, Scan, Setup};
use diva_domain::{Command, Id, Node, Requirement, VstBus, VstInstrument};
use std::collections::BTreeMap;

/// Trusted local installations for this revision, keyed by instance identity.
pub type Instruments = BTreeMap<Id, Installed>;

impl Scan {
    /// Called on the main thread when choosing an Instrument in the Library.
    /// Create the instance and capture its initial state before editing the graph.
    pub fn bind_instrument(
        &self,
        product: &str,
        node: Id,
        sample_rate: u32,
        max_frames: usize,
    ) -> Result<Command, String> {
        self.bind_instrument_with_parameters(product, node, sample_rate, max_frames)
            .map(|(command, _)| command)
    }

    pub fn bind_instrument_with_parameters(
        &self,
        product: &str,
        node: Id,
        sample_rate: u32,
        max_frames: usize,
    ) -> Result<(Command, BTreeMap<u32, diva_domain::VstParameter>), String> {
        let installed = self.unique(product)?;
        let setup = Setup {
            role: Role::Instrument,
            mode: Mode::Live,
            sample_rate,
            max_frames,
        };
        let requirement = installed.prepare(node, setup)?.requirement()?;
        // A writable state that the installed class cannot read would strand
        // the node when a cable was attached or the project was reopened.
        let restored = installed.restore(node, setup, &requirement)?;
        let parameters = restored.prepared_parameters().clone();
        let outputs = installed
            .outputs()
            .map(|bus| VstBus {
                id: Id::new(),
                index: bus.index,
                name: bus.name.clone(),
                channels: bus.channels,
                arrangement: bus.arrangement.expect("supported audio bus"),
            })
            .collect();
        Ok((
            Command::BindVstInstrument(node, VstInstrument { outputs }, Box::new(requirement)),
            parameters,
        ))
    }
}

impl Installed {
    fn outputs(&self) -> impl Iterator<Item = &Bus> {
        self.class
            .buses
            .iter()
            .filter(|bus| bus.media == Media::Audio && bus.direction == Direction::Output)
    }

    /// Check the exact graph mapping and saved native state without running the plugin.
    pub fn check_instrument(
        &self,
        node: &Node,
        requirement: &Requirement,
        mode: Mode,
    ) -> Result<(), String> {
        let layout = node
            .vst_instrument
            .as_ref()
            .ok_or("Missing VST3 Instrument layout")?;
        self.class.supports_mode(Role::Instrument, mode)?;
        if self
            .outputs()
            .map(|b| (b.index, &b.name, b.channels, b.arrangement))
            .ne(layout
                .outputs
                .iter()
                .map(|b| (b.index, &b.name, b.channels, Some(b.arrangement))))
        {
            return Err("Saved VST3 output layout differs from the installation. Keep the existing cables and restore the original layout.".into());
        }
        self.class.decode(node.id, Role::Instrument, requirement)?;
        if !self.module.is_dir() {
            return Err("VST3 bundle is missing. Reinstall the plugin and scan again.".into());
        }
        Ok(())
    }
}
