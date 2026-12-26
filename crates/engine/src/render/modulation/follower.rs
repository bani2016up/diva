use super::{Frame, ModulationRange, Parameters, Sample, Source, Window};
use diva_domain::Param;

/// Compare both channel peaks before smoothing to keep one linked envelope.
pub(super) struct Follower {
    rate: f64,
    level: f64,
    attack: Mapped,
    release: Mapped,
    sensitivity: Mapped,
}

/// Automation can change a setting each sample. Reuse its transform whenever
/// the physical value stays fixed, including in Sync mode.
#[derive(Default)]
struct Mapped(Option<(f64, f64)>);

impl Mapped {
    fn value(&mut self, input: f64, transform: impl FnOnce(f64) -> f64) -> f64 {
        if let Some((prior, output)) = self.0
            && prior == input
        {
            return output;
        }
        let output = transform(input);
        self.0 = Some((input, output));
        output
    }
}

fn coefficient(rate: f64, milliseconds: f64) -> f64 {
    if milliseconds == 0. {
        return 1.;
    }
    -(-1_000. / (rate * milliseconds)).exp_m1()
}

impl Follower {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: f64::from(rate),
            level: 0.,
            attack: Mapped::default(),
            release: Mapped::default(),
            sensitivity: Mapped::default(),
        }
    }
}

impl Source for Follower {
    fn reset(&mut self) {
        self.level = 0.;
    }

    fn process(
        &mut self,
        controls: &Parameters,
        window: Window,
        input: &[Frame],
        output: &mut [Sample],
    ) {
        for (i, (&[left, right], sample)) in input.iter().zip(output).enumerate() {
            if window.begins_cycle(i) {
                self.reset();
            }
            let gain = self.sensitivity.value(
                controls.sample(Param::FollowerSensitivity, window, i),
                |db| 10_f64.powf(db / 20.),
            );
            let peak = (gain * f64::from(left.abs().max(right.abs()))).min(1.);
            let (time, cache) = if peak >= self.level {
                (Param::FollowerAttack, &mut self.attack)
            } else {
                (Param::FollowerRelease, &mut self.release)
            };
            let blend = cache.value(controls.sample(time, window, i), |ms| {
                coefficient(self.rate, ms)
            });
            self.level = if blend == 1. {
                peak
            } else {
                self.level + (peak - self.level) * blend
            };
            if peak == 0. && self.level < 1e-12 {
                self.level = 0.;
            }
            let range = ModulationRange::from_bipolar(
                controls.sample(Param::FollowerPolarity, window, i) == 1.,
            );
            let value = match range {
                ModulationRange::Unipolar => self.level,
                ModulationRange::Bipolar => 2. * self.level - 1.,
            };
            *sample = Sample { value, range };
        }
    }
}
