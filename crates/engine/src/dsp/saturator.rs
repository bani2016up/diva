mod curve;
mod meter;
mod path;

use super::{EffectValues, Frame, amplitude, mix};
use curve::Curve;
pub use curve::saturator_transfer;
use diva_domain::Param;
use meter::Meter;
pub use meter::SaturatorReading;
use path::{Path, Timing, lowpass};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Band {
    Full,
    Low,
    High,
    Split,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    curve: Curve,
    band: Band,
    aa: bool,
}

impl Shape {
    fn read(controls: impl EffectValues) -> Self {
        Self {
            curve: Curve::from_index(controls.value(Param::SaturatorCurve) as usize),
            band: [Band::Full, Band::Low, Band::High, Band::Split]
                [controls.value(Param::SaturatorBand) as usize],
            aa: controls.value(Param::SaturatorQuality) == 1.,
        }
    }
}

#[derive(Clone, Copy)]
struct Gains {
    output: f32,
    bass: f32,
    treble: f32,
    low_drive: f32,
    crossover: f32,
}

impl Gains {
    fn update(&mut self, keys: [f64; 5], rate: f32, before: &Option<[f64; 5]>) {
        let [output, bass, treble, low_drive, crossover] = keys;
        let changed = |i| before.is_none_or(|old| keys[i] != old[i]);
        if changed(0) {
            self.output = amplitude(output);
        }
        if changed(1) {
            self.bass = amplitude(bass) - 1.;
        }
        if changed(2) {
            self.treble = amplitude(treble) - 1.;
        }
        if changed(3) {
            self.low_drive = amplitude(low_drive);
        }
        if changed(4) {
            self.crossover = lowpass(crossover as f32, rate);
        }
    }

    fn ease(&mut self, target: Self, alpha: f32) {
        let step = |current: &mut f32, next: f32| {
            let delta = next - *current;
            *current = if delta.abs() < 1e-6 {
                next
            } else {
                *current + alpha * delta
            };
        };
        step(&mut self.output, target.output);
        step(&mut self.bass, target.bass);
        step(&mut self.treble, target.treble);
        step(&mut self.low_drive, target.low_drive);
        step(&mut self.crossover, target.crossover);
    }
}

pub(super) struct Processor {
    timing: Timing,
    path: Option<Path>,
    previous: Option<Path>,
    remaining: u32,
    keys: Option<[f64; 5]>,
    gains: Gains,
    goal: Gains,
    bass: Frame,
    treble: Frame,
    meter: Meter,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let timing = Timing::new(rate);
        let gains = Gains {
            output: 1.,
            bass: 0.,
            treble: 0.,
            low_drive: 1.,
            crossover: 0.,
        };
        Self {
            timing,
            path: None,
            previous: None,
            remaining: 0,
            keys: None,
            gains,
            goal: gains,
            bass: [0.; 2],
            treble: [0.; 2],
            meter: Meter::default(),
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.path = None;
        self.previous = None;
        self.remaining = 0;
        self.keys = None;
        self.bass = [0.; 2];
        self.treble = [0.; 2];
        self.meter = Meter::default();
    }

    pub fn reading(&self) -> Option<SaturatorReading> {
        self.meter.reading()
    }

    fn gains(&mut self, controls: impl EffectValues) -> Gains {
        let keys = [
            controls.value(Param::SaturatorOutput),
            controls.value(Param::SaturatorBass),
            controls.value(Param::SaturatorTreble),
            controls.value(Param::SaturatorLowDrive),
            controls.value(Param::SaturatorCrossover),
        ];
        if self.keys != Some(keys) {
            self.goal.update(keys, self.timing.rate, &self.keys);
            if self.keys.is_none() {
                self.gains = self.goal;
            }
            self.keys = Some(keys);
        }
        self.gains.ease(self.goal, self.timing.smooth);
        self.gains
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let shape = Shape::read(controls);
        match &self.path {
            None => self.path = Some(Path::new(shape)),
            Some(path) if path.shape != shape && self.previous.is_none() => {
                self.previous = self.path.replace(Path::new(shape));
                self.remaining = self.timing.fade;
            }
            _ => (),
        }
        let gains = self.gains(controls);
        let drive = amplitude(controls.value(Param::Drive));
        let path = self.path.as_mut().unwrap();
        let (mut wet, peak) = path.process(input, drive, gains, self.timing);
        if let Some(old) = &mut self.previous {
            let (before, _) = old.process(input, drive, gains, self.timing);
            self.remaining -= 1;
            let share = 1. - self.remaining as f32 / self.timing.fade as f32;
            wet = mix(before, wet, share);
            if self.remaining == 0 {
                self.previous = None;
            }
        }

        for (i, sample) in wet.iter_mut().enumerate() {
            self.bass[i] += self.timing.bass * (*sample - self.bass[i]);
            self.treble[i] += self.timing.treble * (*sample - self.treble[i]);
            if gains.bass != 0. || gains.treble != 0. {
                *sample += self.bass[i] * gains.bass + (*sample - self.treble[i]) * gains.treble;
            }
            *sample *= gains.output;
        }
        let amount = (controls.value(Param::SaturatorMix) / 100.) as f32;
        let output = if amount == 0. {
            input
        } else {
            mix(input, wet, amount)
        };
        self.meter.update(input, output, peak, self.timing);
        output
    }
}

#[cfg(test)]
mod tests;
