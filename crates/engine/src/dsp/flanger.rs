//! A stereo fractional tap with a bounded feedback loop. Through-zero aligns
//! its inverted tap against the graph's built-in technically delayed dry path.
use super::{DelayLine, EffectValues, Frame, mix};
use diva_domain::{Effect, FlangerKeys, THROUGH_ZERO_REFERENCE_MS};
use std::f64::consts::TAU;

pub(super) struct Processor {
    line: DelayLine<Frame>,
    keys: FlangerKeys,
    polarity: f32,
    rate: f64,
    phase: f64,
}

impl Processor {
    pub(super) fn latency(effect: Effect, rate: u32) -> usize {
        if effect == Effect::ThroughZeroFlanger {
            (THROUGH_ZERO_REFERENCE_MS * f64::from(rate) / 1000.).round() as usize
        } else {
            0
        }
    }

    pub(super) fn new(effect: Effect, rate: u32) -> Self {
        let keys = effect.flanger_keys().expect("registered Flanger");
        let rate = f64::from(rate);
        // The entire +/-100% sweep fits even at the largest valid base.
        let longest = (2. * keys.base.spec().max * rate / 1000.).ceil() as usize + 1;
        Self {
            line: DelayLine::new(longest),
            keys,
            polarity: if effect == Effect::ThroughZeroFlanger {
                -1.
            } else {
                1.
            },
            rate,
            phase: 0.,
        }
    }

    pub(super) fn reset(&mut self) {
        self.line.reset();
        self.phase = 0.;
    }

    pub(super) fn process(
        &mut self,
        input: Frame,
        aligned: Frame,
        controls: impl EffectValues,
    ) -> Frame {
        let key = self.keys;
        let base = controls.value(key.base) * self.rate / 1000.;
        let depth = controls.value(key.depth) / 100.;
        let offset = controls.value(key.stereo_phase).to_radians();
        let feedback = (controls.value(key.feedback) / 100.) as f32;
        let blend = (controls.value(key.mix) / 100.) as f32;

        let angle = if controls.value(key.sweep_mode) == 1. {
            (controls.value(key.position) / 100.).asin()
        } else {
            self.phase * TAU
        };
        // Linear interpolation is a convex combination. Together with a
        // maximum feedback magnitude below one it keeps the loop bounded.
        let read = |channel, angle: f64| {
            let time = (base * (1. + depth * angle.sin())).max(1.);
            let whole = time as usize;
            let part = time.fract() as f32;
            let nearer: f32 = self.line.tap(whole)[channel];
            let farther: f32 = self.line.tap(whole + 1)[channel];
            (1. - part) * nearer + part * farther
        };
        let tapped = [read(0, angle), read(1, angle + offset)];
        self.line.push(std::array::from_fn(|channel| {
            let returned = feedback * tapped[channel];
            // Drop subnormal feedback state during long silent renders.
            input[channel] + if returned.abs() < 1e-20 { 0. } else { returned }
        }));
        self.phase = (self.phase + controls.value(key.rate) / self.rate).fract();
        mix(aligned, tapped.map(|sample| self.polarity * sample), blend)
    }
}
