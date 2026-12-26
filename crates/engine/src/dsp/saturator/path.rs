use super::{Band, Curve, Frame, Gains, Shape};
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub(super) struct Timing {
    pub rate: f32,
    pub fade: u32,
    pub smooth: f32,
    pub bass: f32,
    pub treble: f32,
    dc: f32,
    attack: f32,
    release: f32,
    pub meter_rms: f32,
    pub meter_peak: f32,
}

impl Timing {
    pub fn new(rate: u32) -> Self {
        let hz = rate as f32;
        let follow = |seconds: f32| -(-1. / (hz * seconds)).exp_m1();
        Self {
            rate: hz,
            fade: (hz * 0.002).round().max(1.) as u32,
            smooth: follow(0.002),
            bass: lowpass(220., hz),
            treble: lowpass(3000., hz),
            dc: lowpass(12., hz),
            attack: follow(0.003),
            release: follow(0.05),
            meter_rms: follow(0.1),
            meter_peak: 1. - follow(0.3),
        }
    }
}

pub(super) fn lowpass(frequency: f32, rate: f32) -> f32 {
    -(-TAU * frequency / rate).exp_m1()
}

#[derive(Default)]
struct Shaper {
    raw: Frame,
    previous: Frame,
    primitive: [f64; 2],
    initialized: bool,
    dc: Frame,
    envelope: f32,
}

impl Shaper {
    fn process(&mut self, input: Frame, shape: Shape, timing: Timing) -> (Frame, f32) {
        let peak = |[l, r]: Frame| l.abs().max(r.abs());
        let input = if shape.aa {
            // Tame near-Nyquist input before it reaches the nonlinear stage.
            let filtered = std::array::from_fn(|i| 0.75 * input[i] + 0.25 * self.raw[i]);
            self.raw = input;
            filtered
        } else {
            input
        };
        let driven = if shape.curve == Curve::Tape {
            let target = peak(input);
            let coefficient = if target > self.envelope {
                timing.attack
            } else {
                timing.release
            };
            self.envelope += coefficient * (target - self.envelope);
            let compression = 1. + 0.55 * (self.envelope - 0.1).max(0.);
            input.map(|v| v / compression)
        } else {
            input
        };
        let mut wet = if shape.aa {
            if !self.initialized {
                self.primitive.fill(shape.curve.antiderivative(0.));
                self.initialized = true;
            }
            std::array::from_fn(|i| {
                let x = driven[i];
                let before = self.previous[i];
                let delta = f64::from(x) - f64::from(before);
                let primitive = shape.curve.antiderivative(x);
                // The divided difference is unstable when two inputs are
                // nearly equal. Use the transfer at the segment midpoint.
                let y = if delta.abs() > 1e-5 * (1. + f64::from(before.abs().max(x.abs()))) {
                    ((primitive - self.primitive[i]) / delta) as f32
                } else {
                    shape.curve.transfer(x * 0.5 + before * 0.5)
                };
                self.previous[i] = x;
                self.primitive[i] = primitive;
                y
            })
        } else {
            driven.map(|x| shape.curve.transfer(x))
        };
        if shape.curve == Curve::Tube {
            for (i, sample) in wet.iter_mut().enumerate() {
                self.dc[i] += timing.dc * (*sample - self.dc[i]);
                *sample -= self.dc[i];
            }
        }
        (wet, peak(driven))
    }
}

pub(super) struct Path {
    pub shape: Shape,
    low: Frame,
    main: Shaper,
    low_shaper: Shaper,
}

impl Path {
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            low: [0.; 2],
            main: Shaper::default(),
            low_shaper: Shaper::default(),
        }
    }

    pub fn process(
        &mut self,
        input: Frame,
        drive: f32,
        gains: Gains,
        timing: Timing,
    ) -> (Frame, f32) {
        let shape = self.shape;
        if shape.band == Band::Full {
            return self.main.process(input.map(|v| v * drive), shape, timing);
        }
        for (low, sample) in self.low.iter_mut().zip(input) {
            *low += gains.crossover * (sample - *low);
        }
        let high = [input[0] - self.low[0], input[1] - self.low[1]];
        let (lo, low_peak) = if shape.band == Band::High {
            (self.low, 0.)
        } else {
            self.low_shaper.process(
                self.low.map(|v| v * (drive * gains.low_drive)),
                shape,
                timing,
            )
        };
        let (hi, high_peak) = if shape.band == Band::Low {
            (high, 0.)
        } else {
            self.main.process(high.map(|v| v * drive), shape, timing)
        };
        ([lo[0] + hi[0], lo[1] + hi[1]], low_peak.max(high_peak))
    }
}
