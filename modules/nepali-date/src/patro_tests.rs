use super::*;
use crate::calendar::month;

/// Two days shaped like Hamro Patro's answer for Mangsir 2083 (trimmed).
const ANSWER: &str = r#"{
  "yearBs": 2083, "monthBs": 8,
  "days": [
    {"year_ad": 2026, "month_ad": 11, "day_ad": 15, "inMonth": false, "isHoliday": true,
     "isWeekendHoliday": true,
     "tithiShort": "षष्ठी", "tithiShifted": false,
     "patroEvent": {"items": [{"titleNp": "छठ पर्व", "titleEn": "Chhath Parva", "isHoliday": true}]}},
    {"year_ad": 2026, "month_ad": 11, "day_ad": 29, "inMonth": true, "isHoliday": false,
     "tithiShort": "पञ्चमी", "tithiShifted": true, "patroEvent": null},
    {"year_ad": 2026, "month_ad": 12, "day_ad": 13, "inMonth": true, "isHoliday": false,
     "tithiShort": "चतुर्थी",
     "patroEvent": {"items": [{"titleNp": " ", "titleEn": "Day One"}, {"titleNp": "दिवस"}]}}
  ]
}"#;

fn days() -> Vec<PatroDay> {
    parse(&serde_json::from_str(ANSWER).expect("json")).expect("days")
}

#[test]
fn days_are_read_by_their_ad_date() {
    let days = days();

    assert_eq!(days.len(), 3);
    assert_eq!(days[0].ad, "2026-11-15");
    assert_eq!(days[0].events, ["छठ पर्व"]);
    assert!(days[0].holiday && days[0].weekend);
    assert!(!days[2].weekend);
    assert_eq!(days[0].tithi.as_deref(), Some("षष्ठी"));

    // A tithi that changes during the day is starred, as the printed patro does.
    assert_eq!(days[1].tithi.as_deref(), Some("पञ्चमी*"));
    assert!(days[1].events.is_empty());

    // An empty Nepali title falls back to the English one.
    assert_eq!(days[2].events, ["Day One", "दिवस"]);
}

#[test]
fn an_answer_without_days_is_refused() {
    assert!(parse(&serde_json::json!({"error": "nope"})).is_err());
    assert!(parse(&serde_json::json!({"days": [{"tithiShort": "x"}]})).is_err());
}

#[test]
fn festivals_land_on_the_days_with_the_same_ad_date() {
    let mut view = month(2083, 8).expect("mangsir");

    assert!(!view.festivals);
    apply(&mut view, &days());
    assert!(view.festivals);

    // Mangsir 13 is 29 November 2026, Mangsir 27 is 13 December.
    let day = |number: u8| &view.days[usize::from(number) - 1];
    assert_eq!(day(13).tithi.as_deref(), Some("पञ्चमी*"));
    assert_eq!(day(27).events, ["Day One", "दिवस"]);
    assert_eq!(day(1).tithi, None);

    // Kartik 29 (15 November) is in the grid before Mangsir 1.
    let first = view.cells[0].as_ref().expect("a day");
    assert_eq!(first.events, ["छठ पर्व"]);
    assert!(first.holiday);
}

#[test]
fn a_kept_month_is_read_back() {
    let dir = tempfile::tempdir().expect("dir");

    assert!(cached(dir.path(), 2083, 8).is_none());

    store(dir.path(), 2083, 8, &days()).expect("store");

    let (kept, fresh) = cached(dir.path(), 2083, 8).expect("kept");
    assert_eq!(kept, days());
    assert!(fresh);
    assert!(dir.path().join("2083-08.json").exists());
}
