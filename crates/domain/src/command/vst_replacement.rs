use crate::{Command, Error, Port, Project, Target, VstBus, VstInstrument, VstParameter};
use std::collections::{BTreeMap, HashSet};

impl Project {
    pub(super) fn replace_vst(
        &mut self,
        binding: Command,
        mut parameters: BTreeMap<u32, VstParameter>,
    ) -> Result<(), Error> {
        let (id, mut instrument, effect, requirement) = match binding {
            Command::BindVstInstrument(id, layout, requirement) => {
                (id, Some(layout), None, requirement)
            }
            Command::BindVstEffect(id, layout, requirement) => {
                (id, None, Some(Box::new(layout)), requirement)
            }
            _ => return Err(Error::Invalid("Choose a prepared VST3 replacement")),
        };
        let node = self.node(id).ok_or(Error::Missing("node", id))?;
        let previous = self
            .vst_requirement(id)
            .ok_or(Error::Invalid("Choose a hosted VST3 node"))?;
        if requirement.kind != "VST3" || requirement.nodes != [id] {
            return Err(Error::Invalid(
                "The replacement belongs to a different instance",
            ));
        }
        let same_class =
            previous.product_id == requirement.product_id && previous.vendor == requirement.vendor;
        if let Some(layout) = &mut instrument {
            let old = node
                .vst_instrument
                .as_ref()
                .ok_or(Error::Invalid("Choose a VST3 Instrument replacement"))?;
            retain_ports(
                old,
                layout,
                same_class && previous.version == requirement.version,
            );
        } else if node.vst_effect.is_none() {
            return Err(Error::Invalid("Choose a VST3 Effect replacement"));
        }

        let mut mapped = HashSet::new();
        // Native parameter IDs are meaningful only within one product.
        if same_class {
            for (&key, parameter) in &mut parameters {
                if let Some(old) = node.vst_parameters.get(&key)
                    && old.name == parameter.name
                    && old.units == parameter.units
                    && old.steps == parameter.steps
                    && old.automatable == parameter.automatable
                {
                    parameter.value = old.value;
                    mapped.insert(key);
                }
            }
        }

        let ports = instrument
            .iter()
            .flat_map(|layout| layout.outputs.iter().map(|bus| bus.id))
            .collect::<HashSet<_>>();
        let mut disconnected = HashSet::new();
        self.connections.retain(|cable| {
            if cable.from == id
                && let Port::VstBus(bus) = cable.port
                && !ports.contains(&bus)
            {
                disconnected.insert(cable.id);
                return false;
            }
            true
        });
        self.curves.retain(|curve| match curve.target {
            Target::Vst3(owner, key) if owner == id => {
                mapped.contains(&key)
                    && parameters[&key].automatable
                    && curve.vst_steps == parameters[&key].steps
            }
            Target::Connection(cable, _) => !disconnected.contains(&cable),
            _ => true,
        });

        let node = self.node_mut(id)?;
        node.vst_instrument = instrument;
        node.vst_effect = effect;
        node.vst_parameters = parameters;
        node.disabled = false;
        let old = self
            .requirements
            .iter_mut()
            .find(|r| r.kind == "VST3" && r.nodes == [id])
            .expect("validated hosted requirement");
        *old = *requirement;
        Ok(())
    }
}

fn retain_ports(previous: &VstInstrument, candidate: &mut VstInstrument, same_version: bool) {
    let compatible =
        |a: &VstBus, b: &VstBus| a.channels == b.channels && a.arrangement == b.arrangement;
    let named_match =
        |a: &VstBus, b: &VstBus| !a.name.trim().is_empty() && a.name == b.name && compatible(a, b);
    if let ([old], [new]) = (
        previous.outputs.as_slice(),
        candidate.outputs.as_mut_slice(),
    ) {
        if compatible(old, new) {
            new.id = old.id;
        }
        return;
    }

    let mapped = candidate
        .outputs
        .iter()
        .map(|new| {
            if same_version
                && let Some(old) = previous.outputs.get(new.index as usize)
                && old.name == new.name
                && compatible(old, new)
            {
                return Some(old.id);
            }
            let mut matches = previous.outputs.iter().filter(|old| named_match(old, new));
            let old = matches.next()?;
            let unique = matches.next().is_none()
                && candidate
                    .outputs
                    .iter()
                    .filter(|bus| named_match(old, bus))
                    .count()
                    == 1;
            unique.then_some(old.id)
        })
        .collect::<Vec<_>>();
    for (new, id) in candidate.outputs.iter_mut().zip(mapped) {
        if let Some(id) = id {
            new.id = id;
        }
    }
}
