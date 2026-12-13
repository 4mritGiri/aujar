//! Nepali (Bikram Sambat) dates for Aujar, from the `npdatetime` library.
//!
//! - [`today`]: the BS date of this computer's local day (not UTC's: between midnight and
//!   5:45 in Nepal, UTC is still on yesterday);
//! - [`month`]: a month laid out for a calendar, with each day's AD date;
//! - [`answer`]: the launcher's conversions (`bs 2082-08-27`, `ad 2026-12-13`, `nepali date`);
//! - [`names`]: month and weekday names, and Devanagari digits;
//! - [`notes`]: your events and notes on the days, kept on this computer;
//! - [`patro`]: festivals, holidays and tithis from Hamro Patro, kept for a week.

// region:    --- Modules

mod calendar;
mod civil;
mod convert;
mod display;
pub mod names;
pub mod notes;
pub mod patro;

pub use calendar::{
    DayInfo, GridDay, MonthView, ad_month_length, day_info, day_info_ad, month, month_lengths,
    today,
};
pub use civil::{local_today, weekday};
pub use convert::{Answer, answer};
pub use display::{Show, month_shown};

// endregion: --- Modules
