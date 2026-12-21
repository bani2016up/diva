//! Control-side compilation of automation. Rendering reads immutable point arrays.
use super::Window;
use crate::{EngineError, clock::Clock, dsp::amplitude};
use diva_domain::{Connection, Controls, Node, Param, Project, Target};

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Manual,
    Automated,
    Override,
}

#[derive(Clone, Copy)]
struct Ramp {
    start: u64,
    duration: u64,
    from: f32,
    to: f32,
}

struct Lane {
    key: Param,
    stepped: bool,
    source: Source,
    base: f64,
    static_gain: f32,
    points: Vec<(u64, f64)>,
    ramp: Option<Ramp>,
}

impl Lane {
    fn new(
        project: &Project,
        target: Target,
        base: f64,
        clock: Clock,
    ) -> Result<Self, EngineError> {
        let mut points = Vec::new();
        let (source, base) = match project.curve(target) {
            None => (Source::Manual, base),
            Some(curve) => {
                if let Some(value) = curve.override_value {
                    (Source::Override, value)
                } else {
                    for point in &curve.points {
                        points.push((clock.at(point.time)?, point.value));
                    }
                    (Source::Automated, base)
                }
            }
        };
        Ok(Self {
            key: target.param(),
            stepped: target.param().stepped(),
            source,
            base,
            static_gain: match target.param() {
                Param::Volume | Param::Send => amplitude(base),
                _ => 1.,
            },
            points,
            ramp: None,
        })
    }

    fn at(&self, frame: u64) -> f64 {
        if self.points.is_empty() {
            return self.base;
        }
        let index = self.points.partition_point(|p| p.0 <= frame);
        if index == 0 {
            return self.points[0].1;
        }
        let (start, a) = self.points[index - 1];
        if index == self.points.len() || self.stepped {
            return a;
        }
        let (end, b) = self.points[index];
        a + (b - a) * ((frame - start) as f64 / (end - start) as f64)
    }

    fn gain(&self, frame: u64, rendered: u64) -> f32 {
        if let Some(ramp) = self.ramp
            && let Some(elapsed) = rendered.checked_sub(ramp.start)
            && elapsed < ramp.duration
        {
            return ramp.from + (ramp.to - ramp.from) * (elapsed as f32 / ramp.duration as f32);
        }
        if self.points.is_empty() {
            self.static_gain
        } else {
            amplitude(self.at(frame))
        }
    }

    fn transition(&mut self, old: &Self, from: u64, window: Window, rate: u32) {
        let start = window.rendered;
        let duration = if self.source == old.source && self.base == old.base {
            // A tempo edit can move a curve endpoint in song time. Keep the
            // current level and only the unrendered part of the transition.
            let Some(ramp) = old.ramp else { return };
            let elapsed = start.saturating_sub(ramp.start);
            if elapsed >= ramp.duration {
                return;
            }
            ramp.duration - elapsed
        } else if self.source != Source::Automated || old.source == Source::Override {
            (u64::from(rate) * 5 + 500) / 1000
        } else {
            return;
        };
        self.ramp = Some(Ramp {
            start,
            duration,
            from: old.gain(from, start),
            to: self.gain(window.at(duration as usize), start + duration),
        });
    }
}

// Index only inside the prepared plan. Parameter identity in the project always uses Param.
pub(crate) struct Parameters {
    slots: Box<[usize]>,
    lanes: Box<[Lane]>,
    bands: Box<[Parameters]>,
}

impl Parameters {
    pub fn node(p: &Project, n: &Node, clock: Clock) -> Result<Self, EngineError> {
        let mut result = Self::compile(p, &n.controls, |key| Target::Node(n.id, key), clock)?;
        result.bands = n
            .bands
            .iter()
            .map(|band| {
                Self::compile(
                    p,
                    &band.controls,
                    |key| Target::Band(n.id, band.id, key),
                    clock,
                )
            })
            .collect::<Result<_, _>>()?;
        Ok(result)
    }
    pub fn connection(p: &Project, c: &Connection, clock: Clock) -> Result<Self, EngineError> {
        Self::compile(p, &c.controls, |key| Target::Connection(c.id, key), clock)
    }
    fn compile(
        p: &Project,
        controls: &Controls,
        target: impl Fn(Param) -> Target,
        clock: Clock,
    ) -> Result<Self, EngineError> {
        // Size the lookup from the registered keys, independent of enum declaration order.
        let count = controls
            .keys()
            .next_back()
            .map_or(0, |&key| key as usize + 1);
        let mut slots = vec![usize::MAX; count].into_boxed_slice();
        let mut lanes = Vec::with_capacity(controls.len());
        for (&key, &value) in controls {
            slots[key as usize] = lanes.len();
            lanes.push(Lane::new(p, target(key), value, clock)?);
        }
        Ok(Self {
            slots,
            lanes: lanes.into_boxed_slice(),
            bands: Box::default(),
        })
    }
    fn get(&self, key: Param) -> &Lane {
        &self.lanes[self.slots[key as usize]]
    }
    pub fn at(&self, key: Param, frame: u64) -> f64 {
        self.get(key).at(frame)
    }
    pub fn gain(&self, key: Param, window: Window, index: usize) -> f32 {
        self.get(key)
            .gain(window.at(index), window.rendered + index as u64)
    }
    pub fn transition(&mut self, old: &Self, from: u64, window: Window, rate: u32) {
        for lane in &mut self.lanes {
            if matches!(lane.key, Param::Volume | Param::Send) {
                lane.transition(old.get(lane.key), from, window, rate);
            }
        }
    }
    pub fn reset(&mut self) {
        for lane in &mut self.lanes {
            lane.ramp = None;
        }
    }
}

impl crate::dsp::EffectValues for (&Parameters, u64) {
    fn value(self, key: Param) -> f64 {
        self.0.at(key, self.1)
    }
    fn band(self, index: usize, key: Param) -> f64 {
        self.0.bands[index].at(key, self.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diva_domain::{Effect, NodeKind};

    #[test]
    fn frequency_lanes_do_not_apply_decibel_conversion() {
        let project = Project::new("Filter");
        let node = Node::new(NodeKind::Effect(Effect::Eq), "EQ", 0., 0.);
        let clock = Clock::new(&project, 48000).unwrap();
        let params = Parameters::node(&project, &node, clock).unwrap();
        assert_eq!(params.at(Param::ShelfFrequency, 0), 5000.);
        assert!(params.get(Param::ShelfFrequency).static_gain.is_finite());
    }
}
