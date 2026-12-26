use super::Frame;

// ITU-R BS.1770-5 Annex 2, exact integer coefficients in units of 1/8192.
// Floating-point headroom makes the fixed-point attenuation unnecessary.
const PHASES: [[i16; 4]; 12] = [
    [14, -239, -155, -68],
    [90, 240, 271, 122],
    [-161, -424, -477, -218],
    [272, 730, 832, 390],
    [-487, -1364, -1641, -838],
    [1125, 3810, 6388, 7964],
    [7964, 6388, 3810, 1125],
    [-838, -1641, -1364, -487],
    [390, 832, 730, 272],
    [-218, -477, -424, -161],
    [122, 271, 240, 90],
    [-68, -155, -239, 14],
];

#[derive(Default, Clone, Copy)]
pub(crate) struct Interpolator {
    history: [Frame; 12],
    pub peak: [f64; 2],
}
impl Interpolator {
    pub fn push(&mut self, frame: Frame) -> [f64; 2] {
        let mut peaks = [0.; 2];
        self.history.copy_within(0..11, 1);
        self.history[0] = frame;
        for (i, sample) in frame.into_iter().enumerate() {
            let mut phases = [0.; 4];
            for (s, coefficients) in self.history.iter().zip(PHASES) {
                for (y, c) in phases.iter_mut().zip(coefficients) {
                    *y += f64::from(s[i]) * f64::from(c);
                }
            }
            let value = phases.into_iter().map(f64::abs).fold(0., f64::max) / 8192.;
            peaks[i] = value.max(f64::from(sample.abs()));
            self.peak[i] = self.peak[i].max(peaks[i]);
        }
        peaks
    }
    pub fn finish(mut self) -> [f64; 2] {
        for _ in 1..self.history.len() {
            self.push([0.; 2]);
        }
        self.peak
    }
}
