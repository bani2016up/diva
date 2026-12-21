use super::{Wave, field};
use diva_domain::Time;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Range {
    Full,
    Loop,
    Selection,
    Custom,
}

impl Wave {
    fn span(&self, range: Range) -> Option<(Time, Time)> {
        match range {
            Range::Full => Some(self.full),
            Range::Loop => Some(self.loop_bounds),
            Range::Selection => self.selection,
            Range::Custom => None,
        }
    }

    pub(super) fn selected(&self) -> Range {
        if let Some((start, end)) = self.span(self.range)
            && (parse(&self.fields[0].text) != Some(start)
                || parse(&self.fields[1].text) != Some(end))
        {
            return Range::Custom;
        }
        self.range
    }

    pub(super) fn select(&mut self, range: Range) {
        self.range = range;
        if let Some((start, end)) = self.span(range) {
            self.fields[0] = field(bar(start));
            self.fields[1] = field(bar(end));
        }
    }
}

// One-based bars follow the reference export dialog. Fractions preserve triplets exactly.
pub(super) fn bar(at: Time) -> String {
    let decimal = (at.as_f64() + 1.).to_string();
    if parse(&decimal) == Some(at) {
        decimal
    } else {
        format!(
            "{}/{}",
            i128::from(at.num()) + i128::from(at.den()),
            at.den()
        )
    }
}

pub(super) fn parse(text: &str) -> Option<Time> {
    let value = text.trim();
    let (one_based, den) = if let Some((num, den)) = value.split_once('/') {
        (
            num.trim().parse::<i128>().ok()?,
            den.trim().parse::<i64>().ok()?,
        )
    } else {
        let (whole, decimal) = value.split_once('.').unwrap_or((value, ""));
        if !decimal.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let den = 10i64.checked_pow(decimal.len().try_into().ok()?)?;
        let fraction = if decimal.is_empty() {
            0
        } else {
            decimal.parse::<i128>().ok()?
        };
        let num = whole
            .parse::<i128>()
            .ok()?
            .checked_mul(den.into())?
            .checked_add(fraction)?;
        (num, den)
    };
    if den <= 0 || one_based < i128::from(den) {
        return None;
    }
    Time::checked((one_based - i128::from(den)).try_into().ok()?, den).ok()
}
