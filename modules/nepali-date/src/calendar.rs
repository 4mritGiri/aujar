//! A BS day in words, and a BS month laid out for a calendar.

use crate::civil::{local_today, weekday};
use crate::names::{
    MONTHS_AD, MONTHS_EN, MONTHS_NP, WEEKDAYS_EN, WEEKDAYS_NP, WEEKDAYS_SHORT_NP, devanagari,
};
use npdatetime::NepaliDate;
use serde::Serialize;

/// One day, in BS and AD, with the ways it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayInfo {
    /// `2082-08-27`.
    pub bs: String,
    /// `2026-12-13`.
    pub ad: String,
    pub bs_year: i32,
    pub bs_month: u8,
    pub bs_day: u8,
    /// 0 = Sunday.
    pub weekday: u8,
    /// `२७ मंसिर २०८२, शनिबार`.
    pub text_np: String,
    /// `27 Mangsir 2082, Saturday`.
    pub text_en: String,
    /// `13 December 2026`.
    pub ad_text: String,
    /// `२७ मंसिर`: short enough for the top bar.
    pub short_np: String,
    /// `27 Mangsir`.
    pub short_en: String,
    /// Nepal's fiscal year (from Shrawan 1): `2082/83`.
    pub fiscal_year: String,
}

/// A day of a month grid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GridDay {
    /// Its BS date: `2083-08-27`.
    pub bs: String,
    pub day: u8,
    /// The day in Devanagari digits.
    pub day_np: String,
    /// Its AD day of the month (the small number under it).
    pub ad_day: u8,
    pub ad: String,
    pub weekday: u8,
    pub today: bool,
    /// False for the days of the months before and after, which fill the first and last weeks.
    pub in_month: bool,
    /// From Hamro Patro, once [`crate::patro::apply`]d: the tithi, the festivals and whether
    /// it is a public holiday.
    pub tithi: Option<String>,
    pub events: Vec<String>,
    pub holiday: bool,
    pub weekend: bool,
    /// Your events and notes on it, once [`crate::notes::apply`]d.
    pub notes: Vec<crate::notes::Note>,
}

/// A BS month for a calendar: its name, the weekday it starts on, and its days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MonthView {
    pub year: i32,
    pub month: u8,
    /// `मंसिर २०८२`.
    pub title_np: String,
    /// `Mangsir 2082`.
    pub title_en: String,
    /// The AD months it spans: `November – December 2026`.
    pub ad_span: String,
    /// The same, short: `Nov/Dec 2026`, or `Dec 2026/Jan 2027`.
    pub ad_short: String,
    /// The weekday of day 1 (0 = Sunday): blank cells before it.
    pub first_weekday: u8,
    /// `आइत` .. `शनि`.
    pub weekdays: [&'static str; 7],
    /// `आइतबार` .. `शनिबार`.
    pub weekdays_long: [&'static str; 7],
    pub days: Vec<GridDay>,
    /// The month in whole weeks (Sunday first): its days, with the end of the month before and
    /// the start of the month after around them. `None` only past the end of the BS tables.
    pub cells: Vec<Option<GridDay>>,
    /// Whether Hamro Patro's festivals were put on the days.
    pub festivals: bool,
    /// Whether a day's cell shows its first festival (they are listed under the month anyway).
    pub cell_events: bool,
    /// The months around it, for the arrows: `[year, month]`.
    pub previous: (i32, u8),
    pub next: (i32, u8),
}

/// Today on this computer, in BS.
pub fn today() -> Result<DayInfo, String> {
    let (year, month, day) = local_today();

    day_info_ad(year, month, day)
}

/// A BS date in words.
pub fn day_info(year: i32, month: u8, day: u8) -> Result<DayInfo, String> {
    let date = NepaliDate::new(year, month, day).map_err(|error| error.to_string())?;

    describe(date)
}

/// An AD date in words, with its BS date.
pub fn day_info_ad(year: i32, month: u8, day: u8) -> Result<DayInfo, String> {
    // `from_gregorian` rolls an impossible day over (30 February becomes 2 March).
    if !(1..=12).contains(&month)
        || day == 0
        || day > npdatetime::core::date::gregorian_days_in_month(year, month)
    {
        return Err(format!("{year}-{month:02}-{day:02} is not a date"));
    }

    let date = NepaliDate::from_gregorian(year, month, day).map_err(|error| error.to_string())?;

    describe(date)
}

fn describe(date: NepaliDate) -> Result<DayInfo, String> {
    let (ad_year, ad_month, ad_day) = date.to_gregorian().map_err(|error| error.to_string())?;
    let weekday = weekday(ad_year, ad_month, ad_day);
    let month_index = usize::from(date.month - 1);
    let short_np = devanagari(&format!("{} {}", date.day, MONTHS_NP[month_index]));
    let short_en = format!("{} {}", date.day, MONTHS_EN[month_index]);

    Ok(DayInfo {
        bs: format!("{}-{:02}-{:02}", date.year, date.month, date.day),
        ad: format!("{ad_year}-{ad_month:02}-{ad_day:02}"),
        bs_year: date.year,
        bs_month: date.month,
        bs_day: date.day,
        weekday,
        text_np: format!(
            "{short_np} {}, {}",
            devanagari(&date.year.to_string()),
            WEEKDAYS_NP[usize::from(weekday)]
        ),
        text_en: format!(
            "{short_en} {}, {}",
            date.year,
            WEEKDAYS_EN[usize::from(weekday)]
        ),
        ad_text: format!(
            "{ad_day} {} {ad_year}",
            MONTHS_AD[usize::from(ad_month - 1)]
        ),
        short_np,
        short_en,
        fiscal_year: date.fiscal_year(),
    })
}

/// The BS month `year`-`month` laid out for a calendar.
pub fn month(year: i32, month: u8) -> Result<MonthView, String> {
    let today = today()
        .ok()
        .map(|today| (today.bs_year, today.bs_month, today.bs_day));
    let days = month_days(year, month, today, true)?;
    let previous = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    let next = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };

    let first = days.first().ok_or("an empty month")?;
    let last = days.last().ok_or("an empty month")?;
    let ad_span = ad_span(&first.ad, &last.ad);
    let ad_short = ad_short(&first.ad, &last.ad);
    let first_weekday = first.weekday;
    let month_index = usize::from(month - 1);

    // The first week starts with the last days of the month before, the last week ends with
    // the first days of the month after.
    let lead = usize::from(first_weekday % 7);
    let mut cells: Vec<Option<GridDay>> = match month_days(previous.0, previous.1, today, false) {
        Ok(before) => before[before.len().saturating_sub(lead)..]
            .iter()
            .cloned()
            .map(Some)
            .collect(),
        Err(_) => Vec::new(),
    };

    cells.resize(lead, None);
    cells.extend(days.iter().cloned().map(Some));

    let tail = (7 - cells.len() % 7) % 7;
    let after = month_days(next.0, next.1, today, false).unwrap_or_default();

    cells.extend((0..tail).map(|index| after.get(index).cloned()));

    Ok(MonthView {
        year,
        month,
        title_np: format!(
            "{} {}",
            MONTHS_NP[month_index],
            devanagari(&year.to_string())
        ),
        title_en: format!("{} {year}", MONTHS_EN[month_index]),
        ad_span,
        ad_short,
        first_weekday,
        weekdays: WEEKDAYS_SHORT_NP,
        weekdays_long: WEEKDAYS_NP,
        previous,
        next,
        days,
        cells,
        festivals: false,
        cell_events: true,
    })
}

/// The number of days in the AD `month` of `year` (0 for a month that does not exist).
pub fn ad_month_length(year: i32, month: u8) -> u8 {
    if (1..=12).contains(&month) {
        npdatetime::core::date::gregorian_days_in_month(year, month)
    } else {
        0
    }
}

/// The number of days in each month of the BS `year`, Baisakh first.
pub fn month_lengths(year: i32) -> Result<Vec<u8>, String> {
    (1..=12)
        .map(|month| NepaliDate::days_in_month(year, month).map_err(|error| error.to_string()))
        .collect()
}

/// Every day of a BS month, as grid days.
fn month_days(
    year: i32,
    month: u8,
    today: Option<(i32, u8, u8)>,
    in_month: bool,
) -> Result<Vec<GridDay>, String> {
    let length = NepaliDate::days_in_month(year, month).map_err(|error| error.to_string())?;
    let mut days = Vec::with_capacity(usize::from(length));

    for day in 1..=length {
        let date = NepaliDate::new(year, month, day).map_err(|error| error.to_string())?;
        let (ad_year, ad_month, ad_day) = date.to_gregorian().map_err(|error| error.to_string())?;

        days.push(GridDay {
            bs: format!("{year}-{month:02}-{day:02}"),
            day,
            day_np: devanagari(&day.to_string()),
            ad_day,
            ad: format!("{ad_year}-{ad_month:02}-{ad_day:02}"),
            weekday: weekday(ad_year, ad_month, ad_day),
            today: today == Some((year, month, day)),
            in_month,
            tithi: None,
            events: Vec::new(),
            holiday: false,
            weekend: false,
            notes: Vec::new(),
        });
    }

    Ok(days)
}

/// `Nov/Dec 2026`, or `Dec 2026/Jan 2027`, from two ISO dates.
fn ad_short(first: &str, last: &str) -> String {
    let parts = |iso: &str| -> (String, String) {
        let mut pieces = iso.split('-');
        let year = pieces.next().unwrap_or_default().to_owned();
        let month = pieces
            .next()
            .and_then(|month| month.parse::<usize>().ok())
            .and_then(|month| MONTHS_AD.get(month.wrapping_sub(1)))
            .map(|name| name.chars().take(3).collect())
            .unwrap_or_default();

        (year, month)
    };

    let (first_year, first_month) = parts(first);
    let (last_year, last_month) = parts(last);

    if first_year == last_year {
        format!("{first_month}/{last_month} {last_year}")
    } else {
        format!("{first_month} {first_year}/{last_month} {last_year}")
    }
}

/// `November – December 2026`, or `December 2026 – January 2027`, from two ISO dates.
fn ad_span(first: &str, last: &str) -> String {
    let parts = |iso: &str| -> (String, String) {
        let mut pieces = iso.split('-');
        let year = pieces.next().unwrap_or_default().to_owned();
        let month = pieces
            .next()
            .and_then(|month| month.parse::<usize>().ok())
            .and_then(|month| MONTHS_AD.get(month.wrapping_sub(1)))
            .copied()
            .unwrap_or_default()
            .to_owned();

        (year, month)
    };

    let (first_year, first_month) = parts(first);
    let (last_year, last_month) = parts(last);

    if first_year == last_year {
        format!("{first_month} \u{2013} {last_month} {last_year}")
    } else {
        format!("{first_month} {first_year} \u{2013} {last_month} {last_year}")
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "calendar_tests.rs"]
mod tests;

// endregion: --- Tests
