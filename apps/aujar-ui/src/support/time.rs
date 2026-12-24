//! Clock readings and times in words: "4:19 PM", "yesterday 9:05 PM", "3 days ago".

use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn now_secs() -> u64 {
    now_ms() / 1000
}

/// A moment on the local wall clock, for "Copied 4:19 PM".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    year: i32,
    /// Day of the year, 0 to 365.
    yday: i32,
    /// 0 is Sunday.
    weekday: usize,
    hour: u32,
    minute: u32,
}

/// The C library's broken-down local time for a Unix time.
#[allow(unsafe_code)]
pub fn local_tm(secs: u64) -> Option<libc::tm> {
    let time = libc::time_t::try_from(secs).ok()?;

    // SAFETY: both functions only read `time` and fill in the `tm` we give them; an all-zero
    // `tm` is a valid value.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();

        #[cfg(unix)]
        let ok = !libc::localtime_r(&time, &mut tm).is_null();
        #[cfg(windows)]
        let ok = libc::localtime_s(&mut tm, &time) == 0;

        ok.then_some(tm)
    }
}

// The `libc` crate has no `mktime` for Windows; there it is a macro for this function.
#[cfg(windows)]
#[allow(unsafe_code)]
unsafe extern "C" {
    #[link_name = "_mktime64"]
    fn mktime(tm: *mut libc::tm) -> i64;
}
#[cfg(unix)]
use libc::mktime;

/// The Unix time of a local date and time. Days and hours past the end of their month or day
/// carry over (`day + 1` is tomorrow, also on the 31st).
#[allow(unsafe_code)]
pub fn local_secs(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> Option<u64> {
    // SAFETY: an all-zero `tm` is a valid value, and `mktime` only reads and normalises the one
    // it is given.
    let secs = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();

        tm.tm_year = year - 1900;
        tm.tm_mon = month - 1;
        tm.tm_mday = day;
        tm.tm_hour = hour;
        tm.tm_min = minute;
        // Summer time or not: the C library knows.
        tm.tm_isdst = -1;
        mktime(&mut tm)
    };

    u64::try_from(secs).ok()
}

/// The local time of a Unix time, or `None` when the C library cannot say.
pub fn local_stamp(secs: u64) -> Option<Stamp> {
    let tm = local_tm(secs)?;

    Some(Stamp {
        year: tm.tm_year + 1900,
        yday: tm.tm_yday,
        weekday: usize::try_from(tm.tm_wday).ok()? % 7,
        hour: u32::try_from(tm.tm_hour).ok()?,
        minute: u32::try_from(tm.tm_min).ok()?,
    })
}

/// `4:19 PM`.
pub fn clock_text(hour: u32, minute: u32) -> String {
    let hour12 = match hour % 12 {
        0 => 12,
        other => other,
    };

    format!(
        "{hour12}:{minute:02} {}",
        if hour < 12 { "AM" } else { "PM" }
    )
}

/// When something was copied, as a person says it: `4:19 PM` today, `yesterday 4:19 PM`,
/// `Mon 4:19 PM` this week, `3 days ago` after that. Falls back to the age when the local
/// time is unknown.
pub fn copied_text(now: Option<Stamp>, then: Option<Stamp>, age: Duration) -> String {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

    if age.as_secs() < 60 {
        return "just now".to_owned();
    }

    let (Some(now), Some(then)) = (now, then) else {
        return age_text(age);
    };

    let clock = clock_text(then.hour, then.minute);
    let same_year = now.year == then.year;

    if same_year && now.yday == then.yday {
        clock
    } else if (same_year && now.yday == then.yday + 1)
        || (now.year == then.year + 1 && now.yday == 0 && then.yday >= 364)
    {
        format!("yesterday {clock}")
    } else if age.as_secs() < 6 * 86_400 {
        format!("{} {clock}", WEEKDAYS[then.weekday % 7])
    } else {
        age_text(age)
    }
}

pub fn age_text(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();

    match seconds {
        0..=59 => "just now".to_owned(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86_399 => format!("{} h ago", seconds / 3600),
        86_400..=172_799 => "1 day ago".to_owned(),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(year: i32, yday: i32, weekday: usize, hour: u32, minute: u32) -> Option<Stamp> {
        Some(Stamp {
            year,
            yday,
            weekday,
            hour,
            minute,
        })
    }

    #[test]
    fn clock_text_is_twelve_hour() {
        assert_eq!(clock_text(0, 5), "12:05 AM");
        assert_eq!(clock_text(9, 30), "9:30 AM");
        assert_eq!(clock_text(12, 0), "12:00 PM");
        assert_eq!(clock_text(16, 19), "4:19 PM");
        assert_eq!(clock_text(23, 59), "11:59 PM");
    }

    #[test]
    fn copied_text_reads_like_a_person() {
        let now = stamp(2026, 300, 2, 17, 0);
        let age = |minutes: u64| Duration::from_secs(minutes * 60);

        assert_eq!(copied_text(now, now, Duration::from_secs(5)), "just now");
        assert_eq!(
            copied_text(now, stamp(2026, 300, 2, 16, 19), age(41)),
            "4:19 PM"
        );
        assert_eq!(
            copied_text(now, stamp(2026, 299, 1, 21, 5), age(1200)),
            "yesterday 9:05 PM"
        );
        assert_eq!(
            copied_text(now, stamp(2026, 297, 6, 8, 0), age(60 * 24 * 3)),
            "Sat 8:00 AM"
        );
        assert_eq!(
            copied_text(now, stamp(2026, 280, 4, 8, 0), age(60 * 24 * 20)),
            "20 days ago"
        );
        assert_eq!(age_text(Duration::from_secs(86_400 + 7200)), "1 day ago");
        assert_eq!(age_text(Duration::from_secs(2 * 86_400)), "2 days ago");
        // New Year's Eve seen from New Year's Day.
        assert_eq!(
            copied_text(
                stamp(2027, 0, 5, 10, 0),
                stamp(2026, 364, 4, 23, 30),
                age(600)
            ),
            "yesterday 11:30 PM"
        );
        // Without a local clock, the age is the honest answer.
        assert_eq!(copied_text(None, None, age(5)), "5 min ago");
    }

    #[test]
    fn local_stamp_works_for_the_present() {
        let stamp = local_stamp(now_secs()).expect("the C library knows the local time");

        assert!(stamp.hour < 24 && stamp.minute < 60 && stamp.weekday < 7);
        assert!((0..366).contains(&stamp.yday));
    }
}

// endregion: --- Tests
