//! How often a schedule fires: the longest gap between two runs of a cron expression. A job
//! whose newest backup is older than that (plus some slack) has missed a run, for example
//! because the computer was off at the time.
//!
//! The gap is measured over two years of days, so monthly and yearly schedules are covered.
//! Fire times are compared in one fixed frame (the time zone shifts every one alike), so the
//! gap does not depend on this computer's time zone.

use crate::cron::normalize_schedule;
use crate::util::civil_from_days;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// 2024-01-01: the scan starts on a leap year so 29 February is seen.
const FIRST_DAY: i64 = 19_723;
/// Two years and a month: every gap of a yearly schedule appears at least once.
const DAYS_SCANNED: i64 = 2 * 366 + 31;

/// Which values of `min..=max` a validated cron field allows (index = value).
fn allowed(field: &str, min: u32, max: u32) -> Vec<bool> {
    let mut set = vec![false; max as usize + 1];

    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (range, step.parse::<u32>().unwrap_or(1).max(1)),
            None => (part, 1),
        };
        let (from, to) = match range.split_once('-') {
            _ if range == "*" => (min, max),
            Some((from, to)) => (from.parse().unwrap_or(min), to.parse().unwrap_or(max)),
            None => {
                let value = range.parse().unwrap_or(min);

                (value, value)
            }
        };

        for value in (from..=to.min(max)).step_by(step as usize) {
            set[value as usize] = true;
        }
    }

    set
}

/// The longest time between two runs of `schedule`, in seconds; `None` for a schedule that is
/// not valid or runs less than twice in two years.
pub fn period_secs(schedule: &str) -> Option<u64> {
    let schedule = normalize_schedule(schedule).ok()?;

    match schedule.as_str() {
        "@hourly" => return Some(HOUR),
        "@daily" | "@midnight" => return Some(DAY),
        "@weekly" => return Some(7 * DAY),
        "@monthly" => return Some(31 * DAY),
        "@yearly" | "@annually" => return Some(366 * DAY),
        _ => {}
    }

    let fields: Vec<&str> = schedule.split(' ').collect();
    let [minute, hour, dom, month, dow] = fields.as_slice() else {
        return None;
    };
    let minutes = allowed(minute, 0, 59);
    let hours = allowed(hour, 0, 23);
    let days_of_month = allowed(dom, 1, 31);
    let months = allowed(month, 1, 12);
    let mut weekdays = allowed(dow, 0, 7);

    // Sunday is 0 or 7.
    weekdays[0] |= weekdays[7];

    // Like cron: when both day fields are restricted, either one matching is enough.
    let either_day = !dom.starts_with('*') && !dow.starts_with('*');
    let times_of_day: Vec<u64> = (0..24usize)
        .filter(|h| hours[*h])
        .flat_map(|h| {
            (0..60usize)
                .filter(|m| minutes[*m])
                .map(move |m| h as u64 * HOUR + m as u64 * MINUTE)
        })
        .collect();

    let mut previous: Option<u64> = None;
    let mut longest: Option<u64> = None;

    for day in FIRST_DAY..FIRST_DAY + DAYS_SCANNED {
        let (_, month_of_year, day_of_month) = civil_from_days(day);
        // 1970-01-01 was a Thursday (4).
        let weekday = (day + 4).rem_euclid(7) as usize;
        let by_date = days_of_month[day_of_month as usize];
        let by_weekday = weekdays[weekday];
        let day_matches = months[month_of_year as usize]
            && if either_day {
                by_date || by_weekday
            } else {
                by_date && by_weekday
            };

        if !day_matches {
            continue;
        }

        for time in &times_of_day {
            let at = day as u64 * DAY + time;

            if let Some(before) = previous {
                longest = Some(longest.map_or(at - before, |gap| gap.max(at - before)));
            }

            previous = Some(at);
        }
    }

    longest
}

// region:    --- Tests

#[cfg(test)]
#[path = "period_tests.rs"]
mod tests;

// endregion: --- Tests
