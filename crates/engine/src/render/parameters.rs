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
    source: Source,
    base: f64,
    static_gain: f32,
    points: Vec<(u64, f64)>,
    // First incoming point at each discontinuity, compiled outside the callback.
    jumps: Vec<usize>,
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
        let jumps = points
            .windows(2)
            .enumerate()
            .filter_map(|(i, pair)| {
                (pair[0].0 == pair[1].0 && (i == 0 || points[i - 1].0 != pair[0].0)).then_some(i)
            })
            .collect();
        Ok(Self {
            jumps,
            key: target.param(),
            source,
            base,
            static_gain: amplitude(base),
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
        if index == self.points.len() || self.key.stepped() {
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

    fn ramp_target(&self, window: Window, duration: u64) -> (u64, f32) {
        if window.moving && !self.jumps.is_empty() {
            let first = self
                .jumps
                .partition_point(|&i| self.points[i].0 < window.start);
            if let Some(&i) = self.jumps.get(first) {
                let (frame, incoming) = self.points[i];
                let until = frame - window.start;
                if until <= duration {
                    // Approach the incoming value. At the boundary, gain()
                    // reads the outgoing point directly from the schedule.
                    return (until, amplitude(incoming));
                }
            }
        }
        (duration, amplitude(self.at(window.at(duration as usize))))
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
        let (duration, to) = self.ramp_target(window, duration);
        self.ramp = Some(Ramp {
            start,
            duration,
            from: old.gain(from, start),
            to,
        });
    }
}

// Index only inside the prepared plan. Parameter identity in the project always uses Param.
const COUNT: usize = Param::Effect as usize + 1;
pub(crate) struct Parameters {
    slots: [u8; COUNT],
    lanes: Box<[Lane]>,
}

impl Parameters {
    pub fn node(p: &Project, n: &Node, clock: Clock) -> Result<Self, EngineError> {
        Self::compile(p, &n.controls, |key| Target::Node(n.id, key), clock)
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
        let mut slots = [u8::MAX; COUNT];
        let mut lanes = Vec::with_capacity(controls.len());
        for (&key, &value) in controls {
            slots[key as usize] = lanes.len() as u8;
            lanes.push(Lane::new(p, target(key), value, clock)?);
        }
        Ok(Self {
            slots,
            lanes: lanes.into_boxed_slice(),
        })
    }
    fn get(&self, key: Param) -> &Lane {
        &self.lanes[self.slots[key as usize] as usize]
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
