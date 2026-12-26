use crate::{BLOCK, schedule::EVENT_BUDGET};
use diva_domain::ExpressionLane as Lane;
use diva_vst3::{Instance, NotePressure, ParameterPoint};

const CHANNELS: [Lane; 4] = [
    Lane::Sustain,
    Lane::PitchBend,
    Lane::Modulation,
    Lane::ChannelPressure,
];

struct Binding {
    id: u32,
    values: [Option<f64>; BLOCK],
    queued: bool,
    previous: Option<f64>,
}

pub(super) struct Midi {
    index: [Option<usize>; 4],
    bindings: Vec<Binding>,
    points: Vec<ParameterPoint>,
    pub pressure: Vec<NotePressure>,
    seen: u8,
    pedal_return: Option<usize>,
}

impl Midi {
    pub fn new(instance: &Instance) -> Self {
        let mapped = CHANNELS.map(|lane| instance.midi_parameter(lane));
        let mut ids = mapped.into_iter().flatten().collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        let index = mapped.map(|id| id.map(|id| ids.binary_search(&id).expect("mapped ID")));
        Self {
            index,
            points: Vec::with_capacity(ids.len() * BLOCK),
            bindings: ids
                .into_iter()
                .map(|id| Binding {
                    id,
                    values: [None; BLOCK],
                    queued: false,
                    previous: instance
                        .prepared_parameters()
                        .get(&id)
                        .map(|p| p.value)
                        .or_else(|| {
                            let lane = mapped.iter().position(|key| *key == Some(id))?;
                            Some(if CHANNELS[lane] == Lane::PitchBend {
                                0.5
                            } else {
                                0.
                            })
                        }),
                })
                .collect(),
            pressure: Vec::with_capacity(EVENT_BUDGET + 128),
            seen: 0,
            pedal_return: None,
        }
    }

    pub fn event(&mut self, offset: usize, lane: Lane, value: u16) -> bool {
        let index = match lane {
            Lane::Sustain => 0,
            Lane::PitchBend => 1,
            Lane::Modulation => 2,
            Lane::ChannelPressure => 3,
            Lane::NotePressure(pitch) => {
                if self.pressure.len() == self.pressure.capacity() {
                    return false;
                }
                self.pressure.push(NotePressure {
                    offset,
                    pitch,
                    pressure: value as u8,
                });
                return true;
            }
        };
        if let Some(key) = self.index[index] {
            self.seen |= 1 << index;
            let binding = &mut self.bindings[key];
            if lane == Lane::Sustain {
                if let Some(at) = self.pedal_return.take()
                    && at < offset
                {
                    binding.values[at] = Some(1.);
                    binding.queued = true;
                }
                if value == 127
                    && binding.values[offset] == Some(0.)
                    && binding.values[..offset]
                        .iter()
                        .rev()
                        .flatten()
                        .next()
                        .copied()
                        .or(binding.previous)
                        == Some(1.)
                {
                    // One VST3 parameter queue cannot express both pedal
                    // transitions at one sample. Keep pedal-up there so the
                    // instrument can release the previous phrase's notes.
                    self.pedal_return = Some(offset + 1);
                    return true;
                }
            }
            binding.values[offset] = Some(if lane == Lane::PitchBend {
                0.5 + Lane::bend(value) * 0.5
            } else {
                f64::from(value) / 127.
            });
            binding.queued = true;
        }
        true
    }

    pub fn reset(&mut self) {
        self.pedal_return = None;
        self.pressure.clear();
        for (index, binding) in self.bindings.iter_mut().enumerate() {
            binding.values.fill(None);
            if Some(index) != self.index[0] {
                binding.previous = None;
            }
            binding.queued = false;
        }
        for (index, lane) in CHANNELS.into_iter().enumerate() {
            if self.seen & (1 << index) != 0 {
                self.event(0, lane, lane.neutral());
            }
        }
    }

    pub fn collect(&mut self, frames: usize) {
        self.points.clear();
        if let Some(at) = self.pedal_return {
            if at < frames {
                let key = self.index[0].expect("mapped pedal");
                let binding = &mut self.bindings[key];
                binding.values[at] = Some(1.);
                binding.queued = true;
                self.pedal_return = None;
            } else {
                self.pedal_return = Some(at - frames);
            }
        }
        for binding in &mut self.bindings {
            if !std::mem::take(&mut binding.queued) {
                continue;
            }
            let mut last = None;
            for (offset, value) in binding.values[..frames].iter_mut().enumerate() {
                let Some(value) = value.take() else { continue };
                // VST3 parameter queues can interpolate between values.
                // Anchor the old value immediately before a MIDI step.
                if offset > 0
                    && last != Some(offset - 1)
                    && let Some(previous) = binding.previous
                {
                    self.points.push(ParameterPoint {
                        id: binding.id,
                        offset: offset - 1,
                        value: previous,
                    });
                }
                self.points.push(ParameterPoint {
                    id: binding.id,
                    offset,
                    value,
                });
                binding.previous = Some(value);
                last = Some(offset);
            }
        }
    }

    pub fn points(&self) -> &[ParameterPoint] {
        &self.points
    }
}
