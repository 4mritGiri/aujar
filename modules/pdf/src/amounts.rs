//! Numbers as people print them: `1,614,966,262`, `12,34,567.50`, `1.234,50`, `(85,000)`, `Rs. 500`, `१२,०००`.

/// Values are counted in parts of this many to one, so that sums are exact.
pub const WHOLE: i128 = 10_000;
/// More digits than any amount has.
const LONGEST: usize = 20;

/// How the numbers of a table are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Between groups of digits: a comma, or a dot where the comma is before the cents.
    group: char,
    /// Some of them have cents.
    has_cents: bool,
}

/// A number as it is written, taken apart.
struct Parts {
    before: String,
    /// Digits and what is between them.
    digits: String,
    after: String,
    is_negative: bool,
}

fn is_between(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | '\'' | '\u{2019}' | ' ' | '\u{a0}' | '\u{202f}'
    )
}

fn digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        '\u{966}'..='\u{96f}' => char::from_digit(c as u32 - 0x966, 10),
        _ => None,
    }
}

/// `None` when it is something else than one number.
fn parts(text: &str) -> Option<Parts> {
    let text = text.trim();
    let first = text.find(|c| digit(c).is_some())?;
    let (before, rest) = text.split_at(first);
    let end = rest
        .char_indices()
        .rev()
        .find(|(_, c)| digit(*c).is_some())
        .map(|(at, c)| at + c.len_utf8())?;
    let (digits, after) = rest.split_at(end);
    let has_minus = before.contains(['-', '\u{2212}', '\u{2013}'])
        || after.trim_start().starts_with(['-', '\u{2212}']);
    let opens = before.contains('(');
    let closes = after.contains(')');
    // A currency, and what is left of a line.
    let is_beside = |text: &str, letters: usize| {
        text.chars().filter(|c| c.is_alphabetic()).count() <= letters
            && !text.contains(['%', '/', ':', '=', '+'])
    };

    (digits.chars().all(|c| digit(c).is_some() || is_between(c))
        && is_beside(before, 4)
        && is_beside(after, 3))
    .then(|| Parts {
        before: before.to_owned(),
        digits: digits.to_owned(),
        after: after.to_owned(),
        // One of the two is sometimes not read.
        is_negative: has_minus || opens || closes,
    })
}

/// The digits between commas, dots and spaces.
fn groups(digits: &str) -> Vec<String> {
    let all: Vec<String> = digits
        .split(is_between)
        .filter(|group| !group.is_empty())
        .map(|group| group.chars().filter_map(digit).collect())
        .collect();

    // A comma that was not read: `21572,050`.
    let is_lost = |(at, group): (usize, &String)| match group.len() {
        6 => true,
        4 | 5 => at == 0,
        _ => false,
    };
    let is_whole = all.iter().skip(1).all(|group| matches!(group.len(), 3 | 6));

    if all.len() < 2
        || !is_whole
        || !digits.contains(',')
        || digits.contains(char::is_whitespace)
        || !all.iter().enumerate().any(is_lost)
    {
        return all;
    }

    all.iter()
        .flat_map(|group| {
            let (first, last) = group.split_at(group.len().saturating_sub(3));

            [first, last].map(str::to_owned)
        })
        .filter(|group| !group.is_empty())
        .collect()
}

/// `1,234,567` and `12,34,567`.
fn are_groups(groups: &[String]) -> bool {
    let [first, middle @ .., last] = groups else {
        return false;
    };
    let same = middle.first().map_or(3, String::len);

    (1..=3).contains(&first.len())
        && last.len() == 3
        && (same == 3 || same == 2 && first.len() < 3)
        && middle.iter().all(|group| group.len() == same)
}

/// A large number, or one with cents. Not a year, a day or a page.
pub fn is_amount(text: &str) -> bool {
    parts(text).is_some_and(|parts| {
        let groups = groups(&parts.digits);
        let all: usize = groups.iter().map(String::len).sum();

        are_groups(&groups)
            || groups.len() == 1
                && (all > 4
                    || all > if parts.before.contains('(') { 1 } else { 2 }
                        && parts.is_negative
                        && !parts.before.contains(char::is_alphabetic))
            || groups.len() > 1 && all > 2 && groups.last().is_some_and(|last| last.len() == 2)
            || groups.len() > 2 && all > 6
    })
}

/// Nothing is meant to be there.
pub fn is_nothing(text: &str) -> bool {
    text.trim()
        .chars()
        .all(|c| matches!(c, '-' | '\u{2013}' | '\u{2014}' | '.' | '_'))
}

impl Style {
    /// As most of these are written.
    pub fn of<'a>(cells: impl Iterator<Item = &'a str>) -> Self {
        let (mut commas, mut dots, mut cents_dot, mut cents_comma) = (0_usize, 0_usize, 0, 0);

        for parts in cells.filter_map(parts) {
            let between: Vec<char> = parts.digits.chars().filter(|c| is_between(*c)).collect();
            let groups = groups(&parts.digits);
            let Some((last, rest)) = between.split_last() else {
                continue;
            };

            if groups.last().is_some_and(|group| group.len() < 3) {
                cents_dot += usize::from(*last == '.');
                cents_comma += usize::from(*last == ',');
                commas += usize::from(rest.contains(&','));
                dots += usize::from(rest.contains(&'.'));
            } else {
                commas += between.iter().filter(|c| **c == ',').count();
                dots += between.iter().filter(|c| **c == '.').count();
            }
        }

        let group = if dots + 2 * cents_comma > commas + 2 * cents_dot {
            '.'
        } else {
            ','
        };

        Self {
            group,
            has_cents: if group == ',' { cents_dot } else { cents_comma } > 0,
        }
    }

    const fn cent(self) -> char {
        if self.group == ',' { '.' } else { ',' }
    }

    /// The digits before the cents in groups, and the cents.
    fn split(self, digits: &str) -> Option<(Vec<String>, String)> {
        let all = groups(digits);

        if all.iter().map(String::len).sum::<usize>() > LONGEST {
            return None;
        }

        // A comma that was read as a dot is still between two groups.
        if all.len() == 1 || are_groups(&all) && !(self.has_cents && self.ends_in_cents(digits)) {
            return Some((all, String::new()));
        }

        let (cents, whole) = all.split_last()?;
        let mut between = digits.chars().rev().filter(|c| is_between(*c));

        (cents.len() <= 4
            && between.next() == Some(self.cent())
            && between.all(|c| c != self.cent())
            && (whole.len() == 1 || are_groups(whole)))
        .then(|| (whole.to_vec(), cents.clone()))
    }

    /// `1.250` among numbers with cents, where nothing else says that it is a group.
    fn ends_in_cents(self, digits: &str) -> bool {
        let mut between = digits.chars().rev().filter(|c| is_between(*c));

        between.next() == Some(self.cent()) && between.all(|c| c == self.group)
    }

    /// How much it is, in parts of [`WHOLE`]. `None` when it is no number, or was not read well.
    pub fn read(self, text: &str) -> Option<i128> {
        let parts = parts(text)?;
        let (whole, cents) = self.split(&parts.digits)?;
        let value: i128 = format!("{}{cents:0<4}", whole.concat()).parse().ok()?;

        Some(if parts.is_negative { -value } else { value })
    }

    /// Commas and dots as they should be. No digit is changed.
    pub fn tidy(self, text: &str) -> Option<String> {
        let parts = parts(text)?;
        let (whole, cents) = self.split(&parts.digits)?;

        // Without groups the digits stay as they are, also those of Devanagari.
        if whole.len() == 1 && cents.is_empty() && !is_amount(text) {
            return None;
        }

        let local = parts
            .digits
            .chars()
            .any(|c| !c.is_ascii() && digit(c).is_some());
        let mut out = whole.join(&self.group.to_string());

        if !cents.is_empty() {
            out.push(self.cent());
            out.push_str(&cents);
        }

        if local {
            out = out
                .chars()
                .map(|c| {
                    c.to_digit(10)
                        .and_then(|digit| char::from_u32(0x966 + digit))
                        .unwrap_or(c)
                })
                .collect();
        }

        let is_word = |c: char| c.is_alphanumeric() || "$\u{20ac}\u{a3}\u{20b9}\u{a5}".contains(c);
        let before = parts.before.trim();
        let before = if before.chars().any(is_word) {
            before.trim_matches(['(', '|', '[', '_', '-', '\u{2018}', '\''])
        } else {
            ""
        };
        let after = parts.after.trim_matches(|c: char| !c.is_alphabetic());
        let is_paren = parts.before.contains('(') || parts.after.contains(')');

        if is_paren {
            out = format!("({out})");
        } else if parts.is_negative {
            out = format!("-{out}");
        }

        Some(
            [before, &out, after]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    /// Written as `like` is: its groups and its way to say less than nothing.
    pub fn write(self, value: i128, like: &str) -> String {
        let like = parts(like);
        let digits = like
            .as_ref()
            .map_or_else(Vec::new, |like| groups(&like.digits));
        let by_two = digits.len() > 2 && digits[1].len() == 2;
        let whole = (value.abs() / WHOLE).to_string();
        let mut out = String::new();

        for (index, digit) in whole.chars().enumerate() {
            let left = whole.len() - index;
            let ends = if by_two && left > 3 {
                (left - 3).is_multiple_of(2)
            } else {
                left.is_multiple_of(3)
            };

            if index > 0 && ends {
                out.push(self.group);
            }

            out.push(digit);
        }

        let cents = value.abs() % WHOLE;

        let has_cents = like
            .as_ref()
            .and_then(|like| self.split(&like.digits))
            .is_some_and(|(_, cents)| !cents.is_empty());

        if cents > 0 || has_cents {
            let cents = format!("{cents:04}");
            let cents = cents.trim_end_matches('0');

            out.push(self.cent());
            out.push_str(&format!("{cents:0<2}"));
        }

        match like {
            _ if value >= 0 => out,
            Some(like) if like.before.contains(['-', '\u{2212}', '\u{2013}']) => format!("-{out}"),
            _ => format!("({out})"),
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn style(cells: &[&str]) -> Style {
        Style::of(cells.iter().copied())
    }

    #[test]
    fn numbers_of_many_places_are_read() {
        let plain = style(&["1,250,000", "17,500", "80.50"]);
        let german = style(&["1.250.000,00", "17.500,25"]);

        for (style, text, value) in [
            (plain, "1,614,966,262", 16_149_662_620_000),
            (plain, "(85,000,000)", -850_000_000_000),
            (plain, "12,34,567.50", 12_345_675_000),
            (plain, "Rs. 500", 5_000_000),
            (plain, "-20", -200_000),
            (plain, "\u{967}\u{968},\u{966}\u{966}\u{966}", 120_000_000),
            (german, "1.234,50", 12_345_000),
            (german, "17.500", 175_000_000),
        ] {
            assert_eq!(style.read(text), Some(value), "{text}");
        }

        for text in [
            "",
            "Total",
            "12%",
            "July 16, 2025",
            "110.000.0600",
            "2081/82",
        ] {
            assert_eq!(plain.read(text), None, "{text}");
        }
    }

    #[test]
    fn a_dot_that_was_a_comma_is_put_right() {
        let plain = style(&["106,025", "100,000", "106.025", "10.000 000"]);

        assert_eq!(plain.tidy("106.025").as_deref(), Some("106,025"));
        assert_eq!(plain.tidy("10.000 000").as_deref(), Some("10,000,000"));
        assert_eq!(
            plain.tidy("1,695, 186,585 .").as_deref(),
            Some("1,695,186,585")
        );
        assert_eq!(plain.tidy("(60,000.000)").as_deref(), Some("(60,000,000)"));
        assert_eq!(plain.tidy("100,000 |").as_deref(), Some("100,000"));
        assert_eq!(plain.tidy("LOKI T."), None);
        // Or was not read at all.
        assert_eq!(plain.tidy("(21572,050)").as_deref(), Some("(21,572,050)"));
        assert_eq!(plain.tidy("(11,331587)").as_deref(), Some("(11,331,587)"));
        assert_eq!(plain.read("21572,050"), Some(215_720_500_000));
        assert!(is_amount("21572,050") && !is_amount("2081, 100"));

        // Here it is before the cents.
        let cents = style(&["1,250.50", "17.25", "1.250"]);

        assert_eq!(cents.tidy("1.250").as_deref(), Some("1.250"));
        assert_eq!(cents.read("1.250"), Some(12_500));
    }

    #[test]
    fn a_number_is_written_like_another() {
        let plain = style(&["12,34,567"]);

        assert_eq!(plain.write(12_345_670_000, "12,34,567"), "12,34,567");
        assert_eq!(plain.write(12_345_670_000, "1,234,567"), "1,234,567");
        assert_eq!(plain.write(-850_005_000, "(1,000)"), "(85,000.50)");
        assert_eq!(plain.write(-850_000_000, "-1,000"), "-85,000");
    }

    #[test]
    fn a_year_is_no_amount() {
        for text in ["2081", "15", "Ashad 32, 2082", "(July 16, 2025)", "Total"] {
            assert!(!is_amount(text), "{text}");
        }

        for text in ["6,252,500", "(80,000)", "12.50", "250000", "10.000 000"] {
            assert!(is_amount(text), "{text}");
        }
    }
}

// endregion: --- Tests
