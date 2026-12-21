use crate::{Workspace, ui::*};
use diva_domain::{Effect, Id, Param, Target};
use rune::{El, Shape, canvas, el};

// Static control diagrams are normalized transfer or decay sketches, never metered samples.
fn response(effect: Effect, x: f32, a: f32, b: f32) -> f32 {
    match effect {
        Effect::Eq => {
            let hz = 20. * 1000_f32.powf(x);
            let highpass = hz / (hz * hz + a * a).sqrt();
            let shelf = b / (1. + (4000. / hz).powi(2));
            0.5 + (20. * highpass.log10() + shelf) / 30.
        }
        Effect::Compressor => {
            let db = -48. + 48. * x;
            let out = if db > a { a + (db - a) / b } else { db };
            (out + 48.) / 48.
        }
        Effect::Saturator => {
            let drive = 10_f32.powf(a / 20.);
            let input = 2. * x - 1.;
            let wet = (drive * input).tanh();
            0.5 + 0.46 * (input + (wet - input) * b / 100.)
        }
        Effect::Delay => {
            let t = x * 3. / (a / 1000.);
            let envelope = (b / 100.).powf(t.floor()) * (-18. * t.fract()).exp();
            0.5 + 0.45 * envelope * (2. * std::f32::consts::PI * t * 4.).cos()
        }
        Effect::Reverb => 0.5 + 0.46 * (-6.91 * x * 4. / a).exp() * (x * 180.).sin() * b / 100.,
    }
    .clamp(0.03, 0.97)
}

impl Workspace {
    pub(super) fn fx_controls(&self, id: Id, effect: Effect, width: f32, height: f32) -> El {
        let [a, b] = effect.params().map(|p| Target::Node(id, p));
        let color = self.target_tint(a);
        let w = width - 16.;
        let h = height - 72.;
        let mut shape = Shape::new();
        for n in 1..8 {
            shape = shape.rect([n as f32 * w / 8., 0., 0.6, h], rgb(SURFACE));
        }
        for n in 1..4 {
            shape = shape.rect([0., n as f32 * h / 4., w, 0.6], rgb(RAISED));
        }
        let (av, bv) = (self.value(a) as f32, self.value(b) as f32);
        let points: Vec<_> = (0..=160)
            .map(|i| {
                let x = i as f32 / 160.;
                [x * w, h * (1. - response(effect, x, av, bv))]
            })
            .collect();
        shape = shape.stroke(points, 1.5, color);
        let dial = (width - 12.) / 2.;
        let bypass = self.value(Target::Node(id, Param::Bypass)) > 0.;
        el().size(width, height)
            .child(
                el().absolute(8., 6.)
                    .size(w, h)
                    .clip_soft(2.)
                    .fill(rgb(WELL))
                    .label("Control response")
                    .opacity(if bypass { 0.4 } else { 1. })
                    .child(canvas(shape).absolute(0., 0.).size(w, h)),
            )
            .child(self.dial(a, dial).absolute(4., height - 62.))
            .child(self.dial(b, dial).absolute(8. + dial, height - 62.))
    }
}
