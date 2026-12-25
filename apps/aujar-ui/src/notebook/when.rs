//! Reminder times: reading what is typed (`2h`, `18:30`, `tomorrow 9am`, `2026-12-24 18:00`,
//! `every mon 9am`), when a repeated one comes next, and saying when one is due.

use crate::support::time::{clock_text, local_secs, local_tm};
use aujar_vault::notes::remind::{Repeat, Unit};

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

/// A time, and how it repeats when that is typed too: `every day 9am`, `every 2 weeks`,
/// `every mon, thu 18:00`, `weekdays 8:00`, `2026-12-31 18:00 every month`.
pub fn parse_reminder(text: &str, now: u64) -> Option<(u64, Option<Repeat>)> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text
        .split([' ', ',', '\t'])
        .filter(|word| !word.is_empty())
        .collect();
    let begins = |word: &&str| {
        matches!(
            *word,
            "every" | "daily" | "weekdays" | "weekly" | "monthly" | "yearly"
        )
    };
    let Some(split) = words.iter().position(begins) else {
        return parse(&text, now).map(|at| (at, None));
    };
    let (mut repeat, time) = repeat(&words[split..])?;
    let first = if split > 0 {
        // The time is said once.
        if time.is_some() {
            return None;
        }

        parse(&words[..split].join(" "), now)?
    } else {
        let today = local_tm(now)?;
        let (hour, minute) = time.unwrap_or(MORNING);

        local_secs(
            today.tm_year + 1900,
            today.tm_mon + 1,
            today.tm_mday,
            hour,
            minute,
        )?
    };

    if matches!(repeat.unit, Unit::Month | Unit::Year) {
        repeat.day = u8::try_from(local_tm(first)?.tm_mday).ok();
    }

    Some((begin(&repeat, first, now)?, Some(repeat)))
}

/// Every month or year on the day of `at`.
pub fn monthly(at: u64, unit: Unit) -> Repeat {
    Repeat {
        day: local_tm(at).and_then(|tm| u8::try_from(tm.tm_mday).ok()),
        ..Repeat::new(1, unit)
    }
}

/// The first time at or after `at` that is on a day of `repeat` and still to come.
pub fn begin(repeat: &Repeat, at: u64, now: u64) -> Option<u64> {
    let day = u8::try_from(local_tm(at)?.tm_wday).ok()?;

    if at > now && (repeat.days.is_empty() || repeat.days.contains(&day)) {
        Some(at)
    } else {
        next(repeat, at, now.max(at))
    }
}

/// What `words` say, from `every` on, and the time after it.
fn repeat(words: &[&str]) -> Option<(Repeat, Option<(i32, i32)>)> {
    let (first, mut rest) = words.split_first()?;
    let mut repeat = match *first {
        "daily" => Repeat::new(1, Unit::Day),
        "weekdays" => Repeat::on(&Repeat::WORKDAYS),
        "weekly" => Repeat::new(1, Unit::Week),
        "monthly" => Repeat::new(1, Unit::Month),
        "yearly" => Repeat::new(1, Unit::Year),
        _ => {
            let mut every = 1;

            if let Some((word, after)) = rest.split_first()
                && let Some(count) = match *word {
                    "other" => Some(2),
                    word => word.parse::<u16>().ok(),
                }
            {
                if !(1..=999).contains(&count) {
                    return None;
                }

                every = count;
                rest = after;
            }

            let (unit, after) = rest.split_first()?;

            match *unit {
                "day" | "days" => {
                    rest = after;
                    Repeat::new(every, Unit::Day)
                }
                "week" | "weeks" => {
                    rest = after;
                    Repeat::new(every, Unit::Week)
                }
                "month" | "months" => {
                    rest = after;
                    Repeat::new(every, Unit::Month)
                }
                "year" | "years" => {
                    rest = after;
                    Repeat::new(every, Unit::Year)
                }
                "weekday" | "weekdays" => {
                    rest = after;
                    Repeat {
                        every,
                        ..Repeat::on(&Repeat::WORKDAYS)
                    }
                }
                // The days follow.
                _ => {
                    weekday(unit)?;
                    Repeat::new(every, Unit::Week)
                }
            }
        }
    };

    if repeat.unit == Unit::Week && repeat.days.is_empty() {
        let mut days = Vec::new();

        while let Some((word, after)) = rest.split_first() {
            match weekday(word) {
                Some(day) => days.push(day),
                None if matches!(*word, "on" | "and") => {}
                None => break,
            }

            rest = after;
        }

        repeat.days = Repeat::on(&days).days;
    }

    if rest.first() == Some(&"at") {
        rest = &rest[1..];
    }

    let time = match rest {
        [] => None,
        rest => Some(clock(&rest.join(" "))?),
    };

    Some((repeat, time))
}

/// `mon`, `tues`, `saturday`: 0 for Sunday.
fn weekday(word: &str) -> Option<u8> {
    const NAMES: [&str; 7] = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];

    (word.len() >= 3)
        .then(|| NAMES.iter().position(|name| name.starts_with(word)))?
        .and_then(|at| u8::try_from(at).ok())
}

/// When what came at `at` comes next, after `now`: at the same time of the day.
pub fn next(repeat: &Repeat, at: u64, now: u64) -> Option<u64> {
    let then = local_tm(at)?;
    let every = i32::from(repeat.every.max(1));
    let on = |year: i32, month: i32, day: i32| {
        local_secs(year, month, day, then.tm_hour, then.tm_min).filter(|at| *at > now)
    };
    let days = |days: i32| on(then.tm_year + 1900, then.tm_mon + 1, then.tm_mday + days);
    // Those that passed while Aujar was not running are left out. One less, for a day that is
    // shorter or longer than others.
    let passed = i32::try_from(now.saturating_sub(at) / 86_400).ok()? - 1;
    let from = |step: i32| (passed / step).max(1);

    match repeat.unit {
        Unit::Day => (from(every)..)
            .take(4)
            .find_map(|count| days(count * every)),
        Unit::Week if repeat.days.is_empty() => {
            let step = every * 7;

            (from(step)..).take(4).find_map(|count| days(count * step))
        }
        Unit::Week => (passed.max(1)..)
            .take(usize::try_from(every * 7 + 9).ok()?)
            .filter(|ahead| {
                let day = then.tm_wday + ahead;
                // Weeks begin on Sunday, as in Nepal.
                let week = day / 7;

                week % every == 0
                    && u8::try_from(day % 7).is_ok_and(|day| repeat.days.contains(&day))
            })
            .find_map(days),
        Unit::Month | Unit::Year => {
            let step = if repeat.unit == Unit::Year {
                every * 12
            } else {
                every
            };
            let day = repeat.day.map_or(then.tm_mday, i32::from);

            (from(step * 31)..)
                .take(4 + usize::try_from(passed.max(0) / 700).ok()?)
                .find_map(|count| {
                    let month = then.tm_mon + count * step;
                    let (year, month) = (then.tm_year + 1900 + month / 12, month % 12 + 1);

                    on(year, month, day.min(days_in(year, month)))
                })
        }
    }
}

fn days_in(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `every day`, `every 2 weeks`, `every Mon, Thu`.
pub fn repeat_text(repeat: &Repeat) -> String {
    let (one, many) = match repeat.unit {
        Unit::Day => ("day", "days"),
        Unit::Week => ("week", "weeks"),
        Unit::Month => ("month", "months"),
        Unit::Year => ("year", "years"),
    };
    let every = if repeat.every > 1 {
        format!("every {} {many}", repeat.every)
    } else {
        format!("every {one}")
    };

    if repeat.days.is_empty() {
        return every;
    }

    let days = if repeat.days == Repeat::WORKDAYS {
        "weekday".to_owned()
    } else {
        let days: Vec<&str> = repeat
            .days
            .iter()
            .map(|day| name(&DAYS, i32::from(*day)))
            .collect();

        days.join(", ")
    };

    if repeat.every > 1 {
        format!("{every} on {days}")
    } else {
        format!("every {days}")
    }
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
    fn repeated_times_are_read() {
        // A Thursday.
        let now = local_secs(2026, 12, 24, 15, 0).unwrap();
        let read = |text: &str| {
            let (at, repeat) = parse_reminder(text, now)?;

            Some((super::text(at, now), repeat_text(&repeat?)))
        };
        let is = |text: &str, at: &str, repeat: &str| {
            assert_eq!(read(text), Some((at.into(), repeat.into())), "{text}");
        };

        is("every day 9am", "Fri 25 Dec, 9:00 AM", "every day");
        is("daily 18:00", "Thu 24 Dec, 6:00 PM", "every day");
        is(
            "Every Mon, Wed at 8:00",
            "Mon 28 Dec, 8:00 AM",
            "every Mon, Wed",
        );
        is("every weekday 8am", "Fri 25 Dec, 8:00 AM", "every weekday");
        is("every thursday 18:00", "Thu 24 Dec, 6:00 PM", "every Thu");
        is("every 2 weeks", "Thu 7 Jan 2027, 9:00 AM", "every 2 weeks");
        is("every other day 9am", "Sat 26 Dec, 9:00 AM", "every 2 days");
        is(
            "2026-12-31 18:00 every month",
            "Thu 31 Dec, 6:00 PM",
            "every month",
        );
        is("tomorrow 9am yearly", "Fri 25 Dec, 9:00 AM", "every year");
        assert_eq!(parse_reminder("2h", now), Some((now + 7_200, None)));

        for wrong in [
            "every",
            "every 0 days",
            "every blue moon",
            "every day soon",
            "tomorrow 9am every day 10am",
            "9 every day",
        ] {
            assert_eq!(parse_reminder(wrong, now), None, "{wrong}");
        }
    }

    #[test]
    fn a_repeated_time_goes_on_from_now() {
        let at = |month, day| local_secs(2026, month, day, 9, 0).unwrap();
        let in_2027 = |month, day| local_secs(2027, month, day, 9, 0);
        let every = Repeat::new;

        assert_eq!(
            next(&every(1, Unit::Day), at(3, 1), at(3, 1)),
            Some(at(3, 2))
        );
        // Off for a while: it comes once, and in its own rhythm.
        assert_eq!(
            next(&every(3, Unit::Day), at(3, 1), at(3, 9)),
            Some(at(3, 10))
        );
        assert_eq!(
            next(&every(3, Unit::Day), at(3, 1), at(3, 10)),
            Some(at(3, 13))
        );
        assert_eq!(
            next(&every(1, Unit::Week), at(3, 1), at(11, 1)),
            Some(at(11, 8))
        );

        // Sunday 1 March; every other week on Monday and Friday.
        let days = Repeat {
            every: 2,
            ..Repeat::on(&[1, 5])
        };

        assert_eq!(next(&days, at(3, 2), at(3, 2)), Some(at(3, 6)));
        assert_eq!(next(&days, at(3, 6), at(3, 6)), Some(at(3, 16)));

        // The 31st stays the 31st where there is one.
        let last = Repeat {
            day: Some(31),
            ..every(1, Unit::Month)
        };

        assert_eq!(next(&last, at(1, 31), at(1, 31)), Some(at(2, 28)));
        assert_eq!(next(&last, at(2, 28), at(2, 28)), Some(at(3, 31)));
        assert_eq!(next(&last, at(12, 31), at(12, 31)), in_2027(1, 31));
        assert_eq!(
            next(&every(1, Unit::Year), at(3, 5), at(3, 5)),
            in_2027(3, 5)
        );

        // Off for years.
        let old = local_secs(2001, 5, 31, 9, 0).unwrap();

        assert_eq!(next(&last, old, at(6, 1)), Some(at(6, 30)));
        assert_eq!(next(&every(1, Unit::Day), old, at(6, 1)), Some(at(6, 2)));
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
