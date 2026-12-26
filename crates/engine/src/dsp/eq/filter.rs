//! A trapezoidal state-variable section. The two integrator memories keep
//! their meaning when a drag or automation changes the filter frequency.
use super::Frame;
use diva_domain::EqShape;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Setting {
    pub shape: EqShape,
    pub hz: f64,
    pub gain: f64,
    pub q: f64,
    pub stages: usize,
}

impl Setting {
    pub fn fixed(shape: EqShape, hz: f64, gain: f64) -> Self {
        Self {
            shape,
            hz,
            gain,
            q: FRAC_1_SQRT_2,
            stages: 1,
        }
    }

    fn design(self, rate: f64, monitor: bool) -> Design {
        let mut design = Design::default();
        let warp = (PI * self.hz / rate).tan();
        let k = self.q.recip();
        let section = if self.shape.is_cut() {
            // Butterworth pole pairs place the *whole* cascade at -3 dB.
            // Applying resonance to only one pair avoids multiplying Q.
            design.len = self.stages;
            for (i, section) in design.sections[..self.stages].iter_mut().enumerate() {
                let angle = PI * (2 * i + 1) as f64 / (4 * self.stages) as f64;
                let scale = if !monitor && i == 0 {
                    FRAC_1_SQRT_2 / self.q
                } else {
                    1.
                };
                let low_pass = (self.shape == EqShape::HighCut) != monitor;
                *section = Section::cut(warp, 2. * angle.sin() * scale, low_pass);
            }
            return design;
        } else if monitor {
            match self.shape {
                EqShape::LowShelf | EqShape::HighShelf => Section::cut(
                    warp,
                    k.max(std::f64::consts::SQRT_2),
                    self.shape == EqShape::LowShelf,
                ),
                _ => Section::new(warp, k, [0., k, 0.]),
            }
        } else {
            let a = 10f64.powf(self.gain / 40.);
            match self.shape {
                EqShape::Bell => Section::new(warp, k / a, [1., (a - 1. / a) * k, 0.]),
                EqShape::LowShelf => {
                    Section::new(warp / a.sqrt(), k, [1., k * (a - 1.), a * a - 1.])
                }
                EqShape::HighShelf => {
                    Section::new(warp * a.sqrt(), k, [a * a, k * (1. - a) * a, 1. - a * a])
                }
                EqShape::Notch => Section::new(warp, k, [1., -k, 0.]),
                EqShape::LowCut | EqShape::HighCut => unreachable!(),
            }
        };
        design.sections[0] = section;
        design.len = 1;
        design
    }

    pub fn response(self, rate: f64) -> Design {
        self.design(rate, false)
    }
}

#[derive(Default, Clone, Copy)]
struct Section {
    warp: f64,
    damping: f64,
    integrators: [f64; 3],
    mix: [f64; 3],
}

impl Section {
    fn new(g: f64, k: f64, mix: [f64; 3]) -> Self {
        let a = 1. / (1. + g * (g + k));
        Self {
            warp: g,
            damping: k,
            integrators: [a, a * g, a * g * g],
            mix,
        }
    }

    fn cut(g: f64, k: f64, low_pass: bool) -> Self {
        Self::new(
            g,
            k,
            if low_pass {
                [0., 0., 1.]
            } else {
                [1., -k, -1.]
            },
        )
    }

    fn process(self, state: &mut [[f64; 2]; 2], input: Frame) -> Frame {
        let [a, b, c] = self.integrators;
        let [dry, bp, lp] = self.mix;
        std::array::from_fn(|i| {
            let x = f64::from(input[i]);
            let [u, v] = state[i];
            let band = a * u + b * (x - v);
            let low = v + b * u + c * (x - v);
            state[i] = [2. * band - u, 2. * low - v];
            (dry * x + bp * band + lp * low) as f32
        })
    }

    // Evaluate the same mix of 1, s/D and 1/D as the integrators, with
    // D = s² + damping*s + 1 at the bilinear image of the display frequency.
    fn power(&self, warp: f64) -> f64 {
        let y = warp / self.warp;
        let re = 1. - y * y;
        let im = y * self.damping;
        let [dry, bp, lp] = self.mix;
        ((dry * re + lp).powi(2) + (dry * im + bp * y).powi(2)) / (re * re + im * im)
    }
}

#[derive(Default)]
pub(super) struct Design {
    sections: [Section; 4],
    len: usize,
}

impl Design {
    pub fn power(&self, warp: f64) -> f64 {
        self.sections[..self.len]
            .iter()
            .map(|section| section.power(warp))
            .product()
    }
}

#[derive(Default)]
pub(super) struct Filter {
    tuning: Option<Setting>,
    design: Design,
    memory: [[[f64; 2]; 2]; 4],
}

impl Filter {
    pub fn process(&mut self, frame: Frame, setting: Setting, rate: f64, monitor: bool) -> Frame {
        if self.tuning != Some(setting) {
            if self
                .tuning
                .is_some_and(|last| last.shape != setting.shape || last.stages != setting.stages)
            {
                self.memory = Default::default();
            }
            self.design = setting.design(rate, monitor);
            self.tuning = Some(setting);
        }
        let mut output = frame;
        for i in 0..self.design.len {
            output = self.design.sections[i].process(&mut self.memory[i], output);
        }
        output
    }
}
