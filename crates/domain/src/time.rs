use serde::{Deserialize, Deserializer, Serialize};
use std::cmp::Ordering;
use std::ops::{Add, Div, Mul, Sub};
use thiserror::Error;

/// A reduced number of bars. Negative values represent edit deltas, never song positions.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize)]
pub struct Time {
    num: i64,
    den: i64,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum TimeError {
    #[error("Time needs a nonzero denominator")]
    ZeroDenominator,
    #[error("The musical time cannot be represented exactly")]
    Overflow,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Time {
    pub const ZERO: Self = Self::bars(0);
    pub const ONE: Self = Self::bars(1);

    pub const fn bars(count: i64) -> Self {
        Self { num: count, den: 1 }
    }

    /// Constructs a known-valid fraction. Use `checked` on untrusted input.
    pub fn new(num: i64, den: i64) -> Self {
        Self::checked(num, den).expect("invalid time constant")
    }

    pub fn checked(num: i64, den: i64) -> Result<Self, TimeError> {
        Self::reduce(num.into(), den.into())
    }

    // Two signed 64-bit products and their sum fit in 128 bits because denominators are positive.
    pub(crate) fn reduce(num: i128, den: i128) -> Result<Self, TimeError> {
        if den == 0 {
            return Err(TimeError::ZeroDenominator);
        }
        let magnitude = num.checked_abs().ok_or(TimeError::Overflow)?;
        let divisor = gcd(magnitude, den.abs()) * den.signum();
        Ok(Self {
            num: (num / divisor)
                .try_into()
                .map_err(|_| TimeError::Overflow)?,
            den: (den / divisor)
                .try_into()
                .map_err(|_| TimeError::Overflow)?,
        })
    }

    pub const fn num(self) -> i64 {
        self.num
    }

    pub const fn den(self) -> i64 {
        self.den
    }

    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    pub fn floor(self) -> i64 {
        self.num.div_euclid(self.den)
    }

    pub fn ceil(self) -> i64 {
        self.floor() + i64::from(self.num % self.den != 0)
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, TimeError> {
        Self::reduce(
            self.num as i128 * rhs.den as i128 + rhs.num as i128 * self.den as i128,
            self.den as i128 * rhs.den as i128,
        )
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, TimeError> {
        Self::reduce(
            self.num as i128 * rhs.den as i128 - rhs.num as i128 * self.den as i128,
            self.den as i128 * rhs.den as i128,
        )
    }

    /// Translate a musical position without rounding the offset between two origins.
    pub fn checked_rebase(self, origin: Self, destination: Self) -> Result<Self, TimeError> {
        // The intermediate offset may require a larger denominator than Time permits.
        // Reduce all three terms together before narrowing to i64.
        let mut den = i128::from(self.den);
        for next in [origin.den, destination.den].map(i128::from) {
            den = (den / gcd(den, next))
                .checked_mul(next)
                .ok_or(TimeError::Overflow)?;
        }
        let ticks = |time: Self| {
            i128::from(time.num)
                .checked_mul(den / i128::from(time.den))
                .ok_or(TimeError::Overflow)
        };
        let offset = ticks(self)?
            .checked_sub(ticks(origin)?)
            .ok_or(TimeError::Overflow)?;
        let num = offset
            .checked_add(ticks(destination)?)
            .ok_or(TimeError::Overflow)?;
        Self::reduce(num, den)
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, TimeError> {
        Self::reduce(
            self.num as i128 * rhs.num as i128,
            self.den as i128 * rhs.den as i128,
        )
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, TimeError> {
        Self::reduce(
            self.num as i128 * rhs.den as i128,
            self.den as i128 * rhs.num as i128,
        )
    }
}

impl<'de> Deserialize<'de> for Time {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Fraction {
            num: i64,
            den: i64,
        }
        let Fraction { num, den } = Fraction::deserialize(deserializer)?;
        let value = Self::checked(num, den).map_err(serde::de::Error::custom)?;
        if (value.num, value.den) != (num, den) {
            return Err(serde::de::Error::custom(
                "expected a reduced time with positive denominator",
            ));
        }
        Ok(value)
    }
}

impl Ord for Time {
    fn cmp(&self, rhs: &Self) -> Ordering {
        (self.num as i128 * rhs.den as i128).cmp(&(rhs.num as i128 * self.den as i128))
    }
}

impl PartialOrd for Time {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

macro_rules! time_op {
    ($op:ident, $method:ident, $checked:ident) => {
        impl $op for Time {
            type Output = Self;
            fn $method(self, rhs: Self) -> Self {
                self.$checked(rhs).expect("invalid musical arithmetic")
            }
        }
    };
}

time_op!(Add, add, checked_add);
time_op!(Sub, sub, checked_sub);
time_op!(Mul, mul, checked_mul);
time_op!(Div, div, checked_div);
