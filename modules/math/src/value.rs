//! What a sum comes to, how it is written, and what can be wrong with it.

use crate::units::{self, Category, Unit};
use std::fmt;

/// How answers are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The most decimals.
    pub places: u8,
    /// `12,50,000` instead of `1,250,000`.
    pub lakh: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            places: 2,
            lakh: false,
        }
    }
}

/// Something to tell. A sum that is not finished is no trouble: it has no answer yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    ByZero,
    /// These two do not go together.
    Units(String, String),
    /// `sqrt(-1)`, `log(0)`.
    NoNumber,
    TooLarge,
    /// A cell that needs itself.
    Circle,
    /// A cell with words in it.
    Words(String),
    NoCell(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ByZero => write!(f, "Nothing can be divided by zero"),
            Self::Units(a, b) => write!(f, "{a} and {b} do not go together"),
            Self::NoNumber => write!(f, "This has no answer among the real numbers"),
            Self::TooLarge => write!(f, "The answer is too large"),
            Self::Circle => write!(f, "This cell needs its own answer"),
            Self::Words(cell) => write!(f, "{cell} is not a number"),
            Self::NoCell(cell) => write!(f, "There is no cell {cell}"),
        }
    }
}

/// What a number is of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    /// `13%` is 13 of these.
    Percent,
    Unit(&'static Unit),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Value {
    pub number: f64,
    pub kind: Kind,
}

type Worked = Result<Value, Trouble>;

impl Value {
    pub const fn plain(number: f64) -> Self {
        Self {
            number,
            kind: Kind::Plain,
        }
    }

    pub const fn percent(number: f64) -> Self {
        Self {
            number,
            kind: Kind::Percent,
        }
    }

    pub const fn of(number: f64, unit: &'static Unit) -> Self {
        Self {
            number,
            kind: Kind::Unit(unit),
        }
    }

    fn with(self, number: f64) -> Self {
        Self { number, ..self }
    }

    fn name(self) -> String {
        match self.kind {
            Kind::Plain => "a plain number".to_owned(),
            Kind::Percent => "a percentage".to_owned(),
            Kind::Unit(unit) => unit.symbol.to_owned(),
        }
    }

    fn apart<T>(self, other: Self) -> Result<T, Trouble> {
        Err(Trouble::Units(self.name(), other.name()))
    }

    /// The number, with a percentage as a part of one; not of something with a unit.
    pub fn bare(self) -> Result<f64, Trouble> {
        match self.kind {
            Kind::Plain => Ok(self.number),
            Kind::Percent => Ok(self.number / 100.),
            Kind::Unit(_) => self.apart(Self::plain(0.)),
        }
    }

    pub fn converted(self, to: &'static Unit) -> Worked {
        match self.kind {
            // `5 in cm` says what the 5 is.
            Kind::Plain => Ok(Self::of(self.number, to)),
            Kind::Percent => self.apart(Self::of(0., to)),
            Kind::Unit(unit) => match units::convert(self.number, unit, to) {
                Some(number) => Ok(Self::of(number, to)),
                None => self.apart(Self::of(0., to)),
            },
        }
    }

    /// `other` in what `self` is in.
    pub(crate) fn alike(self, other: Self) -> Result<f64, Trouble> {
        match (self.kind, other.kind) {
            (Kind::Unit(unit), Kind::Unit(_)) => match other.converted(unit) {
                Ok(value) => Ok(value.number),
                Err(_) => self.apart(other),
            },
            (a, b) if a == b => Ok(other.number),
            _ => self.apart(other),
        }
    }

    pub fn plus(self, other: Self, minus: bool) -> Worked {
        let sign = if minus { -1. } else { 1. };

        // `1200 + 13%` is 13% more.
        if other.kind == Kind::Percent && self.kind != Kind::Percent {
            return Ok(self.with(self.number * (1. + sign * other.number / 100.)));
        }

        Ok(self.with(self.number + sign * self.alike(other)?))
    }

    pub fn times(self, other: Self) -> Worked {
        match (self.kind, other.kind) {
            (Kind::Unit(_), Kind::Unit(_)) => self.apart(other),
            (Kind::Unit(_), _) => Ok(self.with(self.number * other.bare()?)),
            (_, Kind::Unit(_)) => Ok(other.with(other.number * self.bare()?)),
            (Kind::Percent, Kind::Percent) => Ok(Self::percent(self.number * other.number / 100.)),
            _ => Ok(Self::plain(self.bare()? * other.bare()?)),
        }
    }

    pub fn over(self, other: Self) -> Worked {
        if other.number == 0. {
            return Err(Trouble::ByZero);
        }

        match (self.kind, other.kind) {
            (Kind::Unit(a), Kind::Unit(b)) => {
                if a.category == b.category {
                    return Ok(Self::plain(self.number / self.alike(other)?));
                }

                // Kilometres in an hour are a speed.
                let speed = match a.symbol {
                    "km" => "km/h",
                    "mi" => "mph",
                    _ => "m/s",
                };

                match units::find(speed) {
                    Some(unit)
                        if (a.category, b.category) == (Category::Length, Category::Time) =>
                    {
                        let meters = self.number * a.factor / (other.number * b.factor);

                        Ok(Self::of(meters / unit.factor, unit))
                    }
                    _ => self.apart(other),
                }
            }
            (Kind::Unit(_), _) => Ok(self.with(self.number / other.bare()?)),
            (Kind::Percent, Kind::Plain) => Ok(self.with(self.number / other.number)),
            _ => Ok(Self::plain(self.bare()? / other.bare()?)),
        }
    }

    pub fn power(self, other: Self) -> Worked {
        if let Kind::Unit(_) = self.kind {
            return self.apart(other);
        }

        let (base, power) = (self.bare()?, other.bare()?);

        if base == 0. && power < 0. {
            return Err(Trouble::ByZero);
        }

        Ok(Self::plain(base.powf(power)))
    }

    /// Itself, when it is a number at all.
    pub fn checked(self) -> Worked {
        if self.number.is_nan() {
            Err(Trouble::NoNumber)
        } else if self.number.is_infinite() {
            Err(Trouble::TooLarge)
        } else {
            Ok(self)
        }
    }

    pub fn written(self, options: Options) -> String {
        let number = grouped(self.number, options);

        match self.kind {
            Kind::Plain => number,
            Kind::Percent => format!("{number}%"),
            Kind::Unit(unit) => format!("{number} {}", unit.symbol),
        }
    }
}

/// `1234567.891` as `1,234,567.89`.
pub fn grouped(number: f64, options: Options) -> String {
    let size = number.abs();

    if size >= 1e15 {
        return format!("{number:.4e}").replace(".0000e", "e");
    }

    let places = usize::from(options.places.min(10));
    // A half goes up, also when it is stored a little short of one.
    let by = 10_f64.powi(places as i32);
    let scaled = size * by * (1. + 1e-14);
    let near = if scaled < 1e15 {
        scaled.round() / by
    } else {
        size
    };
    let mut text = format!("{near:.places$}");

    // A small number is not nothing.
    if size > 0. && !text.contains(|c: char| ('1'..='9').contains(&c)) {
        if size < 1e-9 {
            return format!("{number:.2e}");
        }

        let places = (-size.log10().floor()) as usize + 2;

        text = format!("{size:.places$}");
    }

    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let part = part.trim_end_matches('0');
    let mut out = String::new();

    if number < 0. && text.contains(|c: char| ('1'..='9').contains(&c)) {
        out.push('-');
    }

    for (at, digit) in whole.chars().enumerate() {
        let left = whole.len() - at;
        let parts = if options.lakh && left > 3 {
            (left - 3) % 2 == 0
        } else {
            left % 3 == 0
        };

        if at > 0 && parts {
            out.push(',');
        }

        out.push(digit);
    }

    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(number: f64, places: u8, lakh: bool) -> String {
        grouped(number, Options { places, lakh })
    }

    #[test]
    fn numbers_are_grouped_and_rounded() {
        assert_eq!(shown(1_234_567.891, 2, false), "1,234,567.89");
        assert_eq!(shown(1_250_000., 2, true), "12,50,000");
        assert_eq!(shown(123_456_789., 0, true), "12,34,56,789");
        assert_eq!(shown(1000., 2, true), "1,000");
        assert_eq!(shown(999., 2, false), "999");
        assert_eq!(shown(0.1 + 0.2, 2, false), "0.3");
        assert_eq!(shown(-1500.5, 2, false), "-1,500.5");
        assert_eq!(shown(2.5, 0, false), "3");
        assert_eq!(shown(1.005, 2, false), "1.01");
    }

    #[test]
    fn small_and_large_numbers_are_not_lost() {
        assert_eq!(shown(0.00012, 2, false), "0.00012");
        assert_eq!(shown(-0., 2, false), "0");
        assert_eq!(shown(2e18, 2, false), "2e18");
    }
}

// endregion: --- Tests
