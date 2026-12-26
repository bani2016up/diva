//! Algorithmic spaces with independent early and diffuse paths. The original
//! Reverb still uses its own processor and project controls.
use super::{DelayLine, EffectValues, Frame, mix};
use diva_domain::{Effect, ReverbKeys};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

/// Delay in milliseconds, level and stereo pan. These are synthetic taps.
type Reflection = (f32, f32, f32);

struct Profile {
    early: &'static [Reflection],
    tank: &'static [f32],
    diffuser: &'static [[f32; 2]],
    excursion: f32,
}

impl Profile {
    fn for_effect(effect: Effect) -> Self {
        match effect {
            Effect::ReverbRoom => Self {
                early: &[
                    (4.1, 0.55, -0.5),
                    (7.2, 0.42, 0.65),
                    (10.3, 0.28, 0.15),
                    (13.7, 0.25, -0.8),
                    (17.1, 0.18, 0.74),
                    (21.5, 0.1, -0.25),
                ],
                tank: &[12.7, 17.9, 22.1, 28.7],
                diffuser: &[[2.9, 3.7], [5.1, 7.3]],
                excursion: 0.36,
            },
            Effect::ReverbHall => Self {
                early: &[
                    (14.2, 0.19, -0.5),
                    (20.6, 0.22, 0.6),
                    (29.7, 0.26, 0.15),
                    (34.3, 0.28, -0.85),
                    (45.1, 0.2, 0.75),
                    (56.1, 0.14, 0.4),
                ],
                tank: &[32.8, 39.4, 45.7, 50.2, 56.9, 64.5, 72.7, 80.4],
                diffuser: &[[4.7, 5.9], [9.7, 11.3], [15.1, 17.3]],
                excursion: 0.75,
            },
            Effect::ReverbPlate => Self {
                early: &[(3.7, 0.27, -0.65), (6.2, 0.2, 0.6), (11.8, 0.13, 0.25)],
                tank: &[8.9, 11.3, 13.1, 17.3, 19.7, 23.9, 28.7, 32.9],
                diffuser: &[[1.7, 2.3], [3.1, 3.9], [5.3, 6.7], [8.9, 9.7]],
                excursion: 0.49,
            },
            Effect::ReverbModulated => Self {
                early: &[
                    (19.9, 0.14, -0.75),
                    (29.3, 0.2, 0.85),
                    (41.9, 0.24, 0.15),
                    (53.5, 0.24, -0.95),
                    (67.7, 0.18, 0.95),
                ],
                tank: &[37.1, 44.3, 52.3, 60.7, 71.3, 81.1, 91.3, 103.9],
                diffuser: &[[5.9, 7.1], [10.7, 12.1], [14.9, 17.9], [22.1, 25.7]],
                excursion: 3.4,
            },
            _ => unreachable!("only algorithmic spaces have a tank profile"),
        }
    }
}

fn interpolate<T: Copy + Default>(
    line: &DelayLine<T>,
    delay: f32,
    input: T,
    lerp: impl FnOnce(T, T, f32) -> T,
) -> T {
    let n = delay as usize;
    let a = if n == 0 { input } else { line.tap(n) };
    let fraction = delay - n as f32;
    if fraction == 0. {
        a
    } else {
        lerp(a, line.tap(n + 1), fraction)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_frame(a: Frame, b: Frame, t: f32) -> Frame {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]
}

/// Moving a long tap abruptly can splice distant material into a wet return.
/// Crossfade between reads over 8 ms while the write continues uninterrupted.
struct PreDelay {
    line: DelayLine<Frame>,
    from: f32,
    to: Option<f32>,
    fade: u32,
    crossfade: u32,
}

impl PreDelay {
    fn new(rate: f32, maximum_ms: f32) -> Self {
        Self {
            line: DelayLine::new((maximum_ms * (rate / 1000.)).ceil() as usize + 1),
            from: 0.,
            to: None,
            fade: 0,
            crossfade: (rate * 0.008).round().max(1.) as u32,
        }
    }

    fn reset(&mut self) {
        self.line.reset();
        self.to = None;
        self.fade = 0;
    }

    fn process(&mut self, input: Frame, delay: f32) -> Frame {
        if self.fade == 0 {
            self.from = self.to.unwrap_or(delay);
            self.to = Some(delay);
            if self.from != delay {
                self.fade = self.crossfade;
            }
        }
        let mut output = interpolate(&self.line, self.from, input, lerp_frame);
        if self.fade != 0 {
            let wet = interpolate(&self.line, self.to.unwrap(), input, lerp_frame);
            let blend = 1. - self.fade as f32 / self.crossfade as f32;
            output = lerp_frame(output, wet, blend);
            self.fade -= 1;
        }
        self.line.push(input);
        output
    }
}

struct TankLine {
    line: DelayLine<f32>,
    delay: f32,
    low: f32,
    damped: f32,
    low_gain: f32,
    mid_gain: f32,
    high_ratio: f32,
}

impl TankLine {
    fn new(ms: f32, rate: f32, size_max: f32, excursion: f32) -> Self {
        let delay = ms * (rate / 1000.);
        Self {
            line: DelayLine::new((delay * size_max + excursion).ceil() as usize + 1),
            delay,
            low: 0.,
            damped: 0.,
            low_gain: 0.,
            mid_gain: 0.,
            high_ratio: 1.,
        }
    }

    fn reset(&mut self) {
        self.line.reset();
        self.low = 0.;
        self.damped = 0.;
    }

    fn set_decay(&mut self, seconds: f32, size: f32, sample_rate: f32, low: f32, high: f32) {
        // Each traversal loses its fraction of the requested 60 dB decay.
        let exponent = -3. * std::f32::consts::LN_10 * self.delay * size / (sample_rate * seconds);
        self.mid_gain = exponent.exp();
        self.low_gain = (exponent / low).exp();
        self.high_ratio = (exponent * (high.recip() - 1.)).exp();
    }

    fn absorb(&mut self, sample: f32, memory: [f32; 2]) -> f32 {
        // Cascaded, bounded shelves change time spent in the tank per band.
        // Clear minuscule state before it becomes subnormal in a long render.
        self.low = quiet(lerp(self.low, sample, memory[0]));
        let tilted = self.mid_gain * sample + (self.low_gain - self.mid_gain) * self.low;
        self.damped = quiet(lerp(self.damped, tilted, memory[1]));
        self.damped + self.high_ratio * (tilted - self.damped)
    }
}

fn quiet(value: f32) -> f32 {
    if value.abs() < 1e-20 { 0. } else { value }
}

fn delay_memory(hz: f32, rate: f32) -> f32 {
    1. - (-TAU * hz / rate).exp()
}

pub(super) struct Processor {
    keys: ReverbKeys,
    rate: f32,
    pre: PreDelay,
    early: DelayLine<Frame>,
    reflections: &'static [Reflection],
    diffusers: Box<[[DelayLine<f32>; 2]]>,
    tank: Box<[TankLine]>,
    normalization: f32,
    memory: [f32; 2],
    size_memory: f32,
    size: Option<f32>,
    decay: [f32; 4],
    phase: f32,
    excursion: f32,
}

impl Processor {
    pub fn new(effect: Effect, rate: u32) -> Self {
        let keys = effect.reverb_keys().unwrap();
        let profile = Profile::for_effect(effect);
        let rate = rate as f32;
        let size_max = keys.size.spec().max as f32 / 100.;
        let ms = rate / 1000.;
        let excursion = profile.excursion * ms;
        let early_max = profile.early.last().unwrap().0 * ms * size_max;
        Self {
            keys,
            rate,
            pre: PreDelay::new(rate, keys.pre_delay.spec().max as f32),
            early: DelayLine::new(early_max.ceil() as usize + 1),
            reflections: profile.early,
            diffusers: profile
                .diffuser
                .iter()
                .map(|pair| pair.map(|time| DelayLine::new((time * ms).round().max(1.) as usize)))
                .collect(),
            tank: profile
                .tank
                .iter()
                .map(|&time| TankLine::new(time, rate, size_max, excursion))
                .collect(),
            normalization: (profile.tank.len() as f32).sqrt().recip(),
            memory: [delay_memory(320., rate), delay_memory(2800., rate)],
            size_memory: 1. - (-1. / (rate * 0.05)).exp(),
            size: None,
            decay: [0.; 4],
            phase: 0.,
            excursion,
        }
    }

    pub fn reset(&mut self) {
        self.pre.reset();
        self.early.reset();
        for line in self.diffusers.iter_mut().flatten() {
            line.reset();
        }
        for line in &mut self.tank {
            line.reset();
        }
        self.size = None;
        self.phase = 0.;
    }

    pub fn process(&mut self, input: Frame, _: Frame, values: impl EffectValues) -> Frame {
        let keys = self.keys;
        let value = |key| values.value(key) as f32;
        let ratio = |key| value(key) * 0.01;
        let requested_size = ratio(keys.size);
        let size = self.size.map_or(requested_size, |previous| {
            lerp(previous, requested_size, self.size_memory)
        });
        self.size = Some(size);
        let decay = [
            value(keys.decay),
            size,
            ratio(keys.low_decay),
            ratio(keys.high_decay),
        ];
        if self.decay != decay {
            self.decay = decay;
            for line in &mut self.tank {
                line.set_decay(decay[0], size, self.rate, decay[2], decay[3]);
            }
        }

        let pre_samples = (values.value(keys.pre_delay) * f64::from(self.rate) / 1000.) as f32;
        let source = self.pre.process(input, pre_samples);
        let early = self.reflected(source, size);
        let mut spread = source;
        for pair in &mut self.diffusers {
            for (sample, line) in spread.iter_mut().zip(pair) {
                let v = line.tap(line.len()) - 0.58 * *sample;
                line.push(quiet(*sample + 0.58 * v));
                *sample = v;
            }
        }
        let feed = lerp_frame(source, spread, ratio(keys.diffusion));
        let wet = self.tail(feed, size, ratio(keys.modulation), value(keys.mod_rate));
        let early_level = ratio(keys.reflections);
        let l = wet[0] + early[0] * early_level;
        let r = wet[1] + early[1] * early_level;
        let mid = 0.5 * (l + r);
        let side = 0.5 * (l - r) * ratio(keys.width);
        mix(input, [mid + side, mid - side], ratio(keys.mix))
    }

    fn reflected(&mut self, input: Frame, size: f32) -> Frame {
        let samples = size * (self.rate / 1000.);
        let mut output = [0.; 2];
        for &(time, gain, pan) in self.reflections {
            let [l, r] = interpolate(&self.early, time * samples, input, lerp_frame);
            output[0] += (0.75 * l + 0.25 * r) * (1. - 0.66 * pan) * gain;
            output[1] += (0.75 * r + 0.25 * l) * (1. + 0.66 * pan) * gain;
        }
        self.early.push(input);
        output
    }

    fn tail(&mut self, feed: Frame, size: f32, motion: f32, hz: f32) -> Frame {
        let mut output = [0.; 2];
        let mut taps = [0.; 8];
        let mut feedback = [0.; 8];
        let step = hz * TAU / self.rate;
        self.phase += step;
        if self.phase >= TAU {
            self.phase -= TAU;
        }
        // Keep the tap velocity bounded even for small, fast synced periods.
        let depth = (motion * self.excursion).min(0.13 / step);
        if depth > 0. {
            let (sin, cos) = self.phase.sin_cos();
            let diagonal = (sin + cos) * FRAC_1_SQRT_2;
            let reverse = (sin - cos) * FRAC_1_SQRT_2;
            taps = [sin, -cos, diagonal, -reverse, -sin, cos, -diagonal, reverse];
        }

        const SIGNS: [f32; 8] = [1., 1., -1., 1., 1., -1., 1., 1.];
        for (i, line) in self.tank.iter_mut().enumerate() {
            let tap = line.delay * size + taps[i] * depth;
            let sample = interpolate(&line.line, tap, 0., lerp);
            output[i % 2] += sample * SIGNS[i];
            feedback[i] = line.absorb(sample, self.memory);
        }

        let count = self.tank.len();
        hadamard(&mut feedback[..count]);
        for (i, line) in self.tank.iter_mut().enumerate() {
            let input = feed[i % 2] * SIGNS[count - 1 - i];
            line.line
                .push(quiet((input + feedback[i]) * self.normalization));
        }
        output.map(|sample| sample * self.normalization)
    }
}

/// Apply a real Hadamard matrix using only adds. The tank normalizes each row
/// so feedback stays energy-preserving before the decay filters.
fn hadamard(values: &mut [f32]) {
    let mut group = 1;
    while group < values.len() {
        for pair in values.chunks_exact_mut(group * 2) {
            let (a, b) = pair.split_at_mut(group);
            for (x, y) in a.iter_mut().zip(b) {
                (*x, *y) = (*x + *y, *x - *y);
            }
        }
        group *= 2;
    }
}
