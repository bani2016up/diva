//! Two offset stereo delays or a left/center/right ensemble. The wet history is
//! allocated off the callback. Its musical offsets add no technical latency.
use super::{DelayLine, EffectValues, Frame, mix};
use diva_domain::{ChorusParameters, Effect};
use std::f64::consts::TAU;

const SMOOTH_SECONDS: f64 = 0.018;
// Also bound the motion during a change in excursion or modulation rate.
const MAX_TAP_STEP: f64 = 0.035;

#[derive(Clone, Copy)]
struct Motion {
    rate_hz: f64,
    depth: f64,
}

#[derive(Default)]
struct WetFilter {
    cutoff: f64,
    coefficient: f32,
    memory: Frame,
}

impl WetFilter {
    fn process(&mut self, input: Frame, hz: f64, sample_rate: f64) -> Frame {
        if self.cutoff != hz {
            self.cutoff = hz;
            let cutoff = hz.max(20.).min(sample_rate * 0.45);
            self.coefficient = (1. - (-TAU * cutoff / sample_rate).exp()) as f32;
        }
        // Fade in the low cut below 20 Hz. At zero the filter contributes
        // nothing, even when its state is still settling after an edit.
        let amount = (hz / 20.).min(1.) as f32;
        std::array::from_fn(|i| {
            self.memory[i] += self.coefficient * (input[i] - self.memory[i]);
            input[i] - amount * self.memory[i]
        })
    }
}

pub(super) struct Processor {
    kind: Effect,
    params: ChorusParameters,
    sample_rate: f64,
    smooth: f64,
    phase: f64,
    motion: Option<Motion>,
    delays: [f64; 3],
    history: DelayLine<Frame>,
    filter: WetFilter,
}

impl Processor {
    pub(super) fn new(kind: Effect, rate: u32) -> Self {
        let params = kind.chorus_parameters().expect("registered Chorus effect");
        let sample_rate = f64::from(rate);
        let longest_ms = params.voices.last().unwrap().delay_ms + params.max_excursion_ms;
        Self {
            kind,
            params,
            sample_rate,
            smooth: 1. - (-1. / (SMOOTH_SECONDS * sample_rate)).exp(),
            phase: 0.,
            motion: None,
            delays: [0.; 3],
            history: DelayLine::new((longest_ms * sample_rate / 1000.).ceil() as usize + 2),
            filter: WetFilter::default(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.phase = 0.;
        self.motion = None;
        self.history.reset();
        self.filter = WetFilter::default();
    }

    pub(super) fn process(
        &mut self,
        input: Frame,
        aligned: Frame,
        control: impl EffectValues,
    ) -> Frame {
        let next = Motion {
            rate_hz: control.value(self.params.rate),
            depth: control.value(self.params.depth),
        };
        let first = self.motion.is_none();
        let current = self.motion.get_or_insert(next);
        current.rate_hz += self.smooth * (next.rate_hz - current.rate_hz);
        current.depth += self.smooth * (next.depth - current.depth);
        let excursion = self.params.excursion_ms(current.rate_hz, current.depth);
        let mut taps = [[0.; 2]; 3];
        for (index, voice) in self.params.voices.iter().enumerate() {
            let ms = voice.delay_ms + excursion * (TAU * (self.phase + voice.phase_cycles)).sin();
            let requested = (ms * self.sample_rate / 1000.).max(1.);
            let delay = &mut self.delays[index];
            if first {
                *delay = requested;
            } else {
                *delay += (requested - *delay).clamp(-MAX_TAP_STEP, MAX_TAP_STEP);
            }
            taps[index] = tap(&self.history, *delay);
        }
        self.phase = (self.phase + current.rate_hz / self.sample_rate).fract();
        self.history.push(input);

        let wet = if self.kind == Effect::ChorusClassic {
            [taps[0][0], taps[1][1]]
        } else {
            // Weight the direct sides and shared voice for similar perceived
            // power to Classic without adding a coincident dry copy.
            let center = 0.185 * (taps[1][0] + taps[1][1]);
            [0.83 * taps[0][0] + center, 0.83 * taps[2][1] + center]
        };
        let [l, r] = self
            .filter
            .process(wet, control.value(self.params.low_cut), self.sample_rate);
        let mid = 0.5 * (l + r);
        let side = 0.5 * (l - r) * (control.value(self.params.width) / 100.) as f32;
        mix(
            aligned,
            [mid + side, mid - side],
            (control.value(self.params.mix) / 100.) as f32,
        )
    }
}

fn tap(history: &DelayLine<Frame>, delay: f64) -> Frame {
    let whole = delay as usize;
    let amount = (delay - whole as f64) as f32;
    mix(history.tap(whole), history.tap(whole + 1), amount)
}
