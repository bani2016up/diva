//! One phase accumulator per node, evaluated only on the aligned audio clock.
use super::{Sample, Source};
use crate::render::{Frame, Parameters, Window};
use diva_domain::{LfoShape, ModulationRange, Param};

#[derive(Default)]
pub(super) struct Lfo {
    seconds_per_frame: f64,
    next_phase: f64,
    compensation: f64,
    phase: f64,
    reading: f64,
}

impl Lfo {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            seconds_per_frame: f64::from(rate).recip(),
            ..Self::default()
        }
    }

    fn advance(&mut self, hertz: f64) {
        self.phase = self.next_phase;
        // Keep sub-cycle precision through rate automation and long passes.
        let step = hertz * self.seconds_per_frame - self.compensation;
        let sum = self.next_phase + step;
        self.compensation = (sum - self.next_phase) - step;
        self.next_phase = sum.fract();
        // Treat an exact cycle boundary consistently for discontinuous shapes.
        if (self.next_phase - 1.).abs() <= f64::EPSILON {
            self.next_phase = 0.;
            self.compensation = 0.;
        }
    }
}

impl Source for Lfo {
    fn reset(&mut self) {
        *self = Self {
            seconds_per_frame: self.seconds_per_frame,
            ..Self::default()
        };
    }

    fn lfo_phase(&self) -> Option<f64> {
        Some(self.reading)
    }

    fn process(
        &mut self,
        controls: &Parameters,
        window: Window,
        _: &[Frame],
        output: &mut [Sample],
    ) {
        for (i, sample) in output.iter_mut().enumerate() {
            if window.begins_cycle(i) {
                self.reset();
            }
            if window.advances(i) {
                self.advance(controls.sample(Param::LfoRate, window, i));
            }
            let shift = controls.sample(Param::LfoPhase, window, i) / 360.;
            let phase = (self.phase + shift).fract();
            let shape = LfoShape::from_control(controls.sample(Param::LfoShape, window, i));
            let range =
                ModulationRange::lfo_polarity(controls.sample(Param::LfoPolarity, window, i));
            *sample = Sample {
                value: shape.sample(phase, range),
                range,
            };
            self.reading = phase;
        }
    }
}
