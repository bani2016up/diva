//! Translate a score's existing automation lanes into native VST3 input points
//! without allocating on the callback. Both host roles use this contract.
use super::{Window, parameters::Parameters};
use crate::BLOCK;
use diva_domain::VstParameter;
use diva_vst3::{Instance, ParameterPoint};

struct Binding {
    id: u32,
    steps: u32,
    automatable: bool,
    previous: Option<f64>,
}

pub(super) struct HostedParameters {
    bindings: Vec<Binding>,
    points: Vec<ParameterPoint>,
}

impl HostedParameters {
    pub fn new(instance: &Instance) -> Self {
        let inventory = instance.prepared_parameters();
        Self {
            bindings: inventory
                .iter()
                .map(|(&id, metadata)| Binding {
                    id,
                    steps: metadata.steps,
                    automatable: metadata.automatable,
                    previous: None,
                })
                .collect(),
            points: Vec::with_capacity(inventory.len() * BLOCK),
        }
    }

    pub fn reset(&mut self) {
        for binding in &mut self.bindings {
            binding.previous = None;
        }
    }

    pub fn points(
        &mut self,
        controls: &Parameters,
        window: Window,
        start: usize,
        frames: usize,
    ) -> &[ParameterPoint] {
        self.points.clear();
        for binding in &mut self.bindings {
            let Some(lane) = controls.vst(binding.id) else {
                continue;
            };
            let mut last_point = None;
            let mut emit = |offset, value| {
                self.points.push(ParameterPoint {
                    id: binding.id,
                    offset,
                    value,
                });
            };
            if let Some(value) = lane.vst_constant(binding.automatable) {
                let value = VstParameter::snap(value, binding.steps);
                if binding.previous != Some(value) {
                    emit(0, value);
                    binding.previous = Some(value);
                }
                continue;
            }
            // SDK queues interpolate between points. If an unchanged span
            // precedes a jump, send its last sample as an interpolation anchor.
            for offset in 0..frames {
                let value = VstParameter::snap(lane.at(window.at(start + offset)), binding.steps);
                if binding.previous == Some(value) {
                    continue;
                }
                if offset > 0
                    && last_point != Some(offset - 1)
                    && let Some(previous) = binding.previous
                {
                    emit(offset - 1, previous);
                }
                emit(offset, value);
                last_point = Some(offset);
                binding.previous = Some(value);
            }
        }
        &self.points
    }
}
