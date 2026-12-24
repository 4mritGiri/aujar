//! Reminder times: reading what is typed (`2h`, `18:30`, `tomorrow 9am`, `2026-12-24 18:00`)
//! and saying when one is due.

use crate::support::time::{clock_text, local_secs, local_tm};

/// The hour of a reminder with only a day.
const MORNING: (i32, i32) = (9, 0);

/// `18:30`, `9am`, `6:15pm`.
fn clock(text: &str) -> Option<(i32, i32)> {
    let (digits, afternoon) = match (text.strip_suffix("am"), text.strip_suffix("pm")) {
        (Some(digits), _) => (digits.trim(), Some(false)),
        (_, Some(digits)) => (digits.trim(), Some(true)),
        _ => (text, None),
    };
    let (hour, minute) = match digits.split_once(':') {
        Some((hour, minute)) if minute.len() == 2 => (hour, minute.parse().ok()?),
        Some(_) => return None,
        // `9` alone could be anything; `9am` is a time.
        None => (digits, afternoon.map(|_| 0)?),
    };
    let hour: i32 = hour.parse().ok()?;
    let hour = match afternoon {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(afternoon) => hour % 12 + if afternoon { 12 } else { 0 },
    };

    ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some((hour, minute))
}

/// The time `text` means, after `now`.
pub fn parse(text: &str, now: u64) -> Option<u64> {
    let text = text.trim().to_lowercase();
    let today = local_tm(now)?;
    let on = |days: i32, (hour, minute): (i32, i32)| {
        local_secs(
            today.tm_year + 1900,
            today.tm_mon + 1,
            today.tm_mday + days,
            hour,
            minute,
        )
    };

    // `10m`, `2h`, `3d`.
    for (unit, seconds) in [("m", 60), ("h", 3_600), ("d", 86_400)] {
        if let Some(count) = text
            .strip_suffix(unit)
            .and_then(|count| count.trim().parse::<u64>().ok())
        {
            return (1..=10_000).contains(&count).then(|| now + count * seconds);
        }
    }

    // `18:30`: today, or tomorrow when that has passed.
    if let Some(time) = clock(&text) {
        return on(0, time).filter(|at| *at > now).or_else(|| on(1, time));
    }

    let (day, time) = text.split_once(char::is_whitespace).unwrap_or((&text, ""));
    let time = match time.trim() {
        "" => MORNING,
        time => clock(time)?,
    };
    let at = match day {
        "today" => on(0, time)?,
        "tomorrow" => on(1, time)?,
        day => {
            let mut parts = day.split('-');
            let mut number = || parts.next()?.parse::<i32>().ok();
            let (year, month, day) = (number()?, number()?, number()?);

            // Far off is a mistake, such as a Bikram Sambat year.
            if !(0..=20).contains(&(year - today.tm_year - 1900)) {
                return None;
            }

            let at = local_secs(year, month, day, time.0, time.1)?;
            let real = local_tm(at)?;

            // The C library turns 31 April into 1 May.
            if (real.tm_mon + 1, real.tm_mday) != (month, day) {
                return None;
            }

            at
        }
    };

    (at > now).then_some(at)
}

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn name(names: &'static [&'static str], index: i32) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| names.get(index))
        .copied()
        .unwrap_or_default()
}

/// When something was changed, short enough for a list: `6:00 PM`, `Tue`, `18 Dec`, `2025`.
pub fn short(at: u64, now: u64) -> String {
    let (Some(then), Some(today)) = (local_tm(at), local_tm(now)) else {
        return String::new();
    };

    if (then.tm_year, then.tm_yday) == (today.tm_year, today.tm_yday) {
        clock_text(then.tm_hour.unsigned_abs(), then.tm_min.unsigned_abs())
    } else if at < now && now - at < 6 * 86_400 {
        name(&DAYS, then.tm_wday).to_owned()
    } else if then.tm_year == today.tm_year {
        format!("{} {}", then.tm_mday, name(&MONTHS, then.tm_mon))
    } else {
        (then.tm_year + 1900).to_string()
    }
}

/// `24 Dec`.
pub fn day_month(at: u64) -> String {
    local_tm(at).map_or_else(String::new, |tm| {
        format!("{} {}", tm.tm_mday, name(&MONTHS, tm.tm_mon))
    })
}

/// `2026-12-24`.
pub fn day(at: u64) -> String {
    local_tm(at).map_or_else(String::new, |tm| {
        format!(
            "{:04}-{:02}-{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday
        )
    })
}

/// `24 Dec 2026`.
pub fn today() -> String {
    local_tm(crate::support::time::now_secs()).map_or_else(String::new, |tm| {
        format!(
            "{} {} {}",
            tm.tm_mday,
            name(&MONTHS, tm.tm_mon),
            tm.tm_year + 1900
        )
    })
}

/// `Thu 24 Dec, 6:00 PM`, with the year when it is not this one.
pub fn text(at: u64, now: u64) -> String {
    let Some(tm) = local_tm(at) else {
        return String::new();
    };
    let year = if local_tm(now).is_some_and(|now| now.tm_year == tm.tm_year) {
        String::new()
    } else {
        format!(" {}", tm.tm_year + 1900)
    };

    format!(
        "{} {} {}{year}, {}",
        name(&DAYS, tm.tm_wday),
        tm.tm_mday,
        name(&MONTHS, tm.tm_mon),
        clock_text(tm.tm_hour.unsigned_abs(), tm.tm_min.unsigned_abs())
    )
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_times_are_read() {
        let now = local_secs(2026, 12, 31, 15, 0).unwrap();
        let at = |day, hour, minute| local_secs(2026, 12, day, hour, minute);

        assert_eq!(parse("10m", now), Some(now + 600));
        assert_eq!(parse("2h", now), Some(now + 7_200));
        assert_eq!(parse("18:30", now), at(31, 18, 30));
        assert_eq!(parse("9am", now), local_secs(2027, 1, 1, 9, 0));
        assert_eq!(parse("12am", now), local_secs(2027, 1, 1, 0, 0));
        assert_eq!(
            parse("Tomorrow 6:15pm", now),
            local_secs(2027, 1, 1, 18, 15)
        );
        assert_eq!(parse("2027-02-03", now), local_secs(2027, 2, 3, 9, 0));
        assert_eq!(
            parse("2027-02-03 18:00", now),
            local_secs(2027, 2, 3, 18, 0)
        );

        for wrong in [
            "",
            "soon",
            "9",
            "25:00",
            "13pm",
            "today 9:00",
            "2027-02-30",
            "2083-09-10",
            "2020-01-01",
            "0m",
        ] {
            assert_eq!(parse(wrong, now), None, "{wrong}");
        }
    }

    #[test]
    fn list_times_are_short() {
        let now = local_secs(2026, 12, 23, 20, 0).unwrap();
        let said = |month, day| short(local_secs(2026, month, day, 9, 5).unwrap(), now);

        assert_eq!(said(12, 23), "9:05 AM");
        assert_eq!(said(12, 21), "Mon");
        assert_eq!(said(12, 9), "9 Dec");
        assert_eq!(short(local_secs(2025, 3, 1, 9, 5).unwrap(), now), "2025");
    }

    #[test]
    fn times_are_said_in_words() {
        let now = local_secs(2026, 12, 23, 8, 0).unwrap();
        let at = local_secs(2026, 12, 24, 18, 0).unwrap();

        assert_eq!(text(at, now), "Thu 24 Dec, 6:00 PM");
        assert_eq!(day(at), "2026-12-24");
        assert_eq!(
            text(local_secs(2027, 1, 1, 0, 5).unwrap(), now),
            "Fri 1 Jan 2027, 12:05 AM"
        );
    }
}

// endregion: --- Tests
