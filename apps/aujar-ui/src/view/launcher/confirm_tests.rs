use super::*;

#[test]
fn the_question_names_what_goes() {
    assert_eq!(
        PendingDelete::RemoveClip("  \nhello world\nmore".to_owned()).question(),
        "Remove \u{201c}hello world\u{201d} from history?"
    );
    assert_eq!(
        PendingDelete::RemoveNote {
            id: "n1".to_owned(),
            title: "Dashain shopping".to_owned(),
        }
        .question(),
        "Delete \u{201c}Dashain shopping\u{201d}?"
    );
}

#[test]
fn nothing_to_name_falls_back_to_a_plain_question() {
    assert_eq!(
        PendingDelete::RemoveClip(String::new()).question(),
        "Remove this entry from history?"
    );
    assert_eq!(
        PendingDelete::RemoveNote {
            id: "n1".to_owned(),
            title: " ".to_owned(),
        }
        .question(),
        "Delete this note?"
    );
}

#[test]
fn long_text_is_shortened() {
    let question = PendingDelete::RemoveClip("x".repeat(500)).question();

    assert!(question.chars().count() < 80, "{question}");
}

#[test]
fn each_delete_has_its_own_verb() {
    assert_eq!(PendingDelete::ClearClips.verb(), "Clear");
    assert_eq!(PendingDelete::RemoveClip("a".to_owned()).verb(), "Remove");
    assert_eq!(
        PendingDelete::RemoveNote {
            id: "a".to_owned(),
            title: "b".to_owned(),
        }
        .verb(),
        "Delete"
    );
}

#[test]
fn several_clipboard_entries_are_counted() {
    let many = PendingDelete::RemoveClips(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]);

    assert_eq!(many.question(), "Remove 3 entries from history?");
    assert_eq!(many.verb(), "Remove");

    // One marked entry is named, as a single remove is.
    let one = PendingDelete::RemoveClips(vec!["hello world".to_owned()]);

    assert_eq!(
        one.question(),
        PendingDelete::RemoveClip("hello world".to_owned()).question()
    );
}
