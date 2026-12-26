use super::super::Frame;
use std::f64::consts::PI;

const STAGES: usize = 4;
const STAGE_CROSSOVER_GAIN: f64 = 0.840_896_415_253_714_5; // fourth root of 0.5

pub(super) fn stage_delay(rate: u32) -> usize {
    // At 60 Hz the approximate largest radius is rate / 375.
    // The extra frame leaves room for both fractional edge taps.
    (rate as usize).div_ceil(375) + 1
}

pub(super) fn latency(rate: u32) -> usize {
    stage_delay(rate) * STAGES
}

#[derive(Clone, Copy)]
struct Kernel {
    radius: usize,
    fraction: f64,
}

impl Kernel {
    fn new(hz: f64, rate: u32, center: usize) -> Self {
        let normalized = (hz / f64::from(rate)).min(0.45);
        let phase = PI * normalized;
        let response = |radius| {
            let width = (2 * radius + 1) as f64;
            (width * phase).sin() / (width * phase.sin())
        };
        let mut radius = (0.16 / normalized - 0.5).max(0.) as usize;
        radius = radius.min(center - 1);
        // Locate the two adjacent boxes around the -6 dB point. Their blend
        // is symmetric about the same sample and is linear in amplitude.
        while radius > 0 && response(radius) < STAGE_CROSSOVER_GAIN {
            radius -= 1;
        }
        while radius + 1 < center && response(radius + 1) > STAGE_CROSSOVER_GAIN {
            radius += 1;
        }
        let narrow = response(radius);
        let wide = response(radius + 1);
        let fraction = ((narrow - STAGE_CROSSOVER_GAIN) / (narrow - wide)).clamp(0., 1.);
        Self { radius, fraction }
    }
}

type Sum = [f64; 2];

struct BoxStage {
    sums: Box<[Sum]>,
    current: Sum,
    previous: Sum,
    cursor: usize,
    wrapped: bool,
}

impl BoxStage {
    fn new(center: usize) -> Self {
        Self {
            sums: vec![[0.; 2]; 2 * center + 2].into_boxed_slice(),
            current: [0.; 2],
            previous: [0.; 2],
            cursor: 0,
            wrapped: false,
        }
    }

    fn reset(&mut self) {
        self.current = [0.; 2];
        self.previous = [0.; 2];
        self.cursor = 0;
        self.wrapped = false;
        // A reset must ignore samples saved before a seek or selector change.
        // Old slots will be overwritten before the next wrap.
    }

    fn prefix(&self, delay: usize) -> Sum {
        if let Some(slot) = self.cursor.checked_sub(delay) {
            self.sums[slot]
        } else if self.wrapped {
            let slot = self.sums[self.sums.len() + self.cursor - delay];
            std::array::from_fn(|i| slot[i] - self.previous[i])
        } else {
            [0.; 2]
        }
    }

    fn process(&mut self, input: Sum, center: usize, kernel: Kernel) -> Sum {
        for (sum, sample) in self.current.iter_mut().zip(input) {
            *sum += sample;
        }
        self.sums[self.cursor] = self.current;

        let a = center - kernel.radius;
        let b = center + kernel.radius + 1;
        let low = self.prefix(b);
        let high = self.prefix(a);
        let wide_low = self.prefix(b + 1);
        let wide_high = self.prefix(a - 1);
        let width = (2 * kernel.radius + 1) as f64;
        let narrow_weight = (1. - kernel.fraction) / width;
        let wide_weight = kernel.fraction / (width + 2.);
        let output = std::array::from_fn(|i| {
            (high[i] - low[i]) * narrow_weight + (wide_high[i] - wide_low[i]) * wide_weight
        });
        self.cursor += 1;
        if self.cursor == self.sums.len() {
            self.cursor = 0;
            self.wrapped = true;
            self.previous = self.current;
            self.current = [0.; 2];
        }
        output
    }
}

pub(super) struct Crossover {
    stages: [BoxStage; STAGES],
    rate: u32,
    center: usize,
    frequency: f64,
    kernel: Kernel,
}

impl Crossover {
    pub fn new(rate: u32) -> Self {
        let center = stage_delay(rate);
        Self {
            stages: std::array::from_fn(|_| BoxStage::new(center)),
            rate,
            center,
            frequency: 0.,
            kernel: Kernel { radius: 0, fraction: 0. },
        }
    }

    pub fn reset(&mut self) {
        for stage in &mut self.stages {
            stage.reset();
        }
        self.frequency = 0.;
    }

    pub fn process(&mut self, input: Frame, target: f64, smoothing: f64) -> Frame {
        let hz = if self.frequency == 0. || (target - self.frequency).abs() < 0.01 {
            target
        } else {
            self.frequency + smoothing * (target - self.frequency)
        };
        if hz != self.frequency {
            self.frequency = hz;
            self.kernel = Kernel::new(hz, self.rate, self.center);
        }
        let mut output = input.map(f64::from);
        for stage in &mut self.stages {
            output = stage.process(output, self.center, self.kernel);
        }
        output.map(|x| x as f32)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn multiband_filters_have_symmetric_impulses_and_calibrated_cutoffs() {
        for rate in [8_000, 44_100, 48_000, 96_000] {
            for hz in [60., 180., 2400., 12_000.] {
                let mut filter = Crossover::new(rate);
                let center = latency(rate);
                let samples: Vec<_> = (0..=2 * center)
                    .map(|i| f64::from(filter.process(
                        [if i == 0 { 1. } else { 0. }, 0.], hz, 1.
                    )[0]))
                    .collect();
                for (&a, &b) in samples.iter().zip(samples.iter().rev()) {
                    assert!((a - b).abs() < 1e-8, "{rate} Hz, {hz} Hz");
                }
                let normalized: f64 = (hz / f64::from(rate)).min(0.45);
                let amplitude = samples.iter().enumerate().map(|(i, sample)| {
                    sample * (TAU * normalized * (i as f64 - center as f64)).cos()
                }).sum::<f64>();
                assert!((amplitude - 0.5).abs() < 1e-7, "{rate} Hz, {hz} Hz: {amplitude}");
                assert!((samples.iter().sum::<f64>() - 1.).abs() < 1e-7);
                filter.reset();
                for _ in samples {
                    assert_eq!(filter.process([0.; 2], hz, 1.), [0.; 2]);
                }
            }
        }
    }
}
