//! Control-side compilation of automation. Rendering reads immutable point arrays.
use super::Window;
use crate::{
    EngineError,
    clock::Clock,
    dsp::{EffectValues, amplitude},
};
use diva_domain::{Connection, Controls, Id, Node, Param, Project, Target};

/// Use the same keys for pending edit coalescing and audible gain ramps.
pub(crate) fn is_ramped_gain(key: Param) -> bool {
    matches!(key, Param::Volume | Param::Send | Param::Gain)
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Manual,
    Automated,
    Override,
}

#[derive(Clone, Copy)]
struct GainOrigin {
    source: Source,
    base_curve: bool,
    base: f64,
    level: f32,
    remaining: u64,
}

struct GainTransition {
    start: u64,
    origin: GainOrigin,
    // Zero retains the boundary state without smoothing scheduled points.
    duration: u64,
    to: f32,
}

struct Lane {
    key: Param,
    stepped: bool,
    source: Source,
    base: f64,
    static_gain: f32,
    points: Vec<(u64, f64)>,
    transition: Option<GainTransition>,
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
            static_gain: if is_ramped_gain(target.param()) {
                amplitude(base)
            } else {
                1.
            },
            points,
            transition: None,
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

    fn ramped_gain(&self, rendered: u64) -> Option<f32> {
        let ramp = self.transition.as_ref()?;
        let elapsed = rendered.checked_sub(ramp.start)?;
        let from = ramp.origin.level;
        (elapsed < ramp.duration)
            .then(|| from + (ramp.to - from) * (elapsed as f32 / ramp.duration as f32))
    }

    fn scheduled_gain(&self, frame: u64) -> f32 {
        if self.points.is_empty() {
            self.static_gain
        } else {
            amplitude(self.at(frame))
        }
    }

    fn gain(&self, frame: u64, rendered: u64) -> f32 {
        self.ramped_gain(rendered)
            .unwrap_or_else(|| self.scheduled_gain(frame))
    }

    // AddCurve creates a single point at time zero with the manual value.
    fn is_base_curve(&self) -> bool {
        self.points.as_slice() == [(0, self.base)]
    }

    fn origin_at(&self, frame: u64, rendered: u64) -> GainOrigin {
        // Several scores can arrive before another sample is rendered. Every
        // change at this boundary must start from the same audible state.
        let remaining = match &self.transition {
            Some(change) if change.start == rendered => return change.origin,
            Some(change) => change
                .duration
                .saturating_sub(rendered.saturating_sub(change.start)),
            None => 0,
        };
        GainOrigin {
            source: self.source,
            base_curve: self.is_base_curve(),
            base: self.base,
            level: self.gain(frame, rendered),
            remaining,
        }
    }

    fn transition_from(&mut self, origin: GainOrigin, window: Window, rate: u32) {
        // Linking the dial at its current value or undoing that link keeps
        // the direct edit's original deadline. Other points stay scheduled.
        let linked = origin.source == Source::Manual && self.is_base_curve();
        let unlinked = origin.base_curve && self.source == Source::Manual;
        let duration = if self.base == origin.base
            && (self.source == origin.source || linked || unlinked)
        {
            origin.remaining
        } else if self.source != Source::Automated || origin.source == Source::Override || linked {
            (u64::from(rate) * 5 + 500) / 1000
        } else {
            0
        };
        self.transition = Some(GainTransition {
            start: window.rendered,
            origin,
            duration,
            to: if duration == 0 {
                origin.level
            } else {
                self.scheduled_gain(window.at(duration as usize))
            },
        });
    }
}

// Index only inside the prepared plan. Parameter identity in the project always uses Param.
pub(crate) struct Parameters {
    slots: Box<[usize]>,
    lanes: Box<[Lane]>,
    bands: Box<[Parameters]>,
    // DSP reads bands in signal order. Score changes pair them in stable ID
    // order, prepared here to avoid sorting or searching on the audio thread.
    band_slots: Box<[(Id, usize)]>,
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
        result.band_slots = n
            .bands
            .iter()
            .enumerate()
            .map(|(slot, band)| (band.id, slot))
            .collect();
        result.band_slots.sort_unstable_by_key(|&(id, _)| id);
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
            band_slots: Box::default(),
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
    pub fn effect_values(&self, window: Window, index: usize) -> impl EffectValues + '_ {
        FrameValues {
            controls: self,
            frame: window.at(index),
            rendered: window.rendered + index as u64,
        }
    }

    pub fn transition(&mut self, old: &Self, from: u64, window: Window, rate: u32) {
        for lane in &mut self.lanes {
            if is_ramped_gain(lane.key) {
                let origin = old.get(lane.key).origin_at(from, window.rendered);
                lane.transition_from(origin, window, rate);
            }
        }
        // Plan::refresh requires the same band identities. Structural edits
        // get a new plan and never inherit another band's gain history.
        for (&(id, slot), &(previous, old_slot)) in self.band_slots.iter().zip(&old.band_slots) {
            if id == previous {
                self.bands[slot].transition(&old.bands[old_slot], from, window, rate);
            }
        }
    }

    pub fn resume_gains(&mut self, window: Window, rate: u32) {
        for lane in &mut self.lanes {
            if lane.source == Source::Automated && lane.ramped_gain(window.rendered).is_some() {
                let origin = lane.origin_at(window.start, window.rendered);
                lane.transition_from(origin, window, rate);
            }
        }
        for band in &mut self.bands {
            band.resume_gains(window, rate);
        }
    }

    pub fn reset(&mut self) {
        for lane in &mut self.lanes {
            lane.transition = None;
        }
        for band in &mut self.bands {
            band.reset();
        }
    }
}

#[derive(Clone, Copy)]
struct FrameValues<'a> {
    controls: &'a Parameters,
    frame: u64,
    rendered: u64,
}

impl EffectValues for FrameValues<'_> {
    fn value(self, key: Param) -> f64 {
        self.controls.at(key, self.frame)
    }
    fn band(self, index: usize, key: Param) -> f64 {
        let lane = self.controls.bands[index].get(key);
        if key == Param::Gain
            && let Some(gain) = lane.ramped_gain(self.rendered)
        {
            // The shelf expects dB. Only an active manual transition is in
            // linear amplitude. Scheduled points retain their full precision.
            return 20. * f64::from(gain).log10();
        }
        lane.at(self.frame)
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
