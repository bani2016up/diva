use super::{Frame, Timing};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaturatorReading {
    /// Decaying peak amplitude at the nonlinear stage, after drive.
    pub shaper_peak: f32,
    /// RMS change from node input to the mixed output before routing.
    pub change_db: f32,
}

#[derive(Default)]
pub(super) struct Meter {
    peak: f32,
    input: f64,
    output: f64,
}

impl Meter {
    pub fn update(&mut self, input: Frame, output: Frame, peak: f32, timing: Timing) {
        let power = |[l, r]: Frame| 0.5 * (f64::from(l).powi(2) + f64::from(r).powi(2));
        self.peak = peak.max(self.peak * timing.meter_peak);
        let follow = f64::from(timing.meter_rms);
        self.input += follow * (power(input) - self.input);
        self.output += follow * (power(output) - self.output);
    }

    pub fn reading(&self) -> Option<SaturatorReading> {
        if self.input < 1e-12 && self.output < 1e-12 {
            return None;
        }
        Some(SaturatorReading {
            shaper_peak: self.peak,
            change_db: (10. * (self.output.max(1e-12) / self.input.max(1e-12)).log10()) as f32,
        })
    }
}
