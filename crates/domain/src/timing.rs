//! Musical durations are fractions of a whole note, independent of bars and meter.
use crate::{Controls, Error, Meter, Param, Time};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Persist the fraction itself. Menu order and display aliases can change independently.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "[u8; 2]")]
pub struct Division(u8, u8);

impl Division {
    /// Ordered by increasing period, including dotted and triplet durations.
    pub const ALL: &'static [Self] = &[
        Self(1, 128),
        Self(1, 96),
        Self(1, 64),
        Self(1, 48),
        Self(3, 128),
        Self(1, 32),
        Self(1, 24),
        Self(3, 64),
        Self(1, 16),
        Self(1, 12),
        Self(3, 32),
        Self(1, 8),
        Self(1, 6),
        Self(3, 16),
        Self(1, 4),
        Self(1, 3),
        Self(3, 8),
        Self(1, 2),
        Self(2, 3),
        Self(3, 4),
        Self(1, 1),
    ];

    pub fn parts(self) -> (u8, u8) {
        (self.0, self.1)
    }

    /// Move a pattern boundary by a percentage of the distance to the nearest
    /// grid line. Restart at each downbeat and resolve ties towards the later line.
    pub fn quantize(self, at: Time, meter: Meter, percent: u8) -> Result<Time, Error> {
        if at < Time::ZERO || percent > 100 {
            return Err(Error::Invalid(
                "Use a nonnegative position and 0–100% strength",
            ));
        }
        if meter.beats == 0 || !matches!(meter.denominator, 4 | 8) {
            return Err(Error::Invalid(
                "Use a positive meter in quarters or eighths",
            ));
        }
        // Express both the step and bar in whole ticks. In 7/8, for example,
        // the last eighth-note triplet ends at the bar line after half a step.
        let step = i128::from(self.0) * i128::from(meter.denominator);
        let bar = i128::from(self.1) * i128::from(meter.beats);
        let den = i128::from(at.den());
        let local = i128::from(at.num() % at.den()) * bar;
        let left = local / (den * step) * step;
        let right = (left + step).min(bar);
        let nearest = if 2 * local < den * (left + right) {
            left
        } else {
            right
        };

        // The intermediate delta may not fit in Time. Combine before reducing.
        // Products are bounded by i64::MAX × 255 × 128 × 100.
        let amount = i128::from(percent);
        let num = i128::from(at.num()) * bar * 100 + (nearest * den - local) * amount;
        Ok(Time::reduce(num, den * bar * 100)?)
    }

    /// The scalar representation used by the shared automation editor.
    pub fn fraction(self) -> f64 {
        f64::from(self.0) / f64::from(self.1)
    }

    pub fn from_fraction(value: f64) -> Option<Self> {
        Self::ALL.iter().copied().find(|d| d.fraction() == value)
    }

    pub fn seconds(self, bpm: f64) -> f64 {
        240. * f64::from(self.0) / (bpm * f64::from(self.1))
    }

    /// Keep a frozen delay on the same side of a half-frame boundary as the
    /// exact musical clock, without changing how old Free milliseconds render.
    fn milliseconds(self, bpm: f64) -> f64 {
        // Each registered division makes this factor exactly representable.
        let factor = 480. * f64::from(self.0) / f64::from(self.1);
        let ms = 500. * factor / bpm;

        // A tie requires factor / bpm ≈ odd / rate. At supported rates any
        // such ratio within floating-point error is a continued-fraction
        // convergent. Visit just its possible denominators with Euclid's
        // algorithm, independent of the current device or export rate.
        let (mut a, mut b) = (bpm, factor % bpm);
        let (mut previous, mut rate) = (0., 1.);
        while rate <= 384_000. {
            let odd = (ms * rate / 500.).round();
            let boundary = 500. * odd;
            let error = ms.mul_add(rate, -boundary);
            if odd % 2. == 1. && error.abs() <= f64::EPSILON * boundary {
                // A fused subtraction retains the exact sign. On the lower
                // side leave room for rounding in the Free tap multiplication.
                if bpm.mul_add(odd, -factor * rate) > 0. {
                    return ms.next_down().next_down();
                }
                return if error < 0. { ms.next_up() } else { ms };
            }
            if b == 0. {
                break;
            }
            let remainder = a % b;
            let quotient = ((a - remainder) / b).round();
            (previous, rate) = (rate, previous + quotient * rate);
            (a, b) = (b, remainder);
        }
        ms
    }
}

impl TryFrom<[u8; 2]> for Division {
    type Error = &'static str;

    fn try_from([num, den]: [u8; 2]) -> Result<Self, Self::Error> {
        let d = Self(num, den);
        Self::ALL
            .contains(&d)
            .then_some(d)
            .ok_or("Unsupported note division")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingUnit {
    Milliseconds,
    Seconds,
    /// Repetition rate only. Pitch and filter frequencies have no timing specification.
    Hertz,
}

impl TimingUnit {
    /// One cycle per period for a rate. Free values are already in processor units.
    pub fn resolve(self, division: Option<Division>, free: f64, bpm: f64) -> f64 {
        let Some(division) = division else {
            return free;
        };
        match self {
            Self::Milliseconds => division.milliseconds(bpm),
            Self::Seconds => division.seconds(bpm),
            Self::Hertz => division.seconds(bpm).recip(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingSpec {
    pub unit: TimingUnit,
    pub default: Division,
}

pub(crate) fn default_sync(controls: &Controls) -> BTreeMap<Param, Division> {
    controls
        .keys()
        .filter_map(|&key| Some((key, key.timing()?.default)))
        .collect()
}

impl Param {
    /// Opt in by musical role. Both the editor and score compiler use this registry.
    pub const fn timing(self) -> Option<TimingSpec> {
        use TimingUnit::*;
        let (unit, default) = match self {
            Self::ArpRate => (Milliseconds, Division(1, 8)),
            Self::ArpDecay => (Milliseconds, Division(1, 2)),
            Self::Attack => (Milliseconds, Division(1, 48)),
            Self::Release => (Milliseconds, Division(1, 3)),
            Self::CompressorAttack => (Milliseconds, Division(1, 128)),
            Self::CompressorRelease => (Milliseconds, Division(1, 24)),
            Self::GateAttack | Self::DrumGateAttack => (Milliseconds, Division(1, 128)),
            Self::GateHold | Self::DrumGateHold => (Milliseconds, Division(1, 64)),
            Self::GateRelease | Self::DrumGateRelease => (Milliseconds, Division(1, 24)),
            Self::LimiterRelease => (Milliseconds, Division(1, 16)),
            Self::VocoderAttack => (Milliseconds, Division(1, 128)),
            Self::VocoderRelease => (Milliseconds, Division(1, 32)),
            // A dotted 1/32 is closest to the Free 100 ms at 124 BPM.
            Self::AmpDecay => (Milliseconds, Division(3, 64)),
            // A quarter-note triplet stays near the original 324 ms and
            // fits the 380 ms stopped audition at the initial 124 BPM.
            p if p.is_delay_time() => (Milliseconds, Division(1, 6)),
            p if p.is_delay_mod_rate() => (Hertz, Division(1, 2)),
            Self::ConvolutionPreDelay => (Milliseconds, Division(1, 128)),
            Self::TremoloRate | Self::AutoPanRate => (Hertz, Division(1, 4)),
            Self::MultibandLowAttack | Self::MultibandMidAttack | Self::MultibandHighAttack => {
                (Milliseconds, Division(1, 128))
            }
            Self::MultibandLowRelease | Self::MultibandMidRelease | Self::MultibandHighRelease => {
                (Milliseconds, Division(1, 16))
            }
            Self::FlangerBaseDelay | Self::ThroughZeroFlangerBaseDelay => {
                (Milliseconds, Division(1, 128))
            }
            Self::FlangerRate | Self::ThroughZeroFlangerRate => (Hertz, Division(1, 1)),
            Self::PhaserRate => (Hertz, Division(1, 1)),
            Self::Decay => (Seconds, Division(3, 4)),
            Self::LfoRate => (Hertz, Division(1, 4)),
            Self::ClassicChorusRate | Self::EnsembleChorusRate => (Hertz, Division(1, 1)),
            Self::CrusherRate => (Hertz, Division(1, 128)),
            Self::RoomDecay => (Seconds, Division(1, 4)),
            Self::HallDecay => (Seconds, Division(1, 2)),
            Self::PlateDecay => (Seconds, Division(3, 4)),
            Self::ModulatedDecay => (Seconds, Division(1, 1)),
            Self::RoomPreDelay => (Milliseconds, Division(1, 128)),
            Self::HallPreDelay => (Milliseconds, Division(1, 96)),
            Self::PlatePreDelay => (Milliseconds, Division(1, 64)),
            Self::ModulatedPreDelay => (Milliseconds, Division(1, 48)),
            Self::RoomModRate | Self::HallModRate | Self::PlateModRate | Self::ModulatedModRate => {
                (Hertz, Division(1, 1))
            }
            Self::FollowerAttack => (Milliseconds, Division(1, 128)),
            Self::FollowerRelease => (Milliseconds, Division(1, 16)),
            _ => return None,
        };
        Some(TimingSpec { unit, default })
    }

    /// A short delay exposes only divisions valid at every project tempo.
    pub fn sync_divisions(self) -> &'static [Division] {
        match self {
            Self::FlangerBaseDelay | Self::ThroughZeroFlangerBaseDelay => {
                &[Division(1, 128), Division(1, 96), Division(1, 64)]
            }
            _ if self.timing().is_some() => Division::ALL,
            _ => &[],
        }
    }

    pub fn sync_division(self, value: f64) -> Option<Division> {
        self.sync_divisions()
            .iter()
            .copied()
            .find(|d| d.fraction() == value)
    }

    /// Resolve a stored base, automation point or override at project tempo.
    pub fn physical(self, raw: f64, synced: bool, bpm: f64) -> Option<f64> {
        if !synced {
            return Some(raw);
        }
        let division = self.sync_division(raw)?;
        Some(self.timing()?.unit.resolve(Some(division), raw, bpm))
    }
}
