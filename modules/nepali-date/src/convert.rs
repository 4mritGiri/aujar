//! What the launcher answers about Nepali dates:
//!
//! - today: `nepali date`, `bs`, `bs today`, `miti`, `aaja`, `aajako miti`, `नेपाली मिति`;
//! - BS to AD: `bs 2082-08-27`, `2082/8/27 bs`, `2082-08-27 to ad`, `२०८२-०८-२७`;
//! - AD to BS: `ad 2026-12-13`, `2026-12-13 to bs` (dates are always year first).
//!
//! A date without `bs` or `ad` is read as BS from year 2046 on (AD years that far ahead are
//! rarely asked about) and as AD before that; `bs 2040-01-01` says BS explicitly.

use crate::calendar::{DayInfo, day_info, day_info_ad, today};
use crate::names::{WEEKDAYS_EN, ascii_digits};

/// A launcher answer: Enter copies `copy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub title: String,
    pub subtitle: String,
    pub copy: String,
    /// The BS date the answer is about (`2083-08-27`), for a calendar of its month.
    pub bs: String,
}

/// Words that ask for today's BS date.
const TODAY: &[&str] = &[
    "nepali date",
    "nepali miti",
    "nepali calendar",
    "bs",
    "bs today",
    "today bs",
    "today in bs",
    "miti",
    "aaja",
    "aaja ko miti",
    "aajako miti",
    "nepal date",
    "bikram sambat",
    "नेपाली मिति",
    "आज",
    "आजको मिति",
    "मिति",
];

/// Which calendar a date was written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Calendar {
    Bs,
    Ad,
}

/// The answer to `query`, if it is about Nepali dates.
pub fn answer(query: &str) -> Option<Answer> {
    let query = ascii_digits(query.trim()).to_lowercase();
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ");

    if TODAY.contains(&query.as_str()) {
        let day = today().ok()?;

        return Some(Answer {
            title: day.text_np.clone(),
            subtitle: format!(
                "{} \u{b7} {} AD \u{b7} FY {}",
                day.text_en, day.ad_text, day.fiscal_year
            ),
            copy: day.bs.clone(),
            bs: day.bs,
        });
    }

    let (calendar, date) = marked_date(&query)?;

    match calendar {
        Calendar::Bs => {
            let day = day_info(date.0, date.1, date.2).ok()?;

            Some(Answer {
                title: format!(
                    "{} AD, {}",
                    day.ad_text,
                    WEEKDAYS_EN[usize::from(day.weekday)]
                ),
                subtitle: format!("{} BS \u{b7} {}", day.bs, day.text_np),
                copy: day.ad,
                bs: day.bs,
            })
        }
        Calendar::Ad => {
            let day: DayInfo = day_info_ad(date.0, date.1, date.2).ok()?;

            Some(Answer {
                title: day.text_np.clone(),
                subtitle: format!("{} BS \u{b7} {} AD", day.text_en, day.ad_text),
                copy: day.bs.clone(),
                bs: day.bs,
            })
        }
    }
}

/// A date in the query with the calendar it is in, from a `bs` / `ad` marker or its year.
fn marked_date(query: &str) -> Option<(Calendar, (i32, u8, u8))> {
    let mut marker = None;
    let mut rest = query;

    for (words, calendar, prefix) in [
        ("bs ", Calendar::Bs, true),
        ("ad ", Calendar::Ad, true),
        (" to ad", Calendar::Bs, false),
        (" in ad", Calendar::Bs, false),
        (" to bs", Calendar::Ad, false),
        (" in bs", Calendar::Ad, false),
        (" bs", Calendar::Bs, false),
        (" ad", Calendar::Ad, false),
    ] {
        let stripped = if prefix {
            rest.strip_prefix(words)
        } else {
            rest.strip_suffix(words)
        };

        if let Some(stripped) = stripped {
            marker = Some(calendar);
            rest = stripped.trim();
            break;
        }
    }

    let date = parse_date(rest)?;
    let calendar = marker.unwrap_or(if date.0 >= 2046 {
        Calendar::Bs
    } else {
        Calendar::Ad
    });

    Some((calendar, date))
}

/// `2082-08-27`, `2082/8/27` or `2082.08.27`: year first.
fn parse_date(text: &str) -> Option<(i32, u8, u8)> {
    let parts: Vec<&str> = text.split(['-', '/', '.']).collect();

    let [year, month, day] = parts.as_slice() else {
        return None;
    };

    if year.len() != 4 || month.is_empty() || month.len() > 2 || day.is_empty() || day.len() > 2 {
        return None;
    }

    let year: i32 = year.parse().ok()?;
    let month: u8 = month.parse().ok()?;
    let day: u8 = day.parse().ok()?;

    ((1..=12).contains(&month) && (1..=32).contains(&day)).then_some((year, month, day))
}

// region:    --- Tests

#[cfg(test)]
#[path = "convert_tests.rs"]
mod tests;

// endregion: --- Tests
