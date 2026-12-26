//! Control-side compilation of automation. Rendering reads immutable point arrays.
use super::{Frame, Window, listen::Tap};
use crate::{
    EngineError,
    clock::Clock,
    dsp::{EffectValues, RhythmTiming, parameter_gain},
};
use diva_domain::{Connection, Controls, Division, Id, Node, Param, Point, Project, Target, Time};

/// Use the same keys for pending edit coalescing and audible gain ramps.
pub(crate) fn is_ramped_gain(key: Param) -> bool {
    matches!(
        key,
        Param::Volume
            | Param::Send
            | Param::Gain
            | Param::LimiterDrive
            | Param::UtilityGain
            | Param::GateRange
            | Param::DrumGateRange
            | Param::ConvolutionGain
            | Param::VocoderLevel
    ) || key.is_multiband_output()
}

/// Return the editor value in whole-note fractions or the control's physical units.
/// During playback, bends, timing parameters and transitions follow the rendered frames.
/// Stopped edits keep the exact musical cursor. Overrides always win.
pub fn control_value_at(
    project: &Project,
    target: Target,
    cursor: Time,
    playback_rate: Option<u32>,
) -> Option<f64> {
    if let Some(rate) = playback_rate
        && let Some(curve) = project.curve(target)
        && curve.override_value.is_none()
        && let Ok(clock) = Clock::new(project, rate)
        && let Ok(frame) = clock.at(cursor)
    {
        // The MIDI scheduler applies source switches and chord processing
        // before converting gates to frames. Audio switches use frame time.
        if curve.stepped()
            && let Target::Node(id, _) = target
            && project
                .node(id)
                .and_then(|node| node.kind.output(diva_domain::Port::Out))
                == Some(diva_domain::Signal::Midi)
        {
            return Some(curve.automated_value(cursor));
        }
        // Straight legacy controls preserve exact musical readouts inside
        // their spans. At a rounded boundary the rendered side wins.
        if target.param().timing().is_none() {
            let at = curve.points.partition_point(|p| p.time <= cursor);
            // Velocity Scale is sampled once per attack. Preserve its musical
            // timing unless the note falls on an audible bent transition.
            if target.param() == Param::VelocityScale {
                let (left, right) = curve.points.split_at(at);
                if !matches!((left.last(), right.first()),
                    (Some(a), Some(b)) if a.bend != 0. && a.value != b.value)
                {
                    return Some(curve.automated_value(cursor));
                }
            }
            if curve.points[..at].last().is_none_or(|p| {
                p.bend == 0. && p.source.is_none() && clock.at(p.time).is_ok_and(|f| f < frame)
            }) && curve
                .points
                .get(at)
                .is_none_or(|p| clock.at(p.time).is_ok_and(|f| f > frame))
            {
                return Some(curve.automated_value(cursor));
            }
        }
        // Only convert the points visited by binary search. The callback
        // uses the same lookup on its precomputed (frame, value) pairs.
        return Some(value_at_frame(
            &curve.points,
            curve.base,
            curve.stepped(),
            frame,
            |point| {
                (
                    clock.at(point.time).unwrap_or(u64::MAX),
                    point.value,
                    point.bend,
                    render_source(point, clock).unwrap_or(None),
                )
            },
        ));
    }
    project.control_value(target, cursor)
}

#[derive(Clone, Copy)]
struct FrameSource {
    start: u64,
    end: u64,
    from: f64,
    to: f64,
    bend: f64,
}

type FramePoint = (u64, f64, f64, Option<FrameSource>);

fn render_source(point: &Point, clock: Clock) -> Result<Option<FrameSource>, EngineError> {
    let Some(s) = &point.source else {
        return Ok(None);
    };
    Ok(Some(FrameSource {
        start: clock.at(s.start)?,
        end: clock.at(s.end)?,
        from: s.from,
        to: s.to,
        bend: s.bend,
    }))
}

fn value_at_frame<P>(
    points: &[P],
    base: f64,
    stepped: bool,
    frame: u64,
    read: impl Fn(&P) -> FramePoint,
) -> f64 {
    if points.is_empty() {
        return base;
    }
    // Approach the first point on a shared frame and take the last at that frame.
    let index = points.partition_point(|p| read(p).0 <= frame);
    if index == 0 {
        return read(&points[0]).1;
    }
    let (start, a, bend, source) = read(&points[index - 1]);
    if index == points.len() || stepped {
        return a;
    }
    if let Some(s) = source {
        // A nonempty subinterval always spans at least one source frame.
        return Point::interpolate(
            s.from,
            s.to,
            s.bend,
            (frame - s.start) as f64 / (s.end - s.start) as f64,
        );
    }
    let (end, b, _, _) = read(&points[index]);
    Point::interpolate(a, b, bend, (frame - start) as f64 / (end - start) as f64)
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
    // A manual ramp can outlive the creation of its automation lane.
    target_source: Source,
    // Zero retains the boundary state without smoothing scheduled points.
    duration: u64,
    to: f32,
}

pub(super) struct Lane {
    key: Param,
    stepped: bool,
    source: Source,
    base_curve: bool,
    base: f64,
    static_gain: f32,
    points: Vec<FramePoint>,
    // Index incoming points by musical equality, before sample rounding.
    jumps: Vec<usize>,
    transition: Option<GainTransition>,
    // Only connected lanes have a block. Index by callback offset because a
    // frozen transport can still carry a changing detector signal.
    modulation: Option<Box<[f64; crate::BLOCK]>>,
}

impl Lane {
    fn new(
        project: &Project,
        target: Target,
        base: f64,
        clock: Clock,
    ) -> Result<Self, EngineError> {
        // Resolve whole-note fractions once on the control thread. A BPM edit
        // publishes a new score without rebuilding or clearing the processors.
        let key = target.param();
        let physical = |raw, synced| {
            if synced && (key.is_delay_time() || key == Param::ConvolutionPreDelay) {
                return clock.delay_ms(Division::from_fraction(raw).ok_or(EngineError::Timing)?);
            }
            key.physical(raw, synced, project.bpm)
                .ok_or(EngineError::Timing)
        };
        let mut points = Vec::new();
        let mut jumps = Vec::new();
        let mut stepped = key.stepped();
        let (source, base, base_curve) =
            match project.curve(target) {
                None => {
                    let value = if key.timing().is_some()
                        && let Some(division) = project.base_division(target)
                    {
                        physical(division.fraction(), true)?
                    } else {
                        base
                    };
                    (Source::Manual, value, false)
                }
                Some(curve) => {
                    if let Some(value) = curve.override_value {
                        (
                            Source::Override,
                            physical(value, curve.override_synced)?,
                            false,
                        )
                    } else {
                        // Recognize AddCurve's initial point before rounding musical
                        // time to frames. A moved point can still land on frame zero.
                        stepped = curve.stepped();
                        let base_curve = matches!(curve.points.as_slice(), [point]
                        if point.time == Time::ZERO && point.value == curve.base);
                        jumps.extend(
                            curve.points.windows(2).enumerate().filter_map(|(i, pair)| {
                                (pair[0].time == pair[1].time).then_some(i)
                            }),
                        );
                        for point in &curve.points {
                            points.push((
                                clock.at(point.time)?,
                                physical(point.value, curve.synced)?,
                                point.bend,
                                render_source(point, clock)?,
                            ));
                        }
                        (
                            Source::Automated,
                            physical(curve.base, curve.synced)?,
                            base_curve,
                        )
                    }
                }
            };
        Ok(Self {
            key,
            stepped,
            source,
            base_curve,
            base,
            static_gain: if is_ramped_gain(target.param()) {
                parameter_gain(key, base)
            } else {
                1.
            },
            points,
            jumps,
            transition: None,
            modulation: None,
        })
    }

    pub(super) fn vst_constant(&self, automatable: bool) -> Option<f64> {
        (self.points.is_empty() || !automatable).then_some(self.base)
    }

    pub(super) fn at(&self, frame: u64) -> f64 {
        value_at_frame(&self.points, self.base, self.stepped, frame, |&point| point)
    }

    fn base_at(&self, frame: u64, rendered: u64) -> f64 {
        // A live ramp uses linear amplitude. Map Utility's hard silence
        // back to its finite lower endpoint before applying modulation.
        self.ramped_gain(rendered).map_or_else(
            || self.at(frame),
            |gain| (20. * f64::from(gain).log10()).max(self.key.spec().min),
        )
    }

    fn sample(&self, frame: u64, rendered: u64, index: usize) -> f64 {
        self.modulation
            .as_ref()
            .map_or_else(|| self.base_at(frame, rendered), |block| block[index])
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
            parameter_gain(self.key, self.at(frame))
        }
    }

    fn gain(&self, frame: u64, rendered: u64) -> f32 {
        self.ramped_gain(rendered)
            .unwrap_or_else(|| self.scheduled_gain(frame))
    }

    fn sample_gain(&self, frame: u64, rendered: u64, index: usize) -> f32 {
        self.modulation.as_ref().map_or_else(
            || self.gain(frame, rendered),
            |block| parameter_gain(self.key, block[index]),
        )
    }

    fn origin_at(&self, frame: u64, rendered: u64) -> GainOrigin {
        // Several scores can arrive before another sample is rendered. Every
        // change at this boundary must start from the same audible state.
        let (source, remaining) = match &self.transition {
            Some(change) if change.start == rendered => return change.origin,
            Some(change) => {
                let elapsed = rendered.saturating_sub(change.start);
                if elapsed < change.duration {
                    (change.target_source, change.duration - elapsed)
                } else {
                    (self.source, 0)
                }
            }
            None => (self.source, 0),
        };
        GainOrigin {
            source,
            base_curve: self.base_curve,
            base: self.base,
            level: self.gain(frame, rendered),
            remaining,
        }
    }

    // A ramp can cross a queued wrap or a clock change. Inspect at most
    // five milliseconds of queued frames, then project the continuing input.
    fn jump_in_ramp(&self, window: Window, duration: u64) -> Option<(u64, usize)> {
        let next = |frame| self.jumps.partition_point(|&i| self.points[i].0 < frame);
        let wrap = window.next_wrap().filter(|(offset, _)| *offset <= duration);
        let last = wrap.as_ref().map_or(duration, |(offset, _)| offset - 1);
        // Initial blank delay slots do not represent any scheduled point.
        let skip = window.preroll();
        let mut previous = window.at(skip);
        let mut first = next(previous);
        for offset in skip..=window.delay.min(duration as usize) {
            let frame = window.at(offset);
            if frame < previous {
                first = next(frame);
            }
            if let Some(&i) = self.jumps.get(first) {
                let advance = self.points[i].0.saturating_sub(frame);
                if advance == 0
                    || (offset == window.delay && window.moving && advance <= last - offset as u64)
                {
                    return Some((offset as u64 + advance, i));
                }
            }
            previous = frame;
        }
        let (offset, range) = wrap?;
        let &i = self.jumps.get(next(range.start))?;
        let frame = self.points[i].0;
        if frame < range.end && frame - range.start <= duration - offset {
            return Some((offset + (frame - range.start), i));
        }
        None
    }

    fn ramp_target(&self, window: Window, duration: u64) -> (u64, f32) {
        if !self.jumps.is_empty()
            && let Some((until, i)) = self.jump_in_ramp(window, duration)
        {
            // A distinct earlier point may round to this same frame.
            // Lane::at approaches its first level, then takes the last.
            let incoming = self.points[..i].partition_point(|p| p.0 < self.points[i].0);
            return (until, parameter_gain(self.key, self.points[incoming].1));
        }
        (duration, self.scheduled_gain(window.at(duration as usize)))
    }

    fn transition_from(&mut self, origin: GainOrigin, window: Window, rate: u32) {
        // The initial point carries a direct edit until the user supplies
        // actual automation. A return from an override already targets the
        // curve, so editing its points only retargets the remaining ramp.
        let target_source = if origin.source == Source::Manual && self.base_curve {
            Source::Manual
        } else {
            self.source
        };
        let unlinked = origin.base_curve && self.source == Source::Manual;
        let duration = if self.base == origin.base && (target_source == origin.source || unlinked) {
            origin.remaining
        } else if target_source != Source::Automated || origin.source == Source::Override {
            (u64::from(rate) * 5 + 500) / 1000
        } else {
            0
        };
        let (duration, to) = if duration == 0 {
            (0, origin.level)
        } else {
            self.ramp_target(window, duration)
        };
        self.transition = Some(GainTransition {
            start: window.rendered,
            origin,
            target_source,
            duration,
            to,
        });
    }
}

// Index only inside the prepared plan. Parameter identity in the project always uses Param.
pub(crate) struct Parameters {
    slots: Box<[usize]>,
    lanes: Box<[Lane]>,
    bands: Box<[Parameters]>,
    vst: Box<[(u32, Lane)]>,
    layers: Box<[Parameters]>,
    // DSP reads bands in signal order. Score changes pair them in stable ID
    // order, prepared here to avoid sorting or searching on the audio thread.
    band_slots: Box<[(Id, usize)]>,
}

impl Parameters {
    pub fn node(p: &Project, n: &Node, clock: Clock) -> Result<Self, EngineError> {
        let mut result = Self::compile(p, &n.controls, |key| Target::Node(n.id, key), clock)?;
        result.vst = n
            .vst_parameters
            .iter()
            .map(|(&id, parameter)| {
                Lane::new(p, Target::Vst3(n.id, id), parameter.value, clock).map(|lane| (id, lane))
            })
            .collect::<Result<_, _>>()?;
        result.layers = n
            .layers()
            .iter()
            .map(|layer| {
                Self::compile(
                    p,
                    &layer.controls,
                    |key| Target::Layer(n.id, layer.id, key),
                    clock,
                )
            })
            .collect::<Result<_, _>>()?;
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
            vst: Box::default(),
            layers: Box::default(),
            band_slots: Box::default(),
        })
    }
    pub(super) fn vst(&self, id: u32) -> Option<&Lane> {
        self.vst
            .binary_search_by_key(&id, |(key, _)| *key)
            .ok()
            .map(|slot| &self.vst[slot].1)
    }
    fn get(&self, key: Param) -> &Lane {
        &self.lanes[self.slots[key as usize]]
    }
    fn get_mut(&mut self, key: Param) -> &mut Lane {
        &mut self.lanes[self.slots[key as usize]]
    }
    pub(super) fn band_mut(&mut self, index: usize) -> &mut Self {
        &mut self.bands[index]
    }
    pub(super) fn prepare_modulation(&mut self, key: Param) {
        self.get_mut(key).modulation = Some(Box::new([0.; crate::BLOCK]));
    }
    pub(super) fn modulated(&self, key: Param) -> bool {
        self.get(key).modulation.is_some()
    }
    pub(super) fn modulation_block(&mut self, key: Param, len: usize) -> &mut [f64] {
        &mut self
            .get_mut(key)
            .modulation
            .as_mut()
            .expect("prepared target")[..len]
    }
    pub(super) fn finish_modulation(
        &mut self,
        key: Param,
        window: Window,
        len: usize,
    ) -> (f64, f64) {
        let lane = self.get_mut(key);
        let spec = key.spec();
        let mut last = (0., 0.);
        for i in 0..len {
            let base = lane.base_at(window.at(i), window.rendered + i as u64);
            let sample = &mut lane.modulation.as_mut().expect("prepared target")[i];
            *sample = spec.modulated(base, *sample);
            last = (base, *sample);
        }
        last
    }
    pub fn sample(&self, key: Param, window: Window, index: usize) -> f64 {
        self.get(key)
            .sample(window.at(index), window.rendered + index as u64, index)
    }
    pub(super) fn layer(&self, index: usize, key: Param, frame: u64) -> f64 {
        self.layers[index].at(key, frame)
    }
    pub fn at(&self, key: Param, frame: u64) -> f64 {
        self.get(key).at(frame)
    }
    pub fn gain(&self, key: Param, window: Window, index: usize) -> f32 {
        self.get(key)
            .sample_gain(window.at(index), window.rendered + index as u64, index)
    }
    pub(super) fn band_slots(&self) -> &[(Id, usize)] {
        &self.band_slots
    }

    pub(super) fn band_index(&self, id: Id) -> Option<usize> {
        let index = self
            .band_slots
            .binary_search_by_key(&id, |(id, _)| *id)
            .ok()?;
        Some(self.band_slots[index].1)
    }

    pub fn effect_values(&self, window: Window, index: usize) -> FrameValues<'_> {
        FrameValues {
            controls: self,
            index,
            monitor: None,
            rhythm: RhythmTiming::default(),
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
        let mut previous = old.band_slots.iter().peekable();
        for &(id, slot) in &self.band_slots {
            while previous.peek().is_some_and(|&&(old_id, _)| old_id < id) {
                previous.next();
            }
            if let Some(&(_, old_slot)) = previous.next_if(|&&(old_id, _)| old_id == id) {
                self.bands[slot].transition(&old.bands[old_slot], from, window, rate);
            }
        }
    }

    pub fn resume_gains(&mut self, window: Window, rate: u32) {
        for lane in &mut self.lanes {
            if lane.source == Source::Automated && lane.ramped_gain(window.rendered).is_some() {
                let origin = lane.origin_at(window.at(0), window.rendered);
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
pub(crate) struct FrameValues<'a> {
    monitor: Option<(Tap<'a>, usize)>,
    rhythm: RhythmTiming,
    controls: &'a Parameters,
    index: usize,
    frame: u64,
    rendered: u64,
}

impl<'a> FrameValues<'a> {
    pub(super) fn with_rhythm(mut self, effect: diva_domain::Effect, window: Window) -> Self {
        if effect.rhythm_parameters().is_some() {
            self.rhythm = window.rhythm_timing(self.index);
        }
        self
    }

    pub(super) fn with_monitor(
        mut self,
        tap: Option<Tap<'a>>,
        effect: diva_domain::Effect,
        index: usize,
    ) -> Self {
        self.monitor = tap.filter(|t| t.matches(effect)).map(|t| (t, index));
        self
    }
}

impl EffectValues for FrameValues<'_> {
    fn rhythm_timing(self) -> RhythmTiming {
        self.rhythm
    }

    fn gain(self, key: Param) -> f32 {
        self.controls
            .get(key)
            .sample_gain(self.frame, self.rendered, self.index)
    }

    fn listening_to_band(self, band: Option<usize>) -> bool {
        self.monitor.is_some_and(|(tap, _)| tap.selected(band))
    }

    fn monitor(self, sample: Frame) {
        if let Some((tap, index)) = self.monitor {
            tap.write(index, sample);
        }
    }

    fn value(self, key: Param) -> f64 {
        self.controls
            .get(key)
            .sample(self.frame, self.rendered, self.index)
    }
    fn band(self, index: usize, key: Param) -> f64 {
        self.controls.bands[index]
            .get(key)
            .sample(self.frame, self.rendered, self.index)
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
