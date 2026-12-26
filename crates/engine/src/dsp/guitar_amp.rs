use super::{EffectValues, Frame, amplitude, biquad::Biquad};
use diva_domain::Param;
use std::f64::consts::FRAC_1_SQRT_2;

// Preamp gain, negative-half knee and makeup for the three saved Mode choices.
const MODES: [[f32; 3]; 3] = [[1.45, 0.87, 0.93], [4.8, 0.72, 0.63], [14., 0.63, 0.43]];

fn soft_knee(input: f32, negative_knee: f32) -> f32 {
    let knee = if input < 0. { negative_knee } else { 1. };
    let scaled = input / knee;
    input / (1. + scaled * scaled).sqrt()
}

/// Static preamp curve for the Guitar Amp editor. Frequency filters are independent.
pub fn guitar_amp_transfer(input: f32, mode: usize, drive: f64, trim: f64) -> f32 {
    let [gain, negative_knee, makeup] = MODES[mode.min(MODES.len() - 1)];
    makeup * amplitude(trim) * soft_knee(input * gain * amplitude(drive), negative_knee)
}

pub(super) struct Processor {
    input_cut: Biquad,
    preamp_band: Biquad,
    output_cut: Biquad,
    profile: Option<[f32; 3]>,
    slew: f32,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate);
        Self {
            input_cut: Biquad::high_pass(rate, 74., FRAC_1_SQRT_2),
            preamp_band: Biquad::low_pass(rate, 5_800., FRAC_1_SQRT_2),
            output_cut: Biquad::high_pass(rate, 32., FRAC_1_SQRT_2),
            profile: None,
            slew: (1. - (-1. / (0.003 * rate)).exp()) as f32,
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.input_cut.reset();
        self.preamp_band.reset();
        self.output_cut.reset();
        self.profile = None;
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let target = MODES[controls.value(Param::GuitarAmpMode) as usize];
        let profile = self.profile.get_or_insert(target);
        for (value, target) in profile.iter_mut().zip(target) {
            *value += self.slew * (target - *value);
        }
        let [gain, negative_knee, makeup] = *profile;
        let drive = gain * amplitude(controls.value(Param::GuitarAmpDrive));
        let output = makeup * amplitude(controls.value(Param::GuitarAmpTrim));
        // Shape the pickup bandwidth before applying an asymmetric soft knee.
        // The second high-pass removes the DC term produced by asymmetry.
        let voiced = self.preamp_band.process(self.input_cut.process(input));
        let clipped = voiced.map(|x| soft_knee(x * drive, negative_knee));
        self.output_cut.process(clipped).map(|sample| sample * output)
    }
}
