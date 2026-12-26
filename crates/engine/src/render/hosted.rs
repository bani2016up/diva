//! One prepared VST3 Instrument receives all block-relative MIDI events at once.
//! Every downstream route reads its own bus from that same processing call.

mod midi;

use super::{
    Fault, Frame, Window, hosted_parameters::HostedParameters, mix_source, score::Operation,
};
use crate::{BLOCK, EngineError, Layout, schedule::EVENT_BUDGET};
use diva_domain::{ExpressionLane, Node, Requirement};
use diva_vst3::{EventBlock, Installed, Instance, Mode, Note, Role, Setup, Transport};

pub(super) struct Output {
    layout: Layout,
    pub pre: [Frame; BLOCK],
    pub post: [Frame; BLOCK],
}

pub(super) struct Hosted {
    instance: Instance,
    parameters: HostedParameters,
    notes: Vec<Note>,
    midi: midi::Midi,
    // Only for releasing gates on reset. A plugin owns its voice allocation.
    sent: u128,
    fault: Option<Fault>,
    pub outputs: Vec<Output>,
}

impl Hosted {
    pub fn prepare(
        installed: &Installed,
        node: &Node,
        requirement: &Requirement,
        mode: Mode,
        rate: u32,
    ) -> Result<Self, EngineError> {
        let setup = Setup {
            role: Role::Instrument,
            mode,
            sample_rate: rate,
            max_frames: BLOCK,
        };
        // Plan construction runs on the control or export worker. Neither
        // worker holds a lock needed by the UI or the audio callback.
        let restored = dispatch2::run_on_main(|_| installed.restore(node.id, setup, requirement));
        let instance = restored.map_err(|reason| EngineError::VstInstrument {
            id: node.id,
            name: node.name.clone(),
            reason,
        })?;
        let outputs = node
            .vst_instrument
            .as_ref()
            .unwrap()
            .outputs
            .iter()
            .map(|bus| Output {
                layout: if bus.channels == 1 {
                    Layout::Mono
                } else {
                    Layout::Stereo
                },
                pre: [[0.; 2]; BLOCK],
                post: [[0.; 2]; BLOCK],
            })
            .collect();
        Ok(Self {
            parameters: HostedParameters::new(&instance),
            midi: midi::Midi::new(&instance),
            instance,
            outputs,
            notes: Vec::with_capacity(EVENT_BUDGET + 256),
            sent: 0,
            fault: None,
        })
    }

    pub fn latency(&self) -> usize {
        self.instance.latency() as usize
    }

    pub fn latency_change(&self) -> diva_vst3::LatencyChange {
        self.instance.latency_change()
    }

    pub fn note(&mut self, offset: usize, pitch: u8, velocity: u8) {
        if self.notes.len() == self.notes.capacity() {
            self.fault = Some(Fault::Overflow);
        } else {
            self.notes.push(Note {
                offset,
                pitch,
                velocity,
            });
        }
    }

    pub fn expression(&mut self, offset: usize, lane: ExpressionLane, value: u16) {
        if !self.midi.event(offset, lane, value) {
            self.fault = Some(Fault::Overflow);
        }
    }

    pub fn reset(&mut self) {
        self.midi.reset();
        self.parameters.reset();
        self.notes.clear();
        self.fault = self.instance.reset().err().map(|_| Fault::Vst);
        // Some processors ignore setProcessing(false). Release every
        // possibly active gate before the first post-seek attack.
        let mut held = self.sent;
        while held != 0 {
            self.note(0, held.trailing_zeros() as u8, 0);
            held &= held - 1;
        }
    }

    pub fn process(
        &mut self,
        op: &Operation,
        input_time: Window,
        output_time: Window,
        len: usize,
        transport: Transport,
        delays: &mut [super::DelayLine<Frame>],
    ) -> Result<(), Fault> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }
        let parameters = self.parameters.points(&op.controls, input_time, 0, len);
        self.midi.collect(len);
        if let Err(error) = self.instance.process_block(
            transport,
            len,
            None,
            EventBlock {
                notes: &self.notes,
                pressure: &self.midi.pressure,
                parameters,
                mapped_midi: self.midi.points(),
            },
        ) {
            // The processor may have accepted any prefix of this block.
            // Keep previous gates and every attempted attack. A queued
            // release provides no proof that the processor received it.
            for note in &self.notes {
                if note.velocity != 0 {
                    self.sent |= 1u128 << note.pitch;
                }
            }
            return Err(vst_fault(error));
        }
        self.midi.pressure.clear();
        for note in self.notes.drain(..) {
            let bit = 1u128 << note.pitch;
            if note.velocity == 0 {
                self.sent &= !bit;
            } else {
                self.sent |= bit;
            }
        }
        for (index, output) in self.outputs.iter_mut().enumerate() {
            let raw = self.instance.output(index).ok_or(Fault::Topology)?;
            let post = &mut output.post[..len];
            post.copy_from_slice(raw);
            mix_source(
                op,
                output.layout,
                output_time,
                post,
                &mut output.pre,
                delays.get_mut(index),
            );
            if post.iter().flatten().any(|sample| !sample.is_finite()) {
                return Err(Fault::NonFinite);
            }
        }
        Ok(())
    }
}

pub(super) fn vst_fault(error: diva_vst3::Fault) -> Fault {
    match error {
        diva_vst3::Fault::NonFinite => Fault::NonFinite,
        diva_vst3::Fault::LatencyChanged => Fault::VstLatency,
        _ => Fault::Vst,
    }
}
