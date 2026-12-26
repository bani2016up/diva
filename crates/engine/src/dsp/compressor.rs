use super::{DelayLine, EffectValues, Frame, amplitude, mix};
use diva_domain::{Effect, Node, NodeKind, Param, Project, Target};

const LOOKAHEAD_MS: [u32; 4] = [0, 1, 3, 10];

pub(crate) fn lookahead_frames(choice: f64, rate: u32) -> usize {
    let ms = u64::from(LOOKAHEAD_MS[choice as usize]);
    ((ms * u64::from(rate) + 500) / 1000) as usize
}

/// The renderer reserves the largest tap needed over the whole score. A live
/// edit that changes the reservation must prepare a new plan off the callback.
pub(crate) fn compressor_lookahead(project: &Project, node: &Node) -> Option<usize> {
    let key = Param::CompressorLookahead;
    if !(node.kind == NodeKind::Effect(Effect::Compressor)
        || (node.kind == NodeKind::Splitter
            && !node.midi_split.enabled
            && super::splitter::selector_values(project, node)
                .any(|value| Effect::from_value(value) == Some(Effect::Compressor))))
    {
        return Some(0);
    }
    let base = *node.controls.get(&key)?;
    let lane = project.curve(Target::Node(node.id, key));
    std::iter::once(base)
        .chain(lane.into_iter().flat_map(|lane| {
            [Some(lane.base), lane.override_value]
                .into_iter()
                .flatten()
                .chain(lane.points.iter().map(|point| point.value))
        }))
        .try_fold(0, |largest, value| {
            key.spec()
                .accepts(value)
                .then(|| largest.max(value as usize))
        })
}

/// Static detector transfer used by DSP and the native Compressor response plot.
pub fn compressor_output_db(
    level: f32,
    threshold: f32,
    ratio: f32,
    knee: f32,
    progressive: bool,
) -> f32 {
    level + gain_db(level - threshold, ratio, knee, progressive)
}

fn gain_db(above: f32, ratio: f32, knee: f32, progressive: bool) -> f32 {
    let depth = if knee > 0. && above.abs() < knee * 0.5 {
        let within = above + knee * 0.5;
        within * within / (2. * knee)
    } else {
        above.max(0.)
    };
    let slope = if progressive {
        // Ease into compression and converge on the selected ratio as level rises.
        1. - 0.65 / (1. + depth / 6.)
    } else {
        1.
    };
    depth * (1. / ratio - 1.) * slope
}

#[derive(Clone, Copy)]
enum Response {
    Peak,
    Rms,
    Level,
    Bus,
    Progressive,
}

impl Response {
    fn from_value(value: f64) -> Self {
        match value as u8 {
            1 => Self::Rms,
            2 => Self::Level,
            3 => Self::Bus,
            4 => Self::Progressive,
            _ => Self::Peak,
        }
    }
}

struct TimeCoefficients {
    ms: f64,
    weight: f32,
}

impl TimeCoefficients {
    fn new() -> Self {
        Self {
            ms: -1.,
            weight: 0.,
        }
    }

    fn fixed(ms: f64, seconds: f32, rate: u32) -> Self {
        let weight = 1. - (-1. / (rate as f32 * seconds)).exp();
        Self { ms, weight }
    }

    fn at(&mut self, ms: f64, rate: u32) -> f32 {
        if self.ms != ms {
            self.ms = ms;
            // Preserve the original operation order and f32 time constant.
            let seconds = (ms / 1000.) as f32;
            self.weight = 1. - (-1. / (rate as f32 * seconds)).exp();
        }
        self.weight
    }
}

pub(super) struct Processor {
    rate: u32,
    detector: DelayLine<Frame>,
    envelope: f32,
    energy: f32,
    history: f32,
    attack: TimeCoefficients,
    release: TimeCoefficients,
    history_attack: TimeCoefficients,
    history_release: TimeCoefficients,
    low: Frame,
    filter_hz: f32,
    filter_weight: f32,
    gain: f32,
}

impl Processor {
    pub fn new(rate: u32, latency: usize) -> Self {
        Self {
            rate,
            detector: DelayLine::new(latency),
            envelope: 0.,
            energy: 0.,
            history: 0.,
            attack: TimeCoefficients::fixed(2., 0.002, rate),
            release: TimeCoefficients::fixed(80., 0.080, rate),
            history_attack: TimeCoefficients::new(),
            history_release: TimeCoefficients::new(),
            low: [0.; 2],
            filter_hz: 0.,
            filter_weight: 0.,
            gain: 1.,
        }
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.envelope = 0.;
        self.energy = 0.;
        self.history = 0.;
        self.low = [0.; 2];
        self.gain = 1.;
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    fn detector(&mut self, input: Frame, controls: impl EffectValues) -> Frame {
        let look = lookahead_frames(controls.value(Param::CompressorLookahead), self.rate);
        let delay = self.detector.len().saturating_sub(look);
        let mut frame = if delay == 0 {
            input
        } else {
            self.detector.tap(delay)
        };
        if self.detector.len() != 0 {
            self.detector.push(input);
        }
        let hz = controls.value(Param::SidechainHighPass) as f32;
        if hz != self.filter_hz {
            self.filter_hz = hz;
            self.filter_weight = 1. - (-std::f32::consts::TAU * hz / self.rate as f32).exp();
        }
        if hz > 0. {
            for (value, low) in frame.iter_mut().zip(&mut self.low) {
                *low += self.filter_weight * (*value - *low);
                *value -= *low;
            }
        } else {
            self.low = frame;
        }
        frame
    }

    fn level(&mut self, detector: Frame, mode: Response, attack_ms: f64, release_ms: f64) -> f32 {
        let peak = detector[0].abs().max(detector[1].abs());
        let release = self.release.at(release_ms, self.rate);
        let weighting = |rising, attack| if rising { attack } else { release };
        if matches!(mode, Response::Rms) {
            self.history = 0.;
            let attack = self.attack.at(attack_ms, self.rate);
            let power = 0.5 * (detector[0] * detector[0] + detector[1] * detector[1]);
            self.energy += weighting(power > self.energy, attack) * (power - self.energy);
            self.envelope = self.energy.sqrt();
            return self.envelope;
        }
        // Preserve the peak envelope on a switch into RMS, which has a different
        // state representation but shares the same linked control gain.
        let mut detect = peak;
        if matches!(mode, Response::Bus | Response::Level) {
            let rms = (0.5 * (detector[0] * detector[0] + detector[1] * detector[1])).sqrt();
            detect = if matches!(mode, Response::Bus) {
                0.6 * peak + 0.4 * rms
            } else {
                rms
            };
            let (on, off) = if matches!(mode, Response::Bus) {
                (attack_ms.max(15.) * 2., release_ms * 2.)
            } else {
                (attack_ms.max(25.) * 4., release_ms * 5.)
            };
            let history_change = if detect > self.history {
                self.history_attack.at(on, self.rate)
            } else {
                self.history_release.at(off, self.rate)
            };
            self.history += history_change * (detect - self.history);
        } else {
            self.history = 0.;
        }
        let attack_ms = if matches!(mode, Response::Progressive) {
            attack_ms + 8.
        } else {
            attack_ms
        };
        let attack = self.attack.at(attack_ms, self.rate);
        self.envelope += weighting(detect > self.envelope, attack) * (detect - self.envelope);
        self.energy = self.envelope * self.envelope;
        // Vary the blend over onset as well as recovery. The Level history
        // has time to charge only on sustained input, then decays slowly.
        match mode {
            Response::Bus => 0.85 * self.envelope + 0.15 * self.history,
            Response::Level => 0.65 * self.envelope + 0.35 * self.history,
            _ => self.envelope,
        }
    }

    pub fn process(
        &mut self,
        input: Frame,
        aligned: Frame,
        sidechain: Option<Frame>,
        controls: impl EffectValues,
    ) -> Frame {
        let db = controls.value(Param::Threshold);
        let ratio = controls.value(Param::Ratio) as f32;
        let knee = controls.value(Param::CompressorKnee) as f32;
        let mode = Response::from_value(controls.value(Param::CompressorResponse));
        let detector = self.detector(sidechain.unwrap_or(input), controls);
        let level = self.level(
            detector,
            mode,
            controls.value(Param::CompressorAttack),
            controls.value(Param::CompressorRelease),
        );
        let threshold = amplitude(db);
        let progressive = matches!(mode, Response::Progressive);
        self.gain = if knee == 0. && !progressive {
            if level <= threshold {
                1.
            } else {
                (level / threshold).powf(1. / ratio - 1.)
            }
        } else {
            let db = 20. * (level / threshold).max(f32::MIN_POSITIVE).log10();
            10f32.powf(gain_db(db, ratio, knee, progressive) / 20.)
        };
        let makeup = amplitude(controls.value(Param::CompressorMakeup));
        let wet = aligned.map(|value| value * (self.gain * makeup));
        let wet_amount = controls.value(Param::CompressorMix) as f32 / 100.;
        match wet_amount {
            0. => aligned,
            1. => wet,
            _ => mix(aligned, wet, wet_amount),
        }
    }
}

#[cfg(test)]
mod tests;
