//! A VST3 Effect consumes one aligned mix and exposes one audio output.
use super::{Fault, Frame, Window, hosted_parameters::HostedParameters, parameters::Parameters};
use crate::{BLOCK, EngineError, dsp::DelayLine};
use diva_domain::{Node, Param, Requirement};
use diva_vst3::{Installed, Instance, Mode, Tail, Transport};

pub(super) struct Effect {
    instance: Instance,
    parameters: HostedParameters,
    output: usize,
    dry: DelayLine<Frame>,
    fault: Option<Fault>,
}

impl Effect {
    pub fn prepare(
        installed: &Installed,
        node: &Node,
        requirement: &Requirement,
        mode: Mode,
        rate: u32,
    ) -> Result<Self, EngineError> {
        let restored = dispatch2::run_on_main(|_| {
            installed.restore_node(node, requirement, mode, rate, BLOCK)
        });
        let instance = restored.map_err(|reason| EngineError::VstEffect {
            id: node.id,
            name: node.name.clone(),
            reason,
        })?;
        let output = node
            .vst_effect
            .as_ref()
            .expect("validated effect")
            .output
            .index as usize;
        Ok(Self {
            parameters: HostedParameters::new(&instance),
            instance,
            output,
            dry: DelayLine::new(0),
            fault: None,
        })
    }

    pub fn allocate_dry_delay(&mut self) {
        self.dry = DelayLine::new(self.latency());
    }

    pub fn latency(&self) -> usize {
        self.instance.latency() as usize
    }

    pub fn latency_change(&self) -> diva_vst3::LatencyChange {
        self.instance.latency_change()
    }

    pub fn tail(&self) -> usize {
        match self.instance.tail() {
            Tail::Frames(frames) => frames as usize,
            Tail::Infinite => usize::MAX,
        }
    }

    pub fn reset(&mut self) {
        self.dry.reset();
        self.parameters.reset();
        self.fault = self.instance.reset().err().map(super::hosted::vst_fault);
    }

    pub fn process(
        &mut self,
        frames: &mut [Frame],
        controls: &Parameters,
        input_time: Window,
        output_time: Window,
        transport: Transport,
    ) -> Result<(), Fault> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }

        // Processing time follows the input mix. The host's bypass follows the
        // signal after the plugin's technical latency, like downstream sends.
        let mut start = 0;
        while start < frames.len() {
            let position = input_time.at(start);
            let advance = u64::from(input_time.at(start + 1) == position.saturating_add(1));
            let mut end = start + 1;
            // Each native call has one contiguous transport context. Split a
            // delayed block where it crosses a preroll or loop boundary.
            while end < frames.len()
                && input_time.at(end) == position.saturating_add(advance * (end - start) as u64)
            {
                end += 1;
            }
            let mix = &mut frames[start..end];
            let transport = Transport {
                position,
                ..transport
            };
            let points = self
                .parameters
                .points(controls, input_time, start, mix.len());
            self.instance
                .process_with_parameters(transport, mix.len(), Some(mix), &[], points)
                .map_err(super::hosted::vst_fault)?;
            let wet = self.instance.output(self.output).ok_or(Fault::Topology)?;
            let delay = self.dry.len();
            for (index, (sample, wet)) in mix.iter_mut().zip(wet).enumerate() {
                let dry = self.dry.delay(*sample, delay);
                *sample = if controls.at(Param::Bypass, output_time.at(start + index)) == 1. {
                    dry
                } else {
                    *wet
                };
            }
            start = end;
        }
        Ok(())
    }
}
