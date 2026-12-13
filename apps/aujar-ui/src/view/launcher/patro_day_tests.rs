use super::*;

fn hit(id: &str, detail: Option<&str>) -> SearchHit {
    SearchHit {
        id: id.to_owned(),
        title: "x".to_owned(),
        subtitle: None,
        kind: "calculation".to_owned(),
        score: 0,
        icon: None,
        detail: detail.map(str::to_owned),
        weather: None,
        quote: None,
    }
}

#[test]
fn the_calendar_follows_each_kind_of_result() {
    assert_eq!(
        calendar_date(&hit("nepdate:2026-12-13", Some("2083-08-27"))),
        Some((2083, 8, 27))
    );
    assert_eq!(
        calendar_date(&hit(
            "nepnote:add",
            Some(r#"{"kind":"event","bs":"2083-09-01","title":"","text":""}"#)
        )),
        Some((2083, 9, 1))
    );
    assert_eq!(
        calendar_date(&hit("nepnote:open:n1", Some("2083-08-02"))),
        Some((2083, 8, 2))
    );
    assert_eq!(calendar_date(&hit("nepnote:none", None)), None);
    assert_eq!(calendar_date(&hit("calc:2+2", Some("2083-08-27"))), None);
}
