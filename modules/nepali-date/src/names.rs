//! Names of months and weekdays, and Devanagari digits.

pub use npdatetime::core::date::NEPALI_MONTHS as MONTHS_EN;
pub use npdatetime::core::date::NEPALI_MONTHS_UNICODE as MONTHS_NP;

/// Sunday first, as in Nepal's calendars.
pub const WEEKDAYS_NP: [&str; 7] = [
    "आइतबार",
    "सोमबार",
    "मंगलबार",
    "बुधबार",
    "बिहीबार",
    "शुक्रबार",
    "शनिबार",
];

pub const WEEKDAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// The short weekday heads of a calendar grid.
pub const WEEKDAYS_SHORT_NP: [&str; 7] = ["आइत", "सोम", "मंगल", "बुध", "बिही", "शुक्र", "शनि"];

pub const MONTHS_AD: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `2082` → `२०८२`; anything that is not an ASCII digit stays.
pub fn devanagari(text: &str) -> String {
    text.chars()
        .map(|c| match c.to_digit(10) {
            Some(digit) if c.is_ascii_digit() => char::from_u32(0x0966 + digit).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// `२०८२-०८-२७` → `2082-08-27`; anything that is not a Devanagari digit stays.
pub fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|c| match u32::from(c) {
            code @ 0x0966..=0x096f => char::from_digit(code - 0x0966, 10).unwrap_or(c),
            _ => c,
        })
        .collect()
}
