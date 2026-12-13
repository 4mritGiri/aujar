//! Gregorian (AD) days: the local date today, and the weekday of a date.

/// Days from 1970-01-01 to an AD date (proleptic Gregorian; Howard Hinnant's algorithm).
pub fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era * 146_097 + day_of_era - 719_468
}

/// 0 = Sunday ... 6 = Saturday.
pub fn weekday(year: i32, month: u8, day: u8) -> u8 {
    // 1970-01-01 was a Thursday.
    (days_from_civil(year, month, day) + 4).rem_euclid(7) as u8
}

/// This computer's local date (AD).
#[cfg(unix)]
#[allow(unsafe_code)]
pub fn local_today() -> (i32, u8, u8) {
    // SAFETY: `time(NULL)` only reads the clock; `localtime_r` only fills in the `tm` we give
    // it, and an all-zero `tm` is a valid value.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();

        if libc::localtime_r(&now, &mut tm).is_null() {
            return nepal_today();
        }

        (tm.tm_year + 1900, (tm.tm_mon + 1) as u8, tm.tm_mday as u8)
    }
}

/// This computer's local date (AD). Elsewhere than Unix, Nepal's own day (UTC+5:45).
#[cfg(not(unix))]
pub fn local_today() -> (i32, u8, u8) {
    nepal_today()
}

/// Today in Nepal (UTC+5:45, no daylight saving).
fn nepal_today() -> (i32, u8, u8) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);

    civil_from_days((secs + 5 * 3600 + 45 * 60).div_euclid(86_400))
}

/// An AD date from days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted + 2) / 5 + 1) as u8;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u8;
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    (year as i32, month, day)
}
