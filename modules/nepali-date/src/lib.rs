//! Nepali (Bikram Sambat) dates for Aujar, from the `npdatetime` library.
//!
//! - [`today`]: the BS date of this computer's local day (not UTC's: between midnight and
//!   5:45 in Nepal, UTC is still on yesterday);
//! - [`month`]: a month laid out for a calendar, with each day's AD date;
//! - [`answer`]: the launcher's conversions (`bs 2082-08-27`, `ad 2026-12-13`, `nepali date`);
//! - [`names`]: month and weekday names, and Devanagari digits;
//! - [`patro`]: festivals, holidays and tithis from Hamro Patro, kept for a week.

// region:    --- Modules

mod calendar;
mod civil;
mod convert;
pub mod names;
pub mod patro;

pub use calendar::{DayInfo, GridDay, MonthView, day_info, day_info_ad, month, today};
pub use civil::{local_today, weekday};
pub use convert::{Answer, answer};

// endregion: --- Modules
