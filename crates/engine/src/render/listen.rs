//! An effect can offer a temporary stereo signal to the device. Never substitute
//! it into the graph: signed remainders would cancel it and returns would leak it.
use super::{Fault, Frame, Parameters, Window};
use crate::{BLOCK, dsp::DelayLine};
use diva_domain::{Effect, Id, MultibandBand, NodeKind, Param};
use std::cell::Cell;

/// Only the live player accepts this selection. A stable band ID follows edits
/// independently of display order. None selects the processor's fixed monitor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EffectListen {
    pub node: Id,
    pub effect: Effect,
    pub band: Option<Id>,
}

pub(super) struct Monitor {
    target: Option<EffectListen>,
    samples: [Cell<Option<Frame>>; BLOCK],
    alignment: DelayLine<Option<Frame>>,
    limiter_delay: DelayLine<Option<Frame>>,
    remaining: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Tap<'a> {
    effect: Effect,
    band: Option<usize>,
    samples: &'a [Cell<Option<Frame>>; BLOCK],
}

impl Tap<'_> {
    pub fn matches(self, effect: Effect) -> bool {
        self.effect == effect
    }

    pub fn selected(self, band: Option<usize>) -> bool {
        self.band == band
    }

    pub fn write(self, index: usize, frame: Frame) {
        self.samples[index].set(Some(frame));
    }
}

impl Monitor {
    pub fn supports(kind: NodeKind) -> bool {
        match kind {
            NodeKind::Effect(
                Effect::Eq
                | Effect::Utility
                | Effect::Gate
                | Effect::DrumGate
                | Effect::MultibandDynamics
                | Effect::Vocoder,
            )
            | NodeKind::Splitter => true,
            #[cfg(feature = "registry-fixtures")]
            NodeKind::Effect(Effect::Jet) => true,
            _ => false,
        }
    }

    pub fn new(graph_latency: usize, limiter_latency: usize) -> Self {
        Self {
            target: None,
            samples: std::array::from_fn(|_| Cell::new(None)),
            alignment: DelayLine::new(graph_latency),
            limiter_delay: DelayLine::new(limiter_latency),
            remaining: 0,
        }
    }

    pub fn select(&mut self, target: Option<EffectListen>) {
        if self.target != target {
            self.target = target;
            self.alignment.reset();
            self.limiter_delay.reset();
            // A failed render may have returned before apply drained the block.
            for sample in &self.samples {
                sample.set(None);
            }
        }
    }

    pub fn tap(&mut self, id: Id, lanes: &Parameters, latency: usize) -> Option<Tap<'_>> {
        let target = self.target.filter(|t| t.node == id)?;
        let band = match target.band {
            Some(id) if target.effect == Effect::MultibandDynamics => Some(
                MultibandBand::ALL
                    .iter()
                    .position(|band| band.listen_id() == id)?,
            ),
            Some(id) => Some(lanes.band_index(id)?),
            None => None,
        };
        self.remaining = self.alignment.len().checked_sub(latency)?;
        Some(Tap {
            effect: target.effect,
            band,
            samples: &self.samples,
        })
    }

    /// Match the tap to the Master Volume stage, apply the same gain once,
    /// then delay the tap by the limiter's lookahead without limiting it.
    pub fn align(&mut self, master: &Parameters, time: Window, len: usize) -> Result<(), Fault> {
        if self.target.is_none() {
            return Ok(());
        }
        for (i, slot) in self.samples[..len].iter().enumerate() {
            let frame = if let Some(frame) = self.alignment.delay(slot.take(), self.remaining) {
                let gain = master.gain(Param::Volume, time, i);
                let frame = frame.map(|v| v * gain);
                if !frame.into_iter().all(f32::is_finite) {
                    return Err(Fault::NonFinite);
                }
                Some(frame)
            } else {
                None
            };
            slot.set(self.limiter_delay.delay(frame, self.limiter_delay.len()));
        }
        Ok(())
    }

    pub fn apply(&self, out: &mut [Frame]) {
        if self.target.is_none() {
            return;
        }
        for (frame, sample) in out.iter_mut().zip(&self.samples) {
            if let Some(value) = sample.take() {
                *frame = value;
            }
        }
    }
}
