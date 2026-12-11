use super::*;
use serde_json::json;

/// 11 Dec 2026 at 15:13, after the close: `close` still held 10 Dec's close (2,601.35) and
/// `previousClose` the day's (2,591.51). The day ended down 9.84.
fn after_the_close() -> Value {
    json!({"status": "success", "data": {
        "NEPSE Index": {"index": "NEPSE Index", "close": 2601.35, "high": 2602.56,
            "low": 2588.02, "previousClose": 2591.51, "change": 9.84, "perChange": 0.38,
            "generatedTime": "2026-12-11T15:13:00"},
        "Sensitive Index": {"index": "Sensitive Index", "close": 470.0, "previousClose": 468.0},
    }})
}

fn record(value: &Value) -> &Map<String, Value> {
    main_record(value).unwrap()
}

#[test]
fn the_graph_says_which_field_is_today() {
    let value = after_the_close();
    let record = record(&value);

    assert_eq!(Reading::of(record, Some(2591.50)), Reading::Swapped);
    // While trading, `close` is the latest value.
    assert_eq!(Reading::of(record, Some(2601.0)), Reading::AsLabelled);
    // Without the graph the names are taken at their word.
    assert_eq!(Reading::of(record, None), Reading::AsLabelled);
}

#[test]
fn after_the_close_the_index_shows_the_days_value_and_fall() {
    let page = main_page(&after_the_close(), Some(2591.50)).unwrap();
    let card = page.card.unwrap();

    assert_eq!(page.title, "NEPSE Index  2,591.51");
    assert!(
        page.subtitle.starts_with("\u{25bc} 9.84 (0.38%)"),
        "{}",
        page.subtitle
    );
    assert!(
        page.lines.contains(&"Previous close|2,601.35".to_owned()),
        "{:?}",
        page.lines
    );
    assert_eq!(card.symbol, "NEPSE");
    assert_eq!(card.price, 2591.51);
    assert!(card.change.unwrap().0 < 0.0);
}

#[test]
fn during_the_session_close_is_today() {
    // 14 Oct 2026, from the live API: the index fell from 2,621.26 to 2,599.93.
    let value = json!({"data": {"NEPSE Index": {"index": "NEPSE Index", "close": 2599.93,
        "previousClose": 2621.2604, "change": 21.32, "currentValue": 2621.26}}});
    let page = main_page(&value, Some(2599.93)).unwrap();

    assert_eq!(page.title, "NEPSE Index  2,599.93");
    assert!(
        page.subtitle.starts_with("\u{25bc} 21.33"),
        "{}",
        page.subtitle
    );
}

#[test]
fn every_index_follows_the_nepse_index_first() {
    let sub = json!({"data": {
        "Banking SubIndex": {"index": "Banking SubIndex", "change": 11.4, "perChange": 0.72,
            "currentValue": 1574.47},
        "Hydropower Index": {"index": "Hydropower Index", "change": -3.0, "perChange": -0.1,
            "currentValue": 3000.0},
    }});
    let pages = pages(&after_the_close(), Some(&sub), Some(2591.50)).unwrap();
    let titles: Vec<&str> = pages.iter().map(|page| page.title.as_str()).collect();

    assert_eq!(
        titles,
        [
            "NEPSE Index  2,591.51",
            "Banking SubIndex  1,574.47",
            "Hydropower Index  3,000.00",
            "Sensitive Index  468.00",
        ]
    );
    // The Sensitive Index is read like the NEPSE Index: it fell from 470 to 468.
    assert!(
        pages[3].subtitle.starts_with('\u{25bc}'),
        "{}",
        pages[3].subtitle
    );
    // Sub-indices carry a signed change of their own.
    assert!(pages[2].subtitle.starts_with('\u{25bc}'));
    assert_eq!(pages[1].card.as_ref().unwrap().symbol, "Banking SubIndex");
}

#[test]
fn a_missing_sub_index_answer_leaves_the_headline_indices() {
    let headline = pages(&after_the_close(), None, None).unwrap();

    assert_eq!(headline.len(), 2);
    assert!(pages(&json!({"data": {}}), None, None).is_err());
}

#[test]
fn names_become_id_slugs() {
    assert_eq!(slug("Banking SubIndex"), "banking-subindex");
    assert_eq!(slug("Dev. Bank Index"), "dev-bank-index");
    assert_eq!(slug("  "), "");
}
