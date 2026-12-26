use super::DelayLine;
use crate::dsp::{EffectValues, Frame, amplitude, mix};
use diva_domain::{DelayParameters, DelayStereo, DelayTransition, Effect, Param, delay_pattern};
use std::f64::consts::TAU;

const FADE_SECONDS: f64 = 0.012;
const MAX_MOD_DEPTH_MS: f64 = 12.;
const LOOP_LIMIT: f32 = 8.;

#[derive(Default)]
struct TapHead {
    current: f64,
    next: f64,
    fade: u32,
}

impl TapHead {
    fn read(
        &mut self,
        target: f64,
        transition: DelayTransition,
        fade_frames: u32,
        tap: impl Fn(f64) -> [f32; 2],
    ) -> [f32; 2] {
        if self.current == 0. {
            self.current = target;
        }
        match transition {
            DelayTransition::Jump => {
                self.current = target;
                self.fade = 0;
            }
            DelayTransition::Repitch => {
                // Bound read speed even for an abrupt move to a much longer tap.
                let difference = target - self.current;
                if difference.abs() < 0.001 {
                    self.current = target;
                } else {
                    self.current += (difference / f64::from(fade_frames)).clamp(-0.75, 0.75);
                }
                self.fade = 0;
            }
            DelayTransition::Fade => {
                if self.fade == 0 && target != self.current {
                    self.next = target;
                    self.fade = fade_frames;
                }
                if self.fade != 0 {
                    let amount = 1. - self.fade as f32 / fade_frames as f32;
                    let old = tap(self.current);
                    let new = tap(self.next);
                    self.fade -= 1;
                    if self.fade == 0 {
                        self.current = self.next;
                    }
                    // Both heads stay fixed for one crossfade. A continuously
                    // moving curve takes its next destination at the boundary.
                    return mix(old, new, amount);
                }
            }
        }
        tap(self.current)
    }
}

fn read_tap(line: &DelayLine<Frame>, frames: f64, channel: usize) -> f32 {
    let frames = frames.clamp(1., line.len() as f64);
    let whole = frames as usize;
    let a = line.tap(whole)[channel];
    let fraction = (frames - whole as f64) as f32;
    if fraction == 0. {
        a
    } else {
        let b = line.tap(whole + 1)[channel];
        a + fraction * (b - a)
    }
}

#[derive(Default)]
struct OnePole {
    cutoff: f64,
    coefficient: f32,
    history: Frame,
}

impl OnePole {
    fn low(&mut self, input: Frame, hz: f64, rate: f64) -> Frame {
        if hz != self.cutoff {
            self.cutoff = hz;
            self.coefficient = (1. - (-TAU * hz.min(0.49 * rate) / rate).exp()) as f32;
        }
        for (history, sample) in self.history.iter_mut().zip(input) {
            *history += self.coefficient * (sample - *history);
            if history.abs() < 1e-20 {
                *history = 0.;
            }
        }
        self.history
    }

    fn reset(&mut self) {
        self.history = [0.; 2];
    }
}

/// Four short all-pass stages smear each return and use distinct delays for L/R.
struct Diffusion {
    stages: [DelayLine<Frame>; 4],
    times: [[usize; 2]; 4],
}

impl Diffusion {
    fn new(rate: f64) -> Self {
        let times = [[3.1, 4.7], [5.9, 7.3], [9.7, 11.9], [13.7, 17.3]]
            .map(|pair| pair.map(|ms| (rate * ms / 1_000.).round().max(1.) as usize));
        Self {
            stages: times.map(|[left, right]| DelayLine::new(left.max(right))),
            times,
        }
    }

    fn process(&mut self, input: Frame, amount: f32) -> Frame {
        let mut wet = input;
        for (line, [left, right]) in self.stages.iter_mut().zip(self.times) {
            let gain = 0.58;
            let stored = [line.tap(left)[0], line.tap(right)[1]];
            let next = [wet[0] + gain * stored[0], wet[1] + gain * stored[1]];
            line.push(next);
            wet = [stored[0] - gain * next[0], stored[1] - gain * next[1]];
        }
        mix(input, wet, amount)
    }

    fn reset(&mut self) {
        for line in &mut self.stages {
            line.reset();
        }
    }
}

/// Average then hold each read group. Unlike rounding to the nearest step,
/// truncation toward zero lets reduced-resolution feedback decay into silence.
#[derive(Default)]
struct LoFi {
    sum: Frame,
    held: Frame,
    count: u32,
}

impl LoFi {
    fn process(&mut self, input: Frame, wear: f32, rate: f64) -> Frame {
        if wear == 0. {
            *self = Self::default();
            return input;
        }
        let period = (1. + rate * f64::from(wear) / 4_000.).round() as u32;
        let scale = 2_f32.powf(14. - 10. * wear);
        for (sum, sample) in self.sum.iter_mut().zip(input) {
            *sum += sample;
        }
        self.count += 1;
        if self.count >= period {
            let divisor = self.count as f32;
            self.held = self.sum.map(|sum| (sum * scale / divisor).trunc() / scale);
            self.count = 0;
            self.sum = [0.; 2];
        }
        self.held
    }
}

enum Color {
    Clean,
    Tape(OnePole),
    Diffuse(Box<Diffusion>),
    Rhythm,
    LoFi(LoFi),
}

impl Color {
    fn reset(&mut self) {
        match self {
            Self::Tape(low_pass) => low_pass.reset(),
            Self::Diffuse(diffusion) => diffusion.reset(),
            Self::LoFi(clock) => *clock = LoFi::default(),
            Self::Clean | Self::Rhythm => {}
        }
    }
}

pub(in crate::dsp) struct Processor {
    params: DelayParameters,
    line: DelayLine<Frame>,
    color: Color,
    heads: [TapHead; 2],
    high_pass: OnePole,
    low_pass: OnePole,
    phase: f64,
    frames_per_ms: f64,
    rate: f64,
    fade_frames: u32,
}

impl Processor {
    pub fn new(effect: Effect, rate: u32) -> Self {
        let rate = f64::from(rate);
        let frames_per_ms = rate / 1_000.;
        let frames = (frames_per_ms * Param::Time.spec().max).ceil() as usize;
        let color = match effect {
            Effect::TapeDelay => Color::Tape(OnePole::default()),
            Effect::DiffuseDelay => Color::Diffuse(Box::new(Diffusion::new(rate))),
            Effect::RhythmDelay => Color::Rhythm,
            Effect::LofiDelay => Color::LoFi(LoFi::default()),
            _ => Color::Clean,
        };
        Self {
            params: effect.delay_parameters().expect("registered delay"),
            line: DelayLine::new(frames.max(1)),
            color,
            heads: Default::default(),
            high_pass: OnePole::default(),
            low_pass: OnePole::default(),
            phase: 0.,
            frames_per_ms,
            rate,
            fade_frames: (FADE_SECONDS * rate).ceil().max(1.) as u32,
        }
    }

    pub fn reset(&mut self) {
        self.line.reset();
        self.color.reset();
        self.heads = Default::default();
        self.high_pass.reset();
        self.low_pass.reset();
        self.phase = 0.;
    }

    pub fn process(&mut self, input: Frame, aligned: Frame, controls: impl EffectValues) -> Frame {
        let params = self.params;
        let stereo = DelayStereo::from_value(controls.value(params.stereo));
        let transition = DelayTransition::from_value(controls.value(params.transition));
        let left = controls.value(params.time);
        let times = [
            left,
            if stereo == DelayStereo::Linked {
                left
            } else {
                controls.value(params.right_time)
            },
        ];
        let character = params.character.map_or(0., |key| controls.value(key));
        let pattern = if matches!(self.color, Color::Rhythm) {
            delay_pattern(character)
        } else {
            &[]
        };
        let depth = controls.value(params.mod_depth) / 100. * MAX_MOD_DEPTH_MS * self.frames_per_ms;
        let wobble = if depth == 0. {
            [0.; 2]
        } else {
            let rate = controls.value(params.mod_rate);
            self.phase = (self.phase + rate / self.rate).fract();
            let (left, right) = (self.phase * TAU).sin_cos();
            [depth * left, depth * right]
        };
        let mut feedback = [0.; 2];
        let mut wet = [0.; 2];
        for channel in 0..2 {
            // Keep the legacy sample rounding, including values just below a
            // half-frame boundary. The musical clock supplies exact frame taps.
            let target = (self.rate * times[channel] / 1_000.)
                .round()
                .clamp(1., self.line.len() as f64);
            [feedback[channel], wet[channel]] =
                self.heads[channel].read(target, transition, self.fade_frames, |delay| {
                    let frames = delay + wobble[channel];
                    let primary = read_tap(&self.line, frames, channel);
                    let output = if pattern.is_empty() {
                        primary
                    } else {
                        pattern
                            .iter()
                            .map(|&(offset, weight)| {
                                read_tap(&self.line, frames * offset, channel) * weight
                            })
                            .sum()
                    };
                    [primary, output]
                });
        }
        match &mut self.color {
            Color::Tape(filter) => {
                wet = filter.low(wet, 5_800., self.rate);
                feedback = wet;
            }
            Color::Diffuse(diffusion) => {
                wet = diffusion.process(wet, character as f32 / 100.);
                feedback = wet;
            }
            Color::LoFi(clock) => {
                wet = clock.process(wet, character as f32 / 100., self.rate);
                feedback = wet;
            }
            Color::Clean | Color::Rhythm => {}
        }

        let low_cut = controls.value(params.low_cut);
        let high_cut = controls.value(params.high_cut);
        if low_cut > 0. {
            let low = self.high_pass.low(feedback, low_cut, self.rate);
            feedback = [feedback[0] - low[0], feedback[1] - low[1]];
        } else {
            self.high_pass.reset();
        }
        if high_cut > 0. {
            feedback = self.low_pass.low(feedback, high_cut, self.rate);
        } else {
            self.low_pass.reset();
        }

        let mut source = input;
        if stereo == DelayStereo::PingPong {
            source = [0.5 * (input[0] + input[1]), 0.];
            feedback.swap(0, 1);
        }
        let coefficient = (controls.value(params.feedback) / 100.) as f32;
        // Bound the loop when diffusion or a moving high-pass can transiently
        // concentrate energy. The original clean loop remains sample exact.
        let bounded = !matches!(self.color, Color::Clean) || low_cut > 0. || high_cut > 0.;
        let mut write = std::array::from_fn(|i| {
            let echo = if bounded {
                feedback[i].clamp(-LOOP_LIMIT, LOOP_LIMIT)
            } else {
                feedback[i]
            };
            source[i] + coefficient * echo
        });
        if matches!(self.color, Color::Tape(_)) {
            let drive = amplitude(character) - 1.;
            write = write.map(|sample| sample / (1. + drive * sample.abs()));
        }
        self.line.push(write);

        match controls.value(params.mix) {
            0. => aligned,
            100. => wet,
            amount => mix(aligned, wet, (amount / 100.) as f32),
        }
    }
}
