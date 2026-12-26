use super::{EffectValues, Frame, amplitude, biquad::Biquad, mix};
use diva_domain::Param;

struct Speaker {
    enclosure: Biquad,
    cone: Biquad,
    presence: Biquad,
    presence_gain: f32,
}

impl Speaker {
    fn process(&mut self, input: Frame) -> Frame {
        let cone = self.cone.process(self.enclosure.process(input));
        let presence = self.presence.process(cone);
        std::array::from_fn(|i| cone[i] + self.presence_gain * presence[i])
    }

    fn reset(&mut self) {
        self.enclosure.reset();
        self.cone.reset();
        self.presence.reset();
    }
}

pub(super) struct Processor {
    open: Speaker,
    closed: Speaker,
    voicing: Option<f32>,
    slew: f32,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate);
        Self {
            open: Speaker {
                enclosure: Biquad::high_pass(rate, 126., 0.67),
                cone: Biquad::low_pass(rate, 5_600_f64.min(0.39 * rate), 0.72),
                presence: Biquad::band_pass(rate, 2_500., 1.15),
                presence_gain: 0.38,
            },
            closed: Speaker {
                enclosure: Biquad::high_pass(rate, 103., 1.14),
                cone: Biquad::low_pass(rate, 4_050_f64.min(0.31 * rate), 0.82),
                presence: Biquad::band_pass(rate, 1_700., 0.85),
                presence_gain: 0.30,
            },
            voicing: None,
            slew: (1. - (-1. / (0.003 * rate)).exp()) as f32,
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.open.reset();
        self.closed.reset();
        self.voicing = None;
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let target = controls.value(Param::GuitarCabinetVoicing) as f32;
        let voicing = self.voicing.get_or_insert(target);
        *voicing += self.slew * (target - *voicing);
        // Keep both filters warm so automation can crossfade settled responses.
        let output = mix(self.open.process(input), self.closed.process(input), *voicing);
        let trim = amplitude(controls.value(Param::GuitarCabinetTrim));
        output.map(|sample| sample * trim)
    }
}
