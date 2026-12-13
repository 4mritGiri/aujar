use super::*;

#[test]
fn a_bs_date_is_read_as_numbers() {
    assert_eq!(parse_bs("2083-08-27"), Some((2083, 8, 27)));
    assert_eq!(parse_bs("2083-08"), None);
    assert_eq!(parse_bs("2083-08-27-1"), None);
    assert_eq!(parse_bs("today"), None);
}

#[test]
fn weeks_start_on_the_right_weekday_and_hold_every_day() {
    // Baisakh 2082 starts on a Monday (14 April 2025).
    let view = aujar_nepali_date::month(2082, 1).expect("Baisakh 2082");
    let weeks = weeks(&view);

    assert!(weeks[0][0].is_none());
    assert_eq!(weeks[0][1].map(|day| day.day), Some(1));
    assert_eq!(weeks.iter().flatten().flatten().count(), view.days.len());

    let last = weeks.last().expect("a last week");
    assert!(last.iter().any(Option::is_some));
}
