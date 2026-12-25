use super::{EffectValues, Frame};
use diva_domain::Param;

/// A fixed ring that can forget its contents in constant time at a transport boundary.
pub(crate) struct DelayLine<T> {
    data: Box<[T]>,
    cursor: usize,
    filled: usize,
}

impl<T: Copy + Default> DelayLine<T> {
    pub fn new(frames: usize) -> Self {
        Self {
            data: vec![T::default(); frames].into_boxed_slice(),
            cursor: 0,
            filled: 0,
        }
    }

    pub fn reset(&mut self) {
        self.cursor = 0;
        self.filled = 0;
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn tap(&self, frames: usize) -> T {
        debug_assert!(frames > 0 && frames <= self.len());
        if self.filled < frames {
            return T::default();
        }
        let index = if self.cursor >= frames {
            self.cursor - frames
        } else {
            self.len() + self.cursor - frames
        };
        self.data[index]
    }

    pub fn push(&mut self, input: T) {
        self.data[self.cursor] = input;
        self.cursor += 1;
        if self.cursor == self.len() {
            self.cursor = 0
        }
        self.filled = (self.filled + 1).min(self.len());
    }

    pub fn delay(&mut self, input: T, frames: usize) -> T {
        if frames == 0 {
            return input;
        }
        let result = self.tap(frames);
        self.push(input);
        result
    }
}

/// Technical path latency only. Musical echoes never enter this calculation.
pub(crate) fn alignment(paths: &[usize]) -> (usize, Vec<usize>) {
    let latest = paths.iter().max().copied().unwrap_or_default();
    (latest, paths.iter().map(|p| latest - p).collect())
}

pub(super) struct Processor {
    line: DelayLine<Frame>,
    rate: f64,
}

impl Processor {
    pub fn new(rate: u32) -> Self {
        // A whole note at 40 BPM needs six seconds.
        let frames = (f64::from(rate) * Param::Time.spec().max / 1000.).ceil();
        Self {
            line: DelayLine::new(frames as usize),
            rate: rate.into(),
        }
    }

    pub fn latency(_: u32) -> usize {
        0
    }

    pub fn reset(&mut self) {
        self.line.reset();
    }

    pub fn process(&mut self, input: Frame, _: Frame, controls: impl EffectValues) -> Frame {
        let ms = controls.value(Param::Time);
        let feedback = controls.value(Param::Feedback);
        let delay = (self.rate * ms / 1000.).round() as usize;
        let echo = self.line.tap(delay);
        let coeff = (feedback / 100.) as f32;
        self.line
            .push([input[0] + coeff * echo[0], input[1] + coeff * echo[1]]);
        echo
    }
}
