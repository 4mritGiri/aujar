use super::*;

const DAY: u64 = 86_400;
const NOW: u64 = 1_000 * DAY;

fn limits(max_entries: usize, max_images: usize, keep_days: u64) -> Limits {
    Limits {
        max_entries,
        max_images,
        keep_days,
    }
}

fn picture(name: &str) -> Picture {
    Picture {
        file: PathBuf::from(format!("/store/images/{name}.png")),
        extension: "png".into(),
        size: 10,
    }
}

fn texts(history: &History) -> Vec<&str> {
    history
        .entries
        .iter()
        .map(|entry| entry.text.as_str())
        .collect()
}

#[test]
fn copies_go_on_top_and_repeats_move_up() {
    let mut history = History::default();

    for text in ["a", "b", "a"] {
        history.add(Entry::text(text.into(), NOW, None), Limits::default(), NOW);
    }

    assert_eq!(texts(&history), ["a", "b"]);

    // Surrounding blanks are trimmed; empty and huge copies are not kept.
    history.add(
        Entry::text("  c \n".into(), NOW, None),
        Limits::default(),
        NOW,
    );
    history.add(
        Entry::text(" \n ".into(), NOW, None),
        Limits::default(),
        NOW,
    );
    history.add(
        Entry::text("x".repeat(MAX_TEXT_CHARS + 1), NOW, None),
        Limits::default(),
        NOW,
    );
    assert_eq!(texts(&history), ["c", "a", "b"]);
}

#[test]
fn pinned_entries_stay_pinned_and_are_never_trimmed() {
    let mut history = History::default();

    history.add(
        Entry::text("keep".into(), NOW, None),
        Limits::default(),
        NOW,
    );
    assert!(history.set_pinned("keep", true));
    assert!(!history.set_pinned("missing", true));

    // Copied again: still pinned.
    history.add(
        Entry::text("keep".into(), NOW, None),
        Limits::default(),
        NOW,
    );
    assert!(history.entries[0].pinned);

    let mut gone = Vec::new();

    for index in 0..5 {
        gone.extend(history.add(
            Entry::text(format!("t{index}"), NOW, None),
            limits(2, 10, 0),
            NOW,
        ));
    }

    assert_eq!(texts(&history), ["t4", "t3", "keep"]);
    assert_eq!(gone.len(), 3);
    assert_eq!(
        history
            .shown()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>(),
        ["keep", "t4", "t3"]
    );
}

#[test]
fn old_entries_expire_but_pinned_ones_do_not() {
    let mut history = History::default();

    history.add(
        Entry::text("old".into(), NOW - 40 * DAY, None),
        Limits::default(),
        NOW - 40 * DAY,
    );
    history.add(
        Entry::text("old pin".into(), NOW - 40 * DAY, None),
        Limits::default(),
        NOW - 40 * DAY,
    );
    history.set_pinned("old pin", true);
    history.add(
        Entry::text("new".into(), NOW, None),
        limits(200, 30, 30),
        NOW,
    );

    assert_eq!(texts(&history), ["new", "old pin"]);

    // No age limit keeps everything.
    history.add(
        Entry::text("ancient".into(), 0, None),
        limits(200, 30, 0),
        NOW,
    );
    assert_eq!(history.entries.len(), 3);
}

#[test]
fn pictures_have_their_own_limit() {
    let mut history = History::default();
    let mut gone = Vec::new();

    for name in ["p1", "p2", "p3"] {
        gone.extend(history.add(
            Entry::picture(picture(name), NOW, None),
            limits(10, 2, 0),
            NOW,
        ));
    }

    history.add(
        Entry::text("words".into(), NOW, None),
        limits(10, 2, 0),
        NOW,
    );

    assert_eq!(history.entries.len(), 3);
    assert_eq!(gone.len(), 1);
    assert_eq!(
        gone[0].image.as_ref().map(|p| p.file.clone()),
        Some(picture("p1").file)
    );
}

#[test]
fn clearing_keeps_pins_unless_told_otherwise() {
    let mut history = History::default();

    for text in ["a", "b", "c"] {
        history.add(
            Entry::text(text.into(), NOW, Some("org.gnome.TextEditor".into())),
            Limits::default(),
            NOW,
        );
    }

    history.set_pinned("b", true);

    assert_eq!(history.clear(true).len(), 2);
    assert_eq!(texts(&history), ["b"]);
    assert_eq!(history.clear(false).len(), 1);
    assert!(history.entries.is_empty());
}

#[test]
fn entries_are_removed_by_text() {
    let mut history = History::default();

    history.add(Entry::text("a".into(), NOW, None), Limits::default(), NOW);

    assert_eq!(
        history.remove("a").map(|entry| entry.text),
        Some("a".to_owned())
    );
    assert_eq!(history.remove("a"), None);
}

#[test]
fn an_older_file_without_the_new_fields_still_reads() {
    let history: History =
        serde_json::from_str(r#"{"entries":[{"text":"hi","copied_at":5}]}"#).expect("json");

    assert_eq!(history.entries[0], Entry::text("hi".into(), 5, None));
}

#[test]
fn an_entry_can_be_edited_by_hand() {
    let mut history = History::default();

    history.add(Entry::text("a".into(), NOW, None), Limits::default(), NOW);
    history.add(Entry::text("b".into(), NOW, None), Limits::default(), NOW);
    history.set_pinned("a", true);

    // "b" becomes "c" in place.
    assert!(history.replace_text("b", " c "));
    assert_eq!(texts(&history), ["c", "a"]);

    // Becoming another entry's text: that one makes way and passes on its pin.
    assert!(history.replace_text("c", "a"));
    assert_eq!(texts(&history), ["a"]);
    assert!(history.entries[0].pinned);

    // Nothing to change, or nothing left.
    assert!(!history.replace_text("missing", "x"));
    assert!(!history.replace_text("a", "   "));
    assert!(!history.replace_text("a", "a"));
}

#[test]
fn an_entry_can_be_named() {
    let mut history = History::default();

    history.add(
        Entry::text("long text".into(), NOW, None),
        Limits::default(),
        NOW,
    );

    assert!(history.set_title("long text", " Build log "));
    assert_eq!(history.entries[0].title.as_deref(), Some("Build log"));

    // An empty name takes it off; a name is not written when there is none.
    assert!(history.set_title("long text", ""));
    assert_eq!(history.entries[0].title, None);
    assert!(
        !serde_json::to_string(&history)
            .expect("json")
            .contains("title")
    );
    assert!(!history.set_title("missing", "x"));
}
