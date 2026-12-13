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
    pub day: u8,
    /// The day in Devanagari digits.
    pub day_np: String,
    /// Its AD day of the month (the small number under it).
    pub ad_day: u8,
    pub ad: String,
    pub weekday: u8,
    pub today: bool,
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
    /// The weekday of day 1 (0 = Sunday): blank cells before it.
    pub first_weekday: u8,
    pub weekdays: [&'static str; 7],
    pub days: Vec<GridDay>,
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
    let length = NepaliDate::days_in_month(year, month).map_err(|error| error.to_string())?;
    let today = today().ok();
    let mut days = Vec::with_capacity(usize::from(length));

    for day in 1..=length {
        let date = NepaliDate::new(year, month, day).map_err(|error| error.to_string())?;
        let (ad_year, ad_month, ad_day) = date.to_gregorian().map_err(|error| error.to_string())?;

        days.push(GridDay {
            day,
            day_np: devanagari(&day.to_string()),
            ad_day,
            ad: format!("{ad_year}-{ad_month:02}-{ad_day:02}"),
            weekday: weekday(ad_year, ad_month, ad_day),
            today: today.as_ref().is_some_and(|today| {
                (today.bs_year, today.bs_month, today.bs_day) == (year, month, day)
            }),
        });
    }

    let first = days.first().ok_or("an empty month")?;
    let last = days.last().ok_or("an empty month")?;
    let ad_span = ad_span(&first.ad, &last.ad);
    let month_index = usize::from(month - 1);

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
        first_weekday: first.weekday,
        weekdays: WEEKDAYS_SHORT_NP,
        previous: if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        },
        next: if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        },
        days,
    })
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
