//! Complementary linear-phase bands share the same center sample as the dry path.
mod crossover;

use super::{EffectValues, Frame, amplitude};
use crossover::Crossover;
use diva_domain::{MultibandBand, MultibandParameters, Param};

pub type MultibandReading = [f32; 3];

const MAX_CHANGE_DB: f32 = 18.;

pub(super) struct Processor {
    crossovers: [Crossover; 2],
    bands: [Band; 3],
    rate: u32,
    smoothing: f64,
    active: Option<f32>,
}

impl Processor {
    pub fn latency(rate: u32) -> usize {
        crossover::latency(rate)
    }

    pub fn new(rate: u32) -> Self {
        Self {
            crossovers: std::array::from_fn(|_| Crossover::new(rate)),
            bands: std::array::from_fn(|_| Band::default()),
            rate,
            smoothing: -(-1. / (f64::from(rate) * 0.005)).exp_m1(),
            active: None,
        }
    }

    pub fn reset(&mut self) {
        for crossover in &mut self.crossovers {
            crossover.reset();
        }
        self.bands = std::array::from_fn(|_| Band::default());
        self.active = None;
    }

    pub fn reading(&self) -> MultibandReading {
        self.bands.each_ref().map(|band| band.change)
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        self.render(input, aligned, controls, false)
    }

    pub fn bypass(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        self.render(input, aligned, controls, true)
    }

    fn render(
        &mut self,
        input: Frame,
        aligned: Frame,
        controls: impl EffectValues,
        bypass: bool,
    ) -> Frame {
        let low = self.crossovers[0].process(
            input,
            controls.value(Param::MultibandLowerCrossover),
            self.smoothing,
        );
        let upper = self.crossovers[1].process(
            input,
            controls.value(Param::MultibandUpperCrossover),
            self.smoothing,
        );
        let mid = std::array::from_fn(|i| upper[i] - low[i]);
        let high = std::array::from_fn(|i| aligned[i] - upper[i]);
        let mut output = aligned;
        let active = if bypass {
            0.
        } else {
            follow(self.active, 1., self.smoothing as f32)
        };
        self.active = Some(active);
        for (i, ((band, role), samples)) in self
            .bands
            .iter_mut()
            .zip(MultibandBand::ALL)
            .zip([low, mid, high])
            .enumerate()
        {
            let delta = band.process(samples, controls, role.parameters(), self.rate, self.smoothing as f32);
            if active != 0. {
                if controls.listening_to_band(Some(i)) {
                    controls.monitor(samples.map(|sample| sample * (1. + delta * active)));
                }
                if delta != 0. {
                    for (out, sample) in output.iter_mut().zip(samples) {
                        *out += sample * delta * active;
                    }
                }
            }
        }
        output
    }
}

fn follow(previous: Option<f32>, next: f32, amount: f32) -> f32 {
    let Some(previous) = previous else {
        return next;
    };
    if (previous - next).abs() <= 1e-6 {
        return next;
    }
    previous + (next - previous) * amount
}

#[derive(Default)]
struct DetectorTime {
    ms: f64,
    coefficient: f32,
}

impl DetectorTime {
    fn coefficient(&mut self, ms: f64, rate: u32) -> f32 {
        if self.ms != ms {
            self.ms = ms;
            self.coefficient = -(-1000. / (f64::from(rate) * ms)).exp_m1() as f32;
        }
        self.coefficient
    }
}

#[derive(Default)]
struct Band {
    envelope: f32,
    attack: DetectorTime,
    release: DetectorTime,
    enabled: Option<f32>,
    change: f32,
}

impl Band {
    fn process(
        &mut self,
        [left, right]: Frame,
        controls: impl EffectValues,
        keys: MultibandParameters,
        rate: u32,
        smoothing: f32,
    ) -> f32 {
        let peak = left.abs().max(right.abs());
        let coefficient = if peak > self.envelope {
            self.attack.coefficient(controls.value(keys.attack), rate)
        } else {
            self.release.coefficient(controls.value(keys.release), rate)
        };
        self.envelope += coefficient * (peak - self.envelope);
        if self.envelope < 1e-15 {
            self.envelope = 0.;
        }

        let enabled = if controls.value(keys.bypass) == 0. { 1. } else { 0. };
        let mix = follow(self.enabled, enabled, smoothing);
        self.enabled = Some(mix);
        let up_ratio = controls.value(keys.up_ratio) as f32;
        let down_ratio = controls.value(keys.down_ratio) as f32;
        let change = if (up_ratio != 1. || down_ratio != 1.) && self.envelope > 0. {
            let level = 20. * self.envelope.log10();
            let above = (level - controls.value(keys.down_threshold) as f32).max(0.);
            let below = (controls.value(keys.up_threshold) as f32 - level).max(0.);
            let up = (below * (1. - up_ratio.recip())).min(MAX_CHANGE_DB);
            let down = (above * (1. - down_ratio.recip())).min(MAX_CHANGE_DB);
            // Fade lift out as the detector approaches numerical silence.
            let gate = ((level + 96.) / 18.).clamp(0., 1.);
            up * gate - down
        } else {
            0.
        };
        let dynamics = amplitude(f64::from(change));
        self.change = if mix == 1. { change } else { 20. * (1. + (dynamics - 1.) * mix).log10() };
        (dynamics * controls.gain(keys.gain) - 1.) * mix
    }
}
