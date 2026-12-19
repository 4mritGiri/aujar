use super::*;

fn hit(id: &str) -> SearchHit {
    SearchHit {
        id: id.to_owned(),
        title: "x".to_owned(),
        subtitle: None,
        kind: "clip".to_owned(),
        score: 0,
        icon: None,
        detail: None,
        weather: None,
        quote: None,
    }
}

#[test]
fn clipboard_rows_name_their_history_index() {
    assert_eq!(clip_index(&hit("clip:0")), Some(0));
    assert_eq!(clip_index(&hit("clip:17")), Some(17));
    assert_eq!(clip_index(&hit("clip:")), None);
    assert_eq!(clip_index(&hit("clip:x")), None);
    assert_eq!(clip_index(&hit("file:/tmp/a")), None);
}
