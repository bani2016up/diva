use super::{DelayLine, Frame, amplitude, true_peak::Interpolator};
use std::{
    collections::VecDeque,
    f64::consts::{LN_10, PI},
};

const TAPS: usize = 64;
const PHASES: usize = 8;
const MARGIN_DB: f64 = 0.18;

struct Detector {
    taps: [[f64; TAPS]; PHASES - 1],
    history: [Frame; TAPS],
    itu: Interpolator,
    remaining: usize,
}

impl Detector {
    fn new() -> Self {
        Self {
            taps: std::array::from_fn(|phase| {
                std::array::from_fn(|tap| {
                    let x = tap as f64 - (TAPS / 2 - 1) as f64 - (phase + 1) as f64 / PHASES as f64;
                    let angle = PI * x;
                    let window_angle = angle / (TAPS / 2) as f64;
                    let window = 0.42 + 0.5 * window_angle.cos() + 0.08 * (2. * window_angle).cos();
                    window * angle.sin() / angle
                })
            }),
            history: [[0.; 2]; TAPS],
            itu: Interpolator::default(),
            remaining: 0,
        }
    }

    fn reset(&mut self) {
        self.history.fill([0.; 2]);
        self.itu = Interpolator::default();
        self.remaining = 0;
    }

    fn peak(&mut self, frame: Frame, enabled: bool) -> f64 {
        // After the detector drains, all its taps are already zero.
        self.remaining = if enabled {
            TAPS
        } else if self.remaining == 0 {
            return 0.;
        } else {
            self.remaining - 1
        };
        let [left, right] = self.itu.push(frame);
        let mut peak = left.max(right);
        self.history.copy_within(0..TAPS - 1, 1);
        self.history[0] = frame;
        for taps in &self.taps {
            let (mut l, mut r) = (0., 0.);
            for (&[a, b], &tap) in self.history.iter().zip(taps) {
                l += f64::from(a) * tap;
                r += f64::from(b) * tap;
            }
            peak = peak.max(l.abs()).max(r.abs());
        }
        peak
    }
}

/// A decreasing queue retains the maximum over a fixed window in amortized
/// constant time. Expiration before insertion bounds the allocated capacity.
struct RunningMax {
    window: u64,
    frame: u64,
    values: VecDeque<(u64, f64)>,
}

impl RunningMax {
    fn new(window: usize) -> Self {
        Self {
            window: window as u64,
            frame: 0,
            values: VecDeque::with_capacity(window),
        }
    }

    fn reset(&mut self) {
        self.frame = 0;
        self.values.clear();
    }

    fn push(&mut self, value: f64) -> f64 {
        if self
            .values
            .front()
            .is_some_and(|&(at, _)| self.frame - at == self.window)
        {
            self.values.pop_front();
        }
        while self.values.back().is_some_and(|&(_, old)| old <= value) {
            self.values.pop_back();
        }
        self.values.push_back((self.frame, value));
        self.frame += 1;
        self.values[0].1
    }
}

pub(crate) struct MasterLimiter {
    samples: DelayLine<(Frame, bool)>,
    detector: Detector,
    ceilings: RunningMax,
    hold: RunningMax,
    attack: DelayLine<f64>,
    sum: f64,
    reduction: f64,
    rate: f64,
    release_ms: f64,
    release: f64,
}

impl MasterLimiter {
    pub fn new(rate: u32) -> Self {
        let delay = ((rate as usize * 5 + 500) / 1000).max(TAPS);
        Self {
            samples: DelayLine::new(delay),
            detector: Detector::new(),
            ceilings: RunningMax::new(TAPS),
            hold: RunningMax::new(delay + 1),
            attack: DelayLine::new(delay - (TAPS - 1) + 1),
            sum: 0.,
            reduction: 0.,
            rate: f64::from(rate),
            release_ms: 0.,
            release: 0.,
        }
    }

    pub fn latency(&self) -> usize {
        self.samples.len()
    }

    pub fn reset(&mut self) {
        self.samples.reset();
        self.detector.reset();
        self.ceilings.reset();
        self.hold.reset();
        self.attack.reset();
        self.sum = 0.;
        self.reduction = 0.;
    }

    pub fn process(
        &mut self,
        input: Frame,
        enabled: bool,
        drive: f32,
        ceiling_db: f64,
        release_ms: f64,
    ) -> Option<(Frame, f32)> {
        let frame = if enabled {
            input.map(|v| v * drive)
        } else {
            input
        };
        if frame.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let peak = self
            .detector
            .peak(if enabled { frame } else { [0.; 2] }, enabled);
        // Keep the strictest active ceiling in a reconstructed peak's support.
        let ceiling = self.ceilings.push(if enabled { -ceiling_db } else { 0. });
        let demand = (20. * peak.log10() + ceiling + MARGIN_DB).max(0.);
        let held = self.hold.push(demand);
        if self.release_ms != release_ms {
            self.release_ms = release_ms;
            // Time to recover 90% of attenuation in dB after the hold.
            self.release = (-1000. * LN_10 / (release_ms * self.rate)).exp();
        }
        self.reduction = held.max(self.reduction * self.release);

        // A detector result covers up to TAPS input frames. Hold it long
        // enough that every attack average touching these frames includes
        // the full reduction when its delayed frame reaches the output.
        let width = self.attack.len();
        self.sum += self.reduction - self.attack.delay(self.reduction, width);
        let (delayed, active) = self.samples.delay((frame, enabled), self.latency());
        let reduction = if active {
            (self.sum / width as f64).max(0.)
        } else {
            0.
        };
        let gain = amplitude(-reduction);
        Some((delayed.map(|v| v * gain), reduction as f32))
    }
}
