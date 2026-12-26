#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Curve {
    Tanh,
    Soft,
    Hard,
    Tube,
    Tape,
    Fold,
}

const CURVES: [Curve; 6] = [
    Curve::Tanh,
    Curve::Soft,
    Curve::Hard,
    Curve::Tube,
    Curve::Tape,
    Curve::Fold,
];

const TUBE_BIAS: f64 = 0.42;
const TUBE_ZERO: f64 = 0.396_930_432_005_077_55;
const TAPE_GAIN: f64 = 0.8;

impl Curve {
    pub fn from_index(index: usize) -> Self {
        CURVES.get(index).copied().unwrap_or(Self::Tanh)
    }

    pub fn transfer(self, x: f32) -> f32 {
        match self {
            Self::Tanh => x.tanh(),
            Self::Soft => x / x.hypot(1.),
            Self::Hard => x.clamp(-1., 1.),
            Self::Tube => (x + TUBE_BIAS as f32).tanh() - TUBE_ZERO as f32,
            Self::Tape => (x * TAPE_GAIN as f32).tanh(),
            Self::Fold => x.sin(),
        }
    }

    pub fn antiderivative(self, x: f32) -> f64 {
        let x = f64::from(x);
        match self {
            Self::Tanh => log_cosh(x),
            Self::Soft => x.hypot(1.),
            Self::Hard => {
                let a = x.abs();
                if a <= 1. { 0.5 * a * a } else { a - 0.5 }
            }
            Self::Tube => log_cosh(x + TUBE_BIAS) - TUBE_ZERO * x,
            Self::Tape => log_cosh(TAPE_GAIN * x) / TAPE_GAIN,
            Self::Fold => -x.cos(),
        }
    }
}

fn log_cosh(x: f64) -> f64 {
    let a = x.abs();
    a + (-2. * a).exp().ln_1p() - std::f64::consts::LN_2
}

/// Static wet transfer for a driven sample. Tape's detector and Tube's DC
/// filter change the response over time and aren't part of this trace.
pub fn saturator_transfer(curve: usize, driven: f32) -> f32 {
    Curve::from_index(curve).transfer(driven)
}
