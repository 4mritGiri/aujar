use serde_json::{Value, json};

use super::*;

/// One item shaped like the real answer (company data only).
fn item(body: &str, notice: Value, link: &str) -> Map<String, Value> {
    let value = json!({
        "id": 47928,
        "companyNews": {
            "newsSource": "Letter",
            "newsHeadline": "Minutes of 42nd Annual General Meeting of Nabil Bank Limited. [NABIL] ",
            "newsBody": body,
            "newsType": "Others",
            "security": {"symbol": "NABIL", "securityName": "Nabil Bank Limited"},
            "bookCloseNotice": notice,
            "addedDate": "2026-11-02T20:27:10.153"
        },
        "applicationDocumentDetailsList": [{
            "submittedDate": "2026-11-02",
            "filePath": "nabil_user/2026-11-02/42nd AGM Minutes.pdf",
            "fullFilePath": link
        }]
    });

    match value {
        Value::Object(map) => map,
        _ => unreachable!(),
    }
}

const LINK: &str =
    "https://nepalstock.com.np/api/nots/application/fetchFiles?encryptedId=de94589c4d72";
const HEADLINE: &str = "Minutes of 42nd Annual General Meeting of Nabil Bank Limited. [NABIL]";

#[test]
fn a_body_that_only_repeats_the_headline_is_left_out() {
    let repeat = item(
        "<p>Minutes of 42nd Annual General Meeting of Nabil Bank Limited.</p>",
        Value::Null,
        LINK,
    );
    let empty = item("", Value::Null, LINK);

    assert_eq!(body(&repeat, HEADLINE), None);

    // One word more than the headline is not worth a paragraph.
    let barely = item(
        "<p>Nabil Bank Preference shares allotment</p>",
        Value::Null,
        LINK,
    );
    assert_eq!(
        body(
            &barely,
            "Information of Preference shares allotment [NABIL]"
        ),
        None
    );
    assert_eq!(body(&empty, HEADLINE), None);
}

#[test]
fn a_body_with_more_to_say_is_kept_as_plain_text() {
    let row = item(
        "<p>Mr. Pravin Raman Parajuli has assumed office as the Chief Executive Officer (CEO)&nbsp;with effect from 29 Shrawan 2083.</p><p>Details &amp; terms follow.</p>",
        Value::Null,
        LINK,
    );

    assert_eq!(
        body(&row, "Assumption of Charge as CEO").as_deref(),
        Some(
            "Mr. Pravin Raman Parajuli has assumed office as the Chief Executive Officer (CEO) \
             with effect from 29 Shrawan 2083.\nDetails & terms follow."
        )
    );
}

#[test]
fn the_document_must_be_on_nepse_and_harmless() {
    assert_eq!(
        document(&item("", Value::Null, LINK)).as_deref(),
        Some(LINK)
    );

    for bad in [
        "http://nepalstock.com.np/a.pdf",
        "https://nepalstock.com.np.evil.example/a.pdf",
        "https://evil.example/a.pdf",
        "https://nepalstock.com.np/a b.pdf",
        "https://nepalstock.com.np/a\".pdf",
        "https://nepalstock.com.np",
    ] {
        assert_eq!(document(&item("", Value::Null, bad)), None, "{bad}");
    }
}

#[test]
fn a_book_close_notice_reads_as_its_figures() {
    let notice = json!({
        "id": 1263,
        "rightBookCloseDate": "2024-11-25",
        "rightShare": 0.4,
        "bonusShare": 5.0,
        "cashDividend": 10.0,
        "remarks": null
    });

    assert_eq!(
        dividend(&item("", notice, LINK)).as_deref(),
        Some("10% cash \u{b7} 5% bonus \u{b7} right 1:0.4 \u{b7} book close 2024-11-25")
    );
}

#[test]
fn zero_figures_are_left_out_and_no_notice_means_none() {
    let cash_only = json!({"rightBookCloseDate": "2024-11-25T00:00:00", "rightShare": 0.0, "bonusShare": 0.0, "cashDividend": 12.5});

    assert_eq!(
        dividend(&item("", cash_only, LINK)).as_deref(),
        Some("12.5% cash \u{b7} book close 2024-11-25")
    );
    assert_eq!(dividend(&item("", Value::Null, LINK)), None);
    assert_eq!(dividend(&item("", json!({}), LINK)), None);
}

#[test]
fn html_becomes_readable_text() {
    assert_eq!(
        plain_text("<p>One</p><p>Two <b>bold</b></p>"),
        "One\nTwo bold"
    );
    assert_eq!(
        plain_text("a<br/>b &lt;c&gt; &quot;d&quot;"),
        "a\nb <c> \"d\""
    );
    assert_eq!(plain_text("unclosed <tag"), "unclosed");
    assert_eq!(shorten("abcdef", 3), "abc\u{2026}");
    assert_eq!(trim_number(10.0), "10");
}

/// Against a saved real answer: `AUJAR_TEST_NEWS_JSON=<file> cargo test -- --ignored`.
#[test]
#[ignore = "needs a saved answer from the NEPSE API"]
fn a_saved_real_answer_reads_with_its_extras() {
    let Ok(path) = std::env::var("AUJAR_TEST_NEWS_JSON") else {
        return;
    };
    let value: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("file")).expect("JSON");
    let items = super::super::news_items(&value);

    assert!(!items.is_empty());
    assert!(items.iter().all(|item| item.document.is_some()));

    for item in items.iter().take(12) {
        println!(
            "{} | {:?} | dividend {:?} | body {:?}",
            item.headline,
            item.meta_text(),
            item.dividend,
            item.body
                .as_deref()
                .map(|body| body.chars().take(80).collect::<String>())
        );
    }

    let extras = items.iter().filter(|item| item.dividend.is_some()).count();
    println!("{} items, {extras} with dividend figures", items.len());
}
