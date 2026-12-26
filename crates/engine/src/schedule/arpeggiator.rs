//! Sweep MIDI input and automation boundaries against the Arpeggiator clock.
//! Build absolute, sample-rate-independent gates for every downstream consumer.
use super::{Contribution, Gate, NoteKey, deduplicate};
use crate::EngineError;
use diva_domain::{ArpeggioStyle, Groove, Id, Meter, Mode, Param, Project, Target, Time};
use std::collections::{BTreeMap, HashMap};

const GENERATION_LIMIT: usize = 262_144;
const BEAT_DIVISIONS: &[(i64, i64)] = &[
    (1, 32),
    (1, 16),
    (1, 12),
    (1, 8),
    (1, 6),
    (1, 4),
    (1, 3),
    (1, 2),
    (1, 1),
];

#[derive(Default)]
struct Boundary {
    arrivals: Vec<usize>,
    releases: Vec<usize>,
    source_switch: bool,
}

pub(super) fn compile(
    project: &Project,
    id: Id,
    input: &[Gate],
    source_switches: &[Time],
) -> Result<(Vec<Gate>, Vec<Time>), EngineError> {
    let controls = Controls { project, id };
    if input.is_empty()
        || controls.on(Param::Bypass, Time::ZERO) && controls.curve(Param::Bypass).is_none()
    {
        return Ok((input.to_vec(), Vec::new()));
    }
    let mut boundaries = BTreeMap::<Time, Boundary>::new();
    for (index, gate) in input.iter().enumerate() {
        boundaries
            .entry(gate.start)
            .or_default()
            .arrivals
            .push(index);
        boundaries.entry(gate.end).or_default().releases.push(index);
    }
    for &at in source_switches {
        boundaries.entry(at).or_default().source_switch = true;
    }
    let mut bypass_switches = Vec::new();
    for key in [
        Param::Bypass,
        Param::ArpHold,
        Param::ArpRetrigger,
        Param::ArpInterval,
    ] {
        let Some(curve) = controls.curve(key) else {
            continue;
        };
        let mut previous = controls.number(key, Time::ZERO);
        for point in &curve.points {
            if point.value == previous {
                continue;
            }
            previous = point.value;
            boundaries.entry(point.time).or_default();
            if key == Param::Bypass {
                bypass_switches.push(point.time);
            }
        }
    }

    let mut boundaries = boundaries.into_iter().peekable();
    let mut bypass = controls.on(Param::Bypass, Time::ZERO);
    let mut chord = Chord::default();
    let mut pattern = Pattern::new(id);
    let mut clock = PatternClock::default();
    let mut output = Output::default();
    let mut feed = Feed {
        project,
        gates: input,
        switches: source_switches,
        sources: HashMap::new(),
        muted: HashMap::new(),
    };
    while let Some(at) = [boundaries.peek().map(|(at, _)| *at), clock.step, clock.beat]
        .into_iter()
        .flatten()
        .min()
        .filter(|&at| at < project.length)
    {
        let next_switch = bypass_switches.partition_point(|&switch| switch <= at);
        let phase_start = next_switch
            .checked_sub(1)
            .map_or(Time::ZERO, |i| bypass_switches[i]);
        let phase_end = bypass_switches
            .get(next_switch)
            .copied()
            .unwrap_or(project.length);
        let mut restart_on_note = false;
        let mut replacement = false;
        let mut was_active = !pattern.keys.is_empty();
        if let Some((_, boundary)) = boundaries.next_if(|(time, _)| *time == at) {
            let next_bypass = controls.on(Param::Bypass, at);
            if next_bypass != bypass {
                chord = Chord::default();
                was_active = false;
                bypass = next_bypass;
            }
            if bypass {
                for index in boundary.arrivals {
                    output.passthrough(input[index].clone(), phase_end);
                }
                clock.stop();
                pattern.update_keys(Vec::new());
                continue;
            }
            restart_on_note = !boundary.arrivals.is_empty();
            replacement = chord.apply(&mut feed, boundary, controls.on(Param::ArpHold, at), at);
            pattern.update_keys(chord.keys());
        }
        if pattern.keys.is_empty() {
            clock.stop();
            continue;
        }
        let retrigger = controls.integer(Param::ArpRetrigger, at);
        let fresh = !was_active || replacement && clock.step.is_none();
        let mut on_beat = false;
        clock.beat = if retrigger == 2 {
            let (on_boundary, next) = grid_boundary(at, controls.beat_interval(at))?;
            on_beat = on_boundary;
            Some(next)
        } else {
            None
        };
        if fresh || retrigger == 1 && restart_on_note || on_beat {
            clock.restart(at, fresh || controls.on(Param::ArpVelocityReset, at));
            output.restarts.push(at);
        }
        if clock.step == Some(at) {
            output.tick(
                controls,
                &mut pattern,
                &mut clock,
                &mut feed,
                at,
                (phase_start, phase_end),
            )?;
        }
    }

    Ok((output.finish(id), output.restarts))
}

/// Independent contributions from a Combiner can sustain one logical input
/// pitch. Keep their source identities through generated gates and score swaps.
struct Feed<'a> {
    project: &'a Project,
    gates: &'a [Gate],
    switches: &'a [Time],
    sources: HashMap<Id, Id>,
    muted: HashMap<Id, Vec<Time>>,
}

impl Feed<'_> {
    fn contributions_at(
        &mut self,
        index: usize,
        at: Time,
    ) -> impl Iterator<Item = (NoteKey, Time)> + '_ {
        let gates = self.gates;
        let gate = &gates[index];
        gate.parts.iter().filter_map(move |part| {
            // Once a gate releases, Hold retains its last sounding contributions.
            let eligible = part.start <= at && (at < part.end || part.end == gate.end);
            if !eligible {
                return None;
            }
            let end = self.cutoff(part.key.placement, part.start);
            (end > at).then_some((part.key, end))
        })
    }

    fn cutoff(&mut self, placement: Id, onset: Time) -> Time {
        let source = *self
            .sources
            .entry(placement)
            .or_insert_with(|| self.project.placement(placement).unwrap().oscillator);
        let times = self.muted.entry(source).or_insert_with(|| {
            self.switches
                .iter()
                .copied()
                .filter(|&time| !self.project.audible(source, time))
                .collect()
        });
        let next = times.partition_point(|&time| time <= onset);
        times.get(next).copied().unwrap_or(self.project.length)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    pitch: u8,
    input: usize,
    velocity: u8,
}

#[derive(Default)]
struct Chord {
    pressed: BTreeMap<usize, Key>,
    latched: BTreeMap<u8, Key>,
    hold: bool,
}

impl Chord {
    fn apply(&mut self, feed: &mut Feed<'_>, changes: Boundary, hold: bool, at: Time) -> bool {
        for index in changes.releases {
            self.pressed.remove(&index);
        }
        if changes.source_switch {
            self.pressed
                .retain(|_, key| feed.contributions_at(key.input, at).next().is_some());
            self.latched
                .retain(|_, key| feed.contributions_at(key.input, at).next().is_some());
        }
        if self.hold != hold {
            self.hold = hold;
            if hold {
                self.latched = self.pressed.values().map(|&key| (key.pitch, key)).collect();
            } else {
                self.latched.clear();
            }
        }
        let replacement = self.pressed.is_empty() && !changes.arrivals.is_empty();
        if hold && replacement {
            self.latched.clear();
        }
        let mut attacked = [false; 128];
        for index in changes.arrivals {
            let gate = &feed.gates[index];
            let key = Key {
                pitch: gate.pitch,
                input: index,
                velocity: gate.velocity,
            };
            if hold
                && !std::mem::replace(&mut attacked[usize::from(key.pitch)], true)
                && self.latched.remove(&key.pitch).is_none()
            {
                self.latched.insert(key.pitch, key);
            }
            self.pressed.insert(index, key);
        }
        replacement
    }

    fn keys(&self) -> Vec<Key> {
        if self.hold {
            return self.latched.values().copied().collect();
        }
        let mut pitches = BTreeMap::new();
        for &key in self.pressed.values() {
            pitches.entry(key.pitch).or_insert(key);
        }
        pitches.into_values().collect()
    }
}

struct Pattern {
    keys: Vec<Key>,
    order: Vec<usize>,
    style: Option<ArpeggioStyle>,
    input_seed: u64,
    draw_seed: u64,
    last_draw: Option<usize>,
    shuffle_cursor: usize,
    shuffle_offset: usize,
}

impl Pattern {
    fn new(id: Id) -> Self {
        // Seed from the serialized node identity. The hash is stable across
        // engine builds and keeps each Arpeggiator's pattern independent.
        let seed = id
            .to_string()
            .bytes()
            .fold(0xcbf29ce484222325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        Self {
            keys: Vec::new(),
            order: Vec::new(),
            style: None,
            input_seed: seed,
            draw_seed: mix(seed),
            last_draw: None,
            shuffle_cursor: 0,
            shuffle_offset: 0,
        }
    }

    fn update_keys(&mut self, keys: Vec<Key>) {
        if self.keys != keys {
            self.keys = keys;
            self.style = None;
            self.input_seed = mix(self.input_seed);
        }
    }

    fn update_style(&mut self, style: ArpeggioStyle) {
        if self.style == Some(style) {
            return;
        }
        self.style = Some(style);
        self.order = style.order(self.keys.len());
        if style == ArpeggioStyle::PlayOrder {
            self.order
                .sort_unstable_by_key(|&index| self.keys[index].input);
        }
        self.shuffle_cursor = self.order.len();
        self.last_draw = None;
        if style == ArpeggioStyle::RandomOnce {
            shuffle(&mut self.order, self.input_seed);
        }
    }

    fn steps(&self) -> usize {
        if self.style == Some(ArpeggioStyle::ChordTrigger) {
            1
        } else {
            self.order.len()
        }
    }

    fn keys_for_step(&mut self, step: usize, offset: usize) -> &[Key] {
        let size = self.order.len();
        let position = (step + offset) % size;
        let index = match self.style {
            Some(ArpeggioStyle::ChordTrigger) => return &self.keys,
            Some(ArpeggioStyle::Random) => {
                self.draw_seed = mix(self.draw_seed);
                mix(self.draw_seed.wrapping_add(offset as u64)) as usize % size
            }
            Some(ArpeggioStyle::RandomOther) => {
                if self.shuffle_cursor == size {
                    self.shuffle_cursor = 0;
                    self.shuffle_offset = offset % size;
                    for (i, slot) in self.order.iter_mut().enumerate() {
                        *slot = i;
                    }
                    self.draw_seed = mix(self.draw_seed);
                    shuffle(&mut self.order, self.draw_seed);
                    let first = self.shuffle_offset;
                    if size > 1 && Some(self.order[first]) == self.last_draw {
                        self.order.swap(first, (first + 1) % size);
                    }
                }
                let index = self.order[(self.shuffle_cursor + self.shuffle_offset) % size];
                self.shuffle_cursor += 1;
                self.last_draw = Some(index);
                index
            }
            _ => self.order[position],
        };
        &self.keys[index..index + 1]
    }
}

// Deterministic integer mixing, with no global randomness at preview or export time.
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn shuffle(order: &mut [usize], mut seed: u64) {
    for index in (1..order.len()).rev() {
        seed = mix(seed);
        order.swap(index, (seed % (index + 1) as u64) as usize);
    }
}

#[derive(Default)]
struct PatternClock {
    step: Option<Time>,
    beat: Option<Time>,
    position: usize,
    cycles: usize,
    velocity_start: Option<Time>,
}

impl PatternClock {
    fn stop(&mut self) {
        *self = Self::default();
    }

    fn restart(&mut self, at: Time, velocity: bool) {
        self.position = 0;
        self.cycles = 0;
        self.step = Some(at);
        if velocity {
            self.velocity_start = Some(at);
        }
    }

    fn advance(&mut self, next: Time, steps: usize, transpositions: usize, repeats: usize) {
        self.position += 1;
        if self.position.is_multiple_of(steps) {
            self.cycles += 1;
        }
        self.step = (repeats == 0 || self.cycles / transpositions < repeats).then_some(next);
    }
}

fn grid_boundary(at: Time, interval: Time) -> Result<(bool, Time), EngineError> {
    let numerator = i128::from(at.num()) * i128::from(interval.den());
    let denominator = i128::from(at.den()) * i128::from(interval.num());
    let next = i64::try_from(numerator / denominator + 1).map_err(|_| EngineError::Timing)?;
    Ok((
        numerator % denominator == 0,
        interval.checked_mul(Time::bars(next))?,
    ))
}

#[derive(Clone, Copy)]
struct Controls<'a> {
    project: &'a Project,
    id: Id,
}

impl<'a> Controls<'a> {
    fn curve(self, key: Param) -> Option<&'a diva_domain::Curve> {
        self.project
            .curve(Target::Node(self.id, key))
            .filter(|curve| curve.override_value.is_none())
    }

    fn number(self, key: Param, at: Time) -> f64 {
        self.project
            .control_value(Target::Node(self.id, key), at)
            .unwrap()
    }

    fn integer(self, key: Param, at: Time) -> usize {
        self.number(key, at).round() as usize
    }

    fn on(self, key: Param, at: Time) -> bool {
        self.number(key, at) == 1.
    }

    fn period(self, at: Time) -> Time {
        let target = Target::Node(self.id, Param::ArpRate);
        if let Some(division) = self.project.division(target, at) {
            let (n, d) = division.parts();
            return duration(self.project.meter, n.into(), d.into());
        }
        // Use the same high-resolution denominator across Free automation and
        // all Sync divisions in this meter. This keeps additions bounded.
        let denominator = 384_000_000_000 * i64::from(self.project.meter.beats);
        let bars = self.number(Param::ArpRate, at) / (1000. * self.project.seconds_per_bar());
        Time::new((bars * denominator as f64).round() as i64, denominator)
    }

    fn beat_interval(self, at: Time) -> Time {
        let index = self.integer(Param::ArpInterval, at);
        if index < 4 {
            Time::bars(1 << index)
        } else {
            let (n, d) = BEAT_DIVISIONS[index - 4];
            duration(self.project.meter, n, d)
        }
    }

    fn transpose(self, pitch: u8, at: Time, repetition: usize) -> Option<u8> {
        let shift = self.number(Param::ArpDistance, at).round() as i16 * repetition as i16;
        if shift == 0 {
            return Some(pitch);
        }
        let pitch = i16::from(pitch);
        let target = match self.integer(Param::ArpUnit, at) {
            0 => pitch + shift,
            1 => pitch + 12 * shift,
            _ => {
                let (root, mode) = if self.on(Param::ArpFollowScale, at) {
                    let scale = self.project.scale;
                    (i16::from(scale.root), scale.mode)
                } else {
                    (
                        self.integer(Param::ArpRoot, at) as i16,
                        Mode::ALL[self.integer(Param::ArpScale, at)],
                    )
                };
                scale_shift(pitch - root, shift, mode) + root
            }
        };
        (0..=127).contains(&target).then_some(target as u8)
    }

    fn velocity(self, input: u8, at: Time, origin: Option<Time>) -> Result<u8, EngineError> {
        if !self.on(Param::ArpVelocity, at) {
            return Ok(input);
        }
        let elapsed =
            at.checked_sub(origin.unwrap_or(at))?.as_f64() * self.project.seconds_per_bar() * 1000.;
        let decay = self
            .project
            .value(Target::Node(self.id, Param::ArpDecay), at)
            .unwrap();
        let fraction = (elapsed / decay).min(1.);
        let from = f64::from(input);
        let to = self.number(Param::ArpTarget, at);
        Ok((from + fraction * (to - from)).round() as u8)
    }
}

fn duration(meter: Meter, numerator: i64, denominator: i64) -> Time {
    Time::new(
        numerator * i64::from(meter.denominator),
        denominator * i64::from(meter.beats),
    )
}

fn scale_shift(pitch: i16, steps: i16, mode: Mode) -> i16 {
    let scale = mode.intervals();
    let semitone = pitch.rem_euclid(12) as u8;
    let degree = scale.partition_point(|&position| position <= semitone) - 1;
    let octave = pitch.div_euclid(12);
    let degree = degree as i16 + steps;
    let target_octave = octave + degree.div_euclid(scale.len() as i16);
    12 * target_octave + i16::from(scale[degree.rem_euclid(scale.len() as i16) as usize])
}

#[derive(Default)]
struct Output {
    gates: Vec<Gate>,
    restarts: Vec<Time>,
    steps: usize,
    generated: usize,
}

impl Output {
    fn passthrough(&mut self, mut gate: Gate, limit: Time) {
        gate.end = gate.end.min(limit);
        gate.parts.retain_mut(|part| {
            part.end = part.end.min(limit);
            part.start < part.end
        });
        self.gates.push(gate);
    }

    fn emit(
        &mut self,
        feed: &mut Feed<'_>,
        mut gate: Gate,
        input: usize,
        producer: Id,
        at: Time,
    ) -> Result<(), EngineError> {
        for (key, cutoff) in feed.contributions_at(input, at) {
            let end = gate.end.min(cutoff);
            if gate.start < end {
                gate.parts.push(Contribution {
                    key: NoteKey {
                        generated: Some((producer, at, gate.pitch)),
                        ..key
                    },
                    onset: gate.start,
                    start: gate.start,
                    end,
                    velocity: gate.velocity,
                    delays: Vec::new(),
                });
            }
        }
        let Some(end) = gate.parts.iter().map(|part| part.end).max() else {
            return Ok(());
        };
        gate.end = end;
        deduplicate(&mut gate);
        self.generated += gate.parts.len();
        if self.generated > GENERATION_LIMIT {
            return Err(EngineError::ArpeggiatorLimit {
                limit: GENERATION_LIMIT,
            });
        }
        self.gates.push(gate);
        Ok(())
    }

    fn tick(
        &mut self,
        controls: Controls<'_>,
        pattern: &mut Pattern,
        clock: &mut PatternClock,
        feed: &mut Feed<'_>,
        at: Time,
        phase: (Time, Time),
    ) -> Result<(), EngineError> {
        self.steps += 1;
        if self.steps > GENERATION_LIMIT {
            return Err(EngineError::ArpeggiatorLimit {
                limit: GENERATION_LIMIT,
            });
        }
        let style = ArpeggioStyle::ALL[controls.integer(Param::ArpStyle, at)];
        pattern.update_style(style);
        let period = controls.period(at);
        let gate = Time::new(controls.integer(Param::ArpGate, at) as i64, 100);
        let length = period.checked_mul(gate)?;
        let groove = Groove::ALL[controls.integer(Param::ArpGroove, at)];
        let amount = controls.integer(Param::ArpGrooveAmount, at) as u8;
        let meter = controls.project.meter;
        let start = groove.position(at, meter, amount)?.max(phase.0);
        let end = groove
            .position(at.checked_add(length)?, meter, amount)?
            .min(phase.1);
        let transpositions = controls.integer(Param::ArpSteps, at) + 1;
        let repeats = controls.integer(Param::ArpRepeats, at);
        let offset = controls.integer(Param::ArpOffset, at);
        for &key in pattern.keys_for_step(clock.position, offset) {
            let Some(pitch) = controls.transpose(key.pitch, at, clock.cycles % transpositions)
            else {
                continue;
            };
            let velocity = controls.velocity(key.velocity, at, clock.velocity_start)?;
            if velocity == 0 {
                continue;
            }
            let velocity = groove.velocity(at, meter, amount, velocity);
            self.emit(
                feed,
                Gate {
                    pitch,
                    velocity,
                    start,
                    end,
                    parts: Vec::new(),
                },
                key.input,
                controls.id,
                at,
            )?;
        }
        clock.advance(
            at.checked_add(period)?,
            pattern.steps(),
            transpositions,
            repeats,
        );
        Ok(())
    }

    fn finish(&mut self, id: Id) -> Vec<Gate> {
        // A pitch must release before its next independent attack. Groove
        // automation may reorder warped steps, so use their actual start times.
        self.gates.sort_by_key(|gate| (gate.pitch, gate.start));
        for next in 1..self.gates.len() {
            let (before, after) = self.gates.split_at_mut(next);
            let previous = before.last_mut().unwrap();
            let current = &after[0];
            if previous.pitch == current.pitch
                && previous.end > current.start
                && previous.parts[0]
                    .key
                    .generated
                    .is_some_and(|(source, ..)| source == id)
            {
                previous.end = current.start;
                for part in &mut previous.parts {
                    part.end = part.end.min(current.start);
                }
            }
        }
        self.gates.retain(|gate| gate.start < gate.end);
        std::mem::take(&mut self.gates)
    }
}
