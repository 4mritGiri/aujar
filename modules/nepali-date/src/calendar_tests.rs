use super::*;
use crate::civil::{civil_from_days, days_from_civil};

#[test]
fn new_years_fall_on_the_published_days() {
    // Baisakh 1 of 2080, 2081 and 2082.
    assert_eq!(day_info(2080, 1, 1).expect("2080").ad, "2023-04-14");
    assert_eq!(day_info(2081, 1, 1).expect("2081").ad, "2024-04-13");
    assert_eq!(day_info(2082, 1, 1).expect("2082").ad, "2025-04-14");
    assert_eq!(day_info_ad(2025, 4, 14).expect("ad").bs, "2082-01-01");
}

#[test]
fn a_day_is_written_in_nepali_and_english() {
    let day = day_info(2082, 1, 1).expect("day");

    // 14 April 2025 was a Monday.
    assert_eq!(day.weekday, 1);
    assert_eq!(day.text_np, "१ बैशाख २०८२, सोमबार");
    assert_eq!(day.text_en, "1 Baisakh 2082, Monday");
    assert_eq!(day.ad_text, "14 April 2025");
    assert_eq!(day.short_np, "१ बैशाख");
    assert_eq!(day.fiscal_year, "2081/82");
    assert_eq!(
        day_info(2082, 4, 1).expect("shrawan").fiscal_year,
        "2082/83"
    );
}

#[test]
fn a_month_is_laid_out_from_its_first_weekday() {
    let view = month(2082, 1).expect("month");

    assert_eq!(view.title_en, "Baisakh 2082");
    assert_eq!(view.title_np, "बैशाख २०८२");
    assert_eq!(view.first_weekday, 1);
    assert_eq!(view.days[0].ad, "2025-04-14");
    assert_eq!(view.days[0].ad_day, 14);
    assert_eq!(view.days[0].day_np, "१");
    assert!((29..=32).contains(&view.days.len()));
    assert_eq!(view.ad_span, "April \u{2013} May 2025");

    // Consecutive days, consecutive weekdays.
    for pair in view.days.windows(2) {
        assert_eq!((pair[0].weekday + 1) % 7, pair[1].weekday);
    }

    assert_eq!(view.previous, (2081, 12));
    assert_eq!(view.next, (2082, 2));
    assert_eq!(month(2082, 12).expect("chaitra").next, (2083, 1));
    assert_eq!(
        month(2082, 9).expect("poush").ad_span,
        "December 2025 \u{2013} January 2026"
    );
}

#[test]
fn months_follow_each_other_without_gaps() {
    let mut expected_next: Option<String> = None;

    for (year, month_number) in [(2082, 10), (2082, 11), (2082, 12), (2083, 1)] {
        let view = month(year, month_number).expect("month");

        if let Some(expected) = expected_next.take() {
            assert_eq!(view.days[0].ad, expected, "{year}-{month_number}");
        }

        let last = &view.days[view.days.len() - 1].ad;
        let parts: Vec<i32> = last
            .split('-')
            .map(|part| part.parse().expect("n"))
            .collect();
        let (y, m, d) =
            civil_from_days(days_from_civil(parts[0], parts[1] as u8, parts[2] as u8) + 1);

        expected_next = Some(format!("{y}-{m:02}-{d:02}"));
    }
}

#[test]
fn ad_days_and_weekdays_are_right() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(civil_from_days(0), (1970, 1, 1));
    assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    assert_eq!(
        civil_from_days(days_from_civil(2026, 12, 31) + 1),
        (2027, 1, 1)
    );
    // 13 December 2026 is a Sunday; 1 January 2000 was a Saturday.
    assert_eq!(crate::weekday(2026, 12, 13), 0);
    assert_eq!(crate::weekday(2000, 1, 1), 6);
}

#[test]
fn out_of_range_dates_are_errors_not_panics() {
    assert!(day_info(2082, 13, 1).is_err());
    assert!(day_info(2082, 1, 40).is_err());
    assert!(month(1800, 1).is_err());
    assert!(day_info_ad(1800, 1, 1).is_err());
    assert!(today().is_ok());
}

#[test]
fn the_grid_is_whole_weeks_with_the_neighbouring_days() {
    // Mangsir 2083: 29 days from Tuesday 17 November 2026 (as printed patros show it).
    let view = month(2083, 8).expect("mangsir");

    assert_eq!(view.days.len(), 29);
    assert_eq!(view.first_weekday, 2);
    assert_eq!(view.ad_short, "Nov/Dec 2026");
    assert_eq!(view.weekdays_long[0], "आइतबार");
    assert_eq!(view.cells.len() % 7, 0);
    assert!(view.cells.iter().all(Option::is_some));

    let cells: Vec<&GridDay> = view.cells.iter().flatten().collect();

    // Kartik 2083's last two days, then Mangsir 1 on the Tuesday.
    assert!(!cells[0].in_month && !cells[1].in_month);
    assert_eq!(cells[2].day, 1);
    assert!(cells[2].in_month);
    assert_eq!(cells[2].ad, "2026-11-17");

    // After Mangsir 29 (15 December), Poush 1 to 4 end the last week.
    let after: Vec<u8> = cells[2 + 29..].iter().map(|day| day.day).collect();
    assert_eq!(after, [1, 2, 3, 4]);
    assert!(cells[2 + 29..].iter().all(|day| !day.in_month));
    assert_eq!(month(2082, 9).expect("poush").ad_short, "Dec 2025/Jan 2026");
}
