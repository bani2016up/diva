//! Linked stereo gates with one detector, hysteresis latch and reversible gain envelope.
use super::{EffectValues, Frame, amplitude};
use diva_domain::{Effect, Param};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum GateState {
    Closed = 1,
    Opening,
    Open,
    Holding,
    Releasing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateReading {
    pub state: GateState,
    pub gain: f32,
}

impl GateReading {
    pub fn attenuation_db(self) -> f32 {
        if self.gain == 1. {
            0.
        } else {
            -20. * self.gain.log10()
        }
    }

    pub(crate) fn pack(self) -> u64 {
        (u64::from(self.state as u32) << 32) | u64::from(self.gain.to_bits())
    }

    pub(crate) fn unpack(bits: u64) -> Option<Self> {
        let state = match (bits >> 32) as u32 {
            1 => GateState::Closed,
            2 => GateState::Opening,
            3 => GateState::Open,
            4 => GateState::Holding,
            5 => GateState::Releasing,
            _ => return None,
        };
        Some(Self {
            state,
            gain: f32::from_bits(bits as u32),
        })
    }
}

/// The fast detector decay bridges successive waveform peaks. Hold and
/// Release independently shape the quieter section after the close crossing.
const PEAK_DECAY_MS: f64 = 1.5;

#[derive(Default)]
struct OnePole {
    low: Frame,
    cutoff: f64,
    weight: f32,
}

impl OnePole {
    fn low(&mut self, frame: Frame, hz: f64, rate: f64) -> Frame {
        if hz == 0. {
            self.low = frame;
            return frame;
        }
        if hz != self.cutoff {
            self.cutoff = hz;
            let radians = std::f64::consts::TAU * hz.min(0.45 * rate) / rate;
            self.weight = -(-radians).exp_m1() as f32;
        }
        for (low, input) in self.low.iter_mut().zip(frame) {
            *low += self.weight * (input - *low);
            if low.abs() < 1e-20 {
                *low = 0.;
            }
        }
        self.low
    }
}

struct Thresholds {
    db: [f64; 2],
    open: f32,
    close: f32,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            db: [f64::NEG_INFINITY; 2],
            open: 0.,
            close: 0.,
        }
    }
}

impl Thresholds {
    fn update(&mut self, threshold: f64, hysteresis: f64) {
        if self.db != [threshold, hysteresis] {
            self.db = [threshold, hysteresis];
            self.open = amplitude(threshold);
            self.close = amplitude(threshold - hysteresis);
        }
    }
}

struct Envelope {
    open: bool,
    position: f64,
    start: f64,
    value: f64,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            open: false,
            position: 1.,
            start: 0.,
            value: 0.,
        }
    }
}

impl Envelope {
    fn at(&mut self, open: bool, frames: f64, drum: bool) -> f32 {
        if open != self.open {
            self.open = open;
            self.start = self.value;
            self.position = 0.;
        }
        if self.position < 1. {
            self.position = (self.position + frames.max(1.).recip()).min(1.);
            // Snap the accumulated fraction to unity at the configured sample count.
            if self.position > 1. - 1e-9 {
                self.position = 1.;
            }
            self.value = if open {
                let fraction = if drum {
                    1. - (1. - self.position).powi(32)
                } else {
                    self.position
                };
                self.start + (1. - self.start) * fraction
            } else {
                self.start * (1. - self.position)
            };
        }
        self.value as f32
    }
}

pub(super) struct Processor {
    rate: f64,
    drum: bool,
    params: [Param; 8],
    highpass: OnePole,
    lowpass: OnePole,
    thresholds: Thresholds,
    envelope: Envelope,
    peak: f32,
    peak_decay: f32,
    quiet: u32,
    reading: GateReading,
}

impl Processor {
    pub fn new(effect: Effect, rate: u32) -> Self {
        let rate = f64::from(rate);
        Self {
            rate,
            drum: effect == Effect::DrumGate,
            params: effect
                .params()
                .try_into()
                .expect("registered Gate controls"),
            highpass: OnePole::default(),
            lowpass: OnePole::default(),
            thresholds: Thresholds::default(),
            envelope: Envelope::default(),
            peak: 0.,
            peak_decay: (-1000. / (rate * PEAK_DECAY_MS)).exp() as f32,
            quiet: 0,
            reading: GateReading {
                state: GateState::Closed,
                gain: 1.,
            },
        }
    }

    pub fn reset(&mut self) {
        self.highpass.low = [0.; 2];
        self.lowpass.low = [0.; 2];
        self.envelope = Envelope::default();
        self.peak = 0.;
        self.quiet = 0;
    }

    pub fn reading(&self) -> GateReading {
        self.reading
    }

    pub fn process(
        &mut self,
        program: Frame,
        sidechain: Option<Frame>,
        controls: impl EffectValues,
    ) -> Frame {
        let [
            threshold,
            hysteresis,
            range,
            attack,
            hold,
            release,
            highpass,
            lowpass,
        ] = self.params;
        let key = sidechain.unwrap_or(program);
        let cutoff = controls.value(highpass);
        let low = self.highpass.low(key, cutoff, self.rate);
        let detector = if cutoff == 0. {
            key
        } else {
            [key[0] - low[0], key[1] - low[1]]
        };
        let detector = self
            .lowpass
            .low(detector, controls.value(lowpass), self.rate);
        if controls.listening_to_band(None) {
            controls.monitor(detector);
        }
        let peak = detector[0].abs().max(detector[1].abs());
        self.peak = peak.max(self.peak * self.peak_decay);
        if self.peak < 1e-20 {
            self.peak = 0.;
        }

        self.thresholds
            .update(controls.value(threshold), controls.value(hysteresis));
        let trigger = if self.envelope.open {
            self.thresholds.close
        } else {
            self.thresholds.open
        };
        let hold_frames = (controls.value(hold) * self.rate / 1000.).round() as u32;
        let open = if self.peak >= trigger {
            self.quiet = 0;
            true
        } else if self.envelope.open && self.quiet < hold_frames {
            self.quiet += 1;
            true
        } else {
            false
        };

        let transition = if open { attack } else { release };
        let frames = (controls.value(transition) * self.rate / 1000.).round();
        let openness = self.envelope.at(open, frames, self.drum);
        let floor = controls.gain(range);
        let gain = (1. - floor).mul_add(openness, floor);
        let complete = self.envelope.position == 1.;
        let state = match (open, self.quiet != 0, complete) {
            (true, true, _) => GateState::Holding,
            (true, false, false) => GateState::Opening,
            (true, false, true) => GateState::Open,
            (false, _, false) => GateState::Releasing,
            (false, _, true) => GateState::Closed,
        };
        self.reading = GateReading { state, gain };
        program.map(|sample| sample * gain)
    }
}
