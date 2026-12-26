//! A VST3 Effect has one Diva mix input and one mix output.
use crate::{Bus, Direction, Installed, Media, Mode, Role, Scan, Setup};
use diva_domain::{Command, Id, Node, NodeKind, Requirement, VstEffect, VstEffectBus};

impl Scan {
    /// Prepare a candidate before publishing any node edit. The persisted state
    /// must also restore successfully against the same class and role.
    pub fn bind_effect(
        &self,
        product: &str,
        node: Id,
        sample_rate: u32,
        max_frames: usize,
    ) -> Result<Command, String> {
        self.bind_effect_with_parameters(product, node, sample_rate, max_frames)
            .map(|(command, _)| command)
    }

    pub fn bind_effect_with_parameters(
        &self,
        product: &str,
        node: Id,
        sample_rate: u32,
        max_frames: usize,
    ) -> Result<
        (
            Command,
            std::collections::BTreeMap<u32, diva_domain::VstParameter>,
        ),
        String,
    > {
        let installed = self.unique(product)?;
        let setup = Setup {
            role: Role::Effect,
            mode: Mode::Live,
            sample_rate,
            max_frames,
        };
        let layout = installed.effect_layout(setup.mode)?;
        let requirement = installed.prepare(node, setup)?.requirement()?;
        let restored = installed.restore(node, setup, &requirement)?;
        Ok((
            Command::BindVstEffect(node, layout, Box::new(requirement)),
            restored.prepared_parameters().clone(),
        ))
    }
}

impl Installed {
    fn effect_layout(&self, mode: Mode) -> Result<VstEffect, String> {
        self.class.supports_mode(Role::Effect, mode)?;
        let main = |direction| {
            let bus = self.class.buses.iter().find(|bus| {
                bus.media == Media::Audio && bus.direction == direction && !bus.auxiliary
            });
            let Bus {
                index,
                name,
                channels,
                arrangement,
                ..
            } = bus.expect("supported main bus");
            VstEffectBus {
                index: *index,
                name: name.clone(),
                channels: *channels,
                arrangement: arrangement.expect("supported speaker arrangement"),
            }
        };
        Ok(VstEffect {
            input: main(Direction::Input),
            output: main(Direction::Output),
        })
    }

    /// Check the exact saved graph mapping and role without running native code.
    pub fn check_node(
        &self,
        node: &Node,
        requirement: &Requirement,
        mode: Mode,
    ) -> Result<Role, String> {
        if node.kind == NodeKind::VstEffect {
            let layout = node
                .vst_effect
                .as_deref()
                .ok_or("Missing VST3 Effect layout")?;
            if self.effect_layout(mode)? != *layout {
                return Err(
                    "Saved VST3 Effect main bus layout differs from the installation".into(),
                );
            }
            self.class.decode(node.id, Role::Effect, requirement)?;
            if !self.module.is_dir() {
                return Err("VST3 bundle is missing. Reinstall the plugin and scan again.".into());
            }
            Ok(Role::Effect)
        } else {
            self.check_instrument(node, requirement, mode)?;
            Ok(Role::Instrument)
        }
    }

    /// Verify the actual installed buses and restore on the macOS main thread.
    pub fn restore_node(
        &self,
        node: &Node,
        requirement: &Requirement,
        mode: Mode,
        sample_rate: u32,
        max_frames: usize,
    ) -> Result<crate::Instance, String> {
        let role = self.check_node(node, requirement, mode)?;
        let setup = Setup {
            role,
            mode,
            sample_rate,
            max_frames,
        };
        self.restore(node.id, setup, requirement)
    }
}
