use super::*;

#[test]
fn daily_and_hourly() {
    assert_eq!(period_secs("0 2 * * *"), Some(DAY));
    assert_eq!(period_secs("30   3 * * *"), Some(DAY));
    assert_eq!(period_secs("@daily"), Some(DAY));
    assert_eq!(period_secs("@hourly"), Some(HOUR));
    assert_eq!(period_secs("15 * * * *"), Some(HOUR));
}

#[test]
fn the_longest_gap_counts() {
    // 02:00 and 14:00: twelve hours apart both ways.
    assert_eq!(period_secs("0 2,14 * * *"), Some(12 * HOUR));
    // 01:00 and 03:00: the long gap is 22 hours.
    assert_eq!(period_secs("0 1,3 * * *"), Some(22 * HOUR));
    assert_eq!(period_secs("0 */6 * * *"), Some(6 * HOUR));
}

#[test]
fn weekdays_only_leave_a_weekend_gap() {
    // Friday 02:00 to Monday 02:00.
    assert_eq!(period_secs("0 2 * * 1-5"), Some(3 * DAY));
    // Sunday written as 7 is Sunday.
    assert_eq!(period_secs("0 2 * * 7"), Some(7 * DAY));
    assert_eq!(period_secs("@weekly"), Some(7 * DAY));
}

#[test]
fn monthly_and_rare_schedules() {
    // The 1st of each month: the longest month is 31 days.
    assert_eq!(period_secs("0 0 1 * *"), Some(31 * DAY));
    // 29 February: four years apart, never twice in the scan.
    assert_eq!(period_secs("0 0 29 2 *"), None);
}

#[test]
fn both_day_fields_mean_either() {
    // The 1st of the month or any Monday: never more than a week apart.
    let gap = period_secs("0 0 1 * 1");

    assert!(gap.is_some_and(|gap| gap <= 7 * DAY), "{gap:?}");
}

#[test]
fn invalid_schedules_have_no_period() {
    assert_eq!(period_secs("every day"), None);
    assert_eq!(period_secs("61 * * * *"), None);
    assert_eq!(period_secs(""), None);
}
