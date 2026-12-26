//! Compile parameter inputs once. A source renders one normalized block for all
//! consumers. Only the last sample of each aligned cable is sent to the UI.
mod lfo;

use super::{Fault, Frame, Observer, Parameters, Processing, Stage, Window, score::Route};
use crate::{BLOCK, EngineError, clock::Clock};
use diva_domain::{Id, ModulationRange, Node, Param, Project, Target};
use std::collections::BTreeMap;

mod follower;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModulationReading {
    pub source: f64,
    pub range: ModulationRange,
    pub depth: f64,
    /// Manual, automated or overridden control before any contributions.
    pub base: f64,
    /// Final physical control after every contribution and one clamp.
    pub value: f64,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sample {
    value: f64,
    range: ModulationRange,
}

/// A processor owns its state across score edits. Window::at and
/// Window::begins_cycle describe the sample reaching this source, including
/// delayed side inputs. A seek or stop calls reset before the next block.
trait Source: Send {
    fn reset(&mut self) {}
    fn lfo_phase(&self) -> Option<f64> {
        None
    }
    fn process(
        &mut self,
        controls: &Parameters,
        window: Window,
        input: &[Frame],
        output: &mut [Sample],
    );
}

fn prepare(node: &Node, rate: u32) -> Result<Box<dyn Source>, EngineError> {
    if node.kind == diva_domain::NodeKind::EnvelopeFollower {
        return Ok(Box::new(follower::Follower::new(rate)));
    }
    if node.kind == diva_domain::NodeKind::Lfo {
        return Ok(Box::new(lfo::Lfo::new(rate)));
    }
    #[cfg(feature = "registry-fixtures")]
    if let diva_domain::NodeKind::ModulationFixture { audio, .. } = node.kind {
        return Ok(Box::new(Fixture {
            audio,
            range: node.modulation_range().expect("registered source"),
        }));
    }
    Err(diva_domain::Error::Invalid("Unknown Modulation source").into())
}

#[cfg(feature = "registry-fixtures")]
struct Fixture {
    audio: bool,
    range: ModulationRange,
}

#[cfg(feature = "registry-fixtures")]
impl Source for Fixture {
    fn process(
        &mut self,
        controls: &Parameters,
        window: Window,
        input: &[Frame],
        output: &mut [Sample],
    ) {
        for (i, sample) in output.iter_mut().enumerate() {
            let level = controls.sample(Param::FixtureLevel, window, i);
            let value = if self.audio {
                let [l, r] = input[i];
                level * f64::from(l.abs().max(r.abs()))
            } else {
                level
            };
            *sample = Sample {
                value,
                range: self.range,
            };
        }
    }
}

pub(super) struct Generator {
    processor: Box<dyn Source>,
    samples: [Sample; BLOCK],
    envelope_follower: bool,
}

impl Generator {
    pub fn new(node: &Node, rate: u32) -> Result<Box<Self>, EngineError> {
        Ok(Box::new(Self {
            processor: prepare(node, rate)?,
            samples: [Sample::default(); BLOCK],
            envelope_follower: node.kind == diva_domain::NodeKind::EnvelopeFollower,
        }))
    }

    pub fn reset(&mut self) {
        self.processor.reset();
    }

    pub fn lfo_phase(&self) -> Option<f64> {
        self.processor.lfo_phase()
    }

    pub fn render(
        &mut self,
        controls: &Parameters,
        window: Window,
        input: &[Frame],
    ) -> Result<(), Fault> {
        let block = &mut self.samples[..input.len()];
        self.processor.process(controls, window, input, block);
        for sample in block {
            if !sample.value.is_finite() {
                return Err(Fault::NonFinite);
            }
            sample.value = sample.value.clamp(sample.range.min(), 1.);
        }
        Ok(())
    }

    pub fn observe_envelope(&self, id: Id, len: usize, observer: &mut impl Observer) {
        if self.envelope_follower {
            observer.envelope(
                id,
                self.samples[..len].iter().map(|sample| sample.value as f32),
            );
        }
    }
}

struct Path {
    id: Id,
    source: usize,
    depth: Parameters,
    last: Sample,
}

enum Slot {
    Node,
    Band(usize),
    Send(usize),
}

pub(super) struct Destination {
    slot: Slot,
    key: Param,
    paths: Vec<Path>,
}

impl Destination {
    pub fn compile(
        project: &Project,
        node: &Node,
        slots: &BTreeMap<Id, usize>,
        controls: &mut Parameters,
        incoming: &mut [Route],
        clock: Clock,
    ) -> Result<Vec<Self>, EngineError> {
        let mut groups = BTreeMap::<Target, Vec<Path>>::new();
        if !node.disabled {
            for cable in project.connections.iter().filter(|c| c.to == node.id) {
                let Some(target) = cable.target else { continue };
                groups.entry(target).or_default().push(Path {
                    id: cable.id,
                    source: slots[&cable.from],
                    depth: Parameters::connection(project, cable, clock)?,
                    last: Sample::default(),
                });
            }
        }
        let mut targets = Vec::with_capacity(groups.len());
        for (target, paths) in groups {
            let slot = match target {
                Target::Node(..) => Slot::Node,
                Target::Layer(..) => unreachable!("Sampler layers are sampled when a note starts"),
                Target::Vst3(..) => unreachable!("Hosted parameters use plugin automation"),
                Target::Band(_, band, _) => Slot::Band(
                    node.bands
                        .iter()
                        .position(|b| b.id == band)
                        .expect("validated EQ band"),
                ),
                Target::Connection(id, _) => Slot::Send(
                    incoming
                        .iter()
                        .position(|r| r.id == id)
                        .expect("validated audio Send"),
                ),
            };
            let key = target.param();
            let destination = Self { slot, key, paths };
            destination
                .parameters(controls, incoming)
                .prepare_modulation(key);
            targets.push(destination);
        }
        Ok(targets)
    }

    fn parameters<'a>(
        &self,
        controls: &'a mut Parameters,
        incoming: &'a mut [Route],
    ) -> &'a mut Parameters {
        match self.slot {
            Slot::Node => controls,
            Slot::Band(index) => controls.band_mut(index),
            Slot::Send(index) => &mut incoming[index].parameters,
        }
    }

    /// Sends are consumed on input. Other controls use the output clock,
    /// so a processor's own reported latency already covers part of the wait.
    fn stage_delay(&self, latency: usize) -> usize {
        if matches!(self.slot, Slot::Send(_)) {
            0
        } else {
            latency
        }
    }

    pub fn incoming_latency(&self, states: &[Processing], latency: usize) -> usize {
        self.paths
            .iter()
            .map(|path| states[path.source].latency)
            .max()
            .unwrap_or_default()
            .saturating_sub(self.stage_delay(latency))
    }

    pub fn delay_lengths<'a>(
        &'a self,
        states: &'a [Processing],
        input: usize,
        latency: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let timestamp = input + self.stage_delay(latency);
        self.paths
            .iter()
            .map(move |path| timestamp - states[path.source].latency)
    }
}

impl Processing {
    pub(super) fn modulate(
        &mut self,
        op: &mut super::Operation,
        sources: &[Self],
        window: Window,
        len: usize,
        observer: &mut impl Observer,
    ) -> Result<(), Fault> {
        let mut delays = self.control_delays.iter_mut();
        let stage = self.stage.latency();
        for destination in &mut op.modulation {
            let origin = match destination.slot {
                Slot::Send(index) => op.incoming[index].origin,
                _ => op.origin,
            };
            let window = window.delayed(
                self.latency - stage + destination.stage_delay(stage),
                origin,
            );
            let params = destination.parameters(&mut op.controls, &mut op.incoming);
            let key = destination.key;
            let block = params.modulation_block(key, len);
            block.fill(0.);
            for path in &mut destination.paths {
                let Stage::Modulator(source) = &sources[path.source].stage else {
                    return Err(Fault::Topology);
                };
                let delay = delays.next().expect("one line per Modulation path");
                for (i, sum) in block.iter_mut().enumerate() {
                    let sample = delay.delay(source.samples[i], delay.len());
                    *sum += sample.value * path.depth.at(Param::Depth, window.at(i));
                    path.last = sample;
                }
            }
            let (base, value) = params.finish_modulation(key, window, len);
            for path in &destination.paths {
                observer.modulation(
                    path.id,
                    ModulationReading {
                        source: path.last.value,
                        range: path.last.range,
                        depth: path.depth.at(Param::Depth, window.at(len - 1)),
                        base,
                        value,
                    },
                );
            }
        }
        Ok(())
    }
}
