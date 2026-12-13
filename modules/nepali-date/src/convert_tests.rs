use super::*;

#[test]
fn today_is_answered_in_many_words() {
    for query in [
        "nepali date",
        "BS",
        "  miti ",
        "aajako miti",
        "आजको मिति",
        "bs today",
    ] {
        let answer = answer(query).unwrap_or_else(|| panic!("{query}"));

        assert!(answer.subtitle.contains("FY "), "{query}");
        assert_eq!(answer.copy.len(), 10, "{query}");
    }
}

#[test]
fn bs_dates_become_ad() {
    for query in [
        "bs 2082-01-01",
        "2082/1/1 bs",
        "2082.01.01 to ad",
        "२०८२-०१-०१",
        "2082-01-01",
    ] {
        let answer = answer(query).unwrap_or_else(|| panic!("{query}"));

        assert_eq!(answer.copy, "2025-04-14", "{query}");
        assert_eq!(answer.title, "14 April 2025 AD, Monday", "{query}");
    }
}

#[test]
fn ad_dates_become_bs() {
    for query in [
        "ad 2025-04-14",
        "2025-04-14 to bs",
        "2025/4/14",
        "2025-04-14 ad",
    ] {
        let answer = answer(query).unwrap_or_else(|| panic!("{query}"));

        assert_eq!(answer.copy, "2082-01-01", "{query}");
        assert_eq!(answer.title, "१ बैशाख २०८२, सोमबार", "{query}");
    }
}

#[test]
fn an_old_bs_date_needs_its_marker() {
    // Without "bs", 2040 is read as an AD year.
    assert_eq!(answer("bs 2040-01-01").expect("bs").copy, "1983-04-14");
    assert!(answer("2040-01-01").expect("ad").subtitle.contains("BS"));
}

#[test]
fn other_queries_are_left_alone() {
    for query in [
        "",
        "bsnl",
        "adobe",
        "2082",
        "2082-13-01",
        "82-01-01",
        "bs 2082-01",
        "1+2",
        "today",
    ] {
        assert_eq!(answer(query), None, "{query}");
    }
}

#[test]
fn impossible_days_give_no_answer() {
    assert_eq!(answer("bs 2082-01-32"), None);
    assert_eq!(answer("ad 2025-02-30"), None);
}
