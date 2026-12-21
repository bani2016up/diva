//! BS.1770 two-stage energy gate. Each completed block contributes its exact
//! energy. A reverse cumulative tree bounds both work and memory per callback.
use super::lufs;
const BINS: usize = 16_384;

#[derive(Clone, Copy, Default)]
struct Power {
    energy: f64,
    count: u64,
}
impl Power {
    fn add(&mut self, other: Power) {
        self.energy += other.energy;
        self.count += other.count;
    }
    fn mean(self) -> f64 {
        self.energy / self.count as f64
    }
}

#[derive(Clone, Copy, Default)]
struct Bin {
    generation: u64,
    total: Power,
}

pub(super) struct Gate {
    total: Power,
    bins: Box<[Bin]>,
    generation: u64,
}

impl Gate {
    pub fn new() -> Self {
        Self {
            total: Power::default(),
            bins: vec![Bin::default(); BINS + 1].into_boxed_slice(),
            generation: 1,
        }
    }
    // A user reset must not clear hundreds of kilobytes on the render thread.
    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.total = Power::default();
    }
    fn index(loudness: f64) -> usize {
        // Descending bins, 0.01 LU between -70 and +93.83. Store the
        // actual energy, so bin width affects only *relative* gate membership.
        BINS - (((loudness + 70.) * 100.).floor() as usize).min(BINS - 1)
    }
    pub fn add(&mut self, energy: f64) -> Option<f32> {
        let level = lufs(energy);
        if level > -70. {
            let item = Power { energy, count: 1 };
            self.total.add(item);
            let mut i = Self::index(level);
            while i <= BINS {
                let b = &mut self.bins[i];
                if b.generation != self.generation {
                    *b = Bin {
                        generation: self.generation,
                        total: Power::default(),
                    };
                }
                b.total.add(item);
                i += i.isolate_lowest_one();
            }
        }
        if self.total.count == 0 {
            return None;
        }
        let threshold = lufs(self.total.mean()) - 10.;
        let mut i = Self::index(threshold);
        let mut selected = Power::default();
        while i > 0 {
            let b = self.bins[i];
            if b.generation == self.generation {
                selected.add(b.total);
            }
            i &= i - 1;
        }
        Some(lufs(selected.mean()) as f32)
    }
}
