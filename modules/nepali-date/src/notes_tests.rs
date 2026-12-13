use super::*;
use crate::calendar::month;

#[test]
fn notes_are_added_found_changed_and_removed() {
    let mut notes = Notes::default();
    let id = notes
        .add((2083, 8, 27), NoteKind::Event, "  Wedding  ", "At 4", false)
        .expect("add");
    let note_id = notes
        .add((2083, 8, 27), NoteKind::Note, "Pay rent", "", false)
        .expect("add");

    assert_ne!(id, note_id);

    let on = notes.on((2083, 8, 27));
    assert_eq!(on.len(), 2);
    assert_eq!(on[0].title, "Wedding");
    assert_eq!(on[0].bs, "2083-08-27");
    assert_eq!(on[1].kind, NoteKind::Note);
    assert!(notes.on((2083, 8, 26)).is_empty());

    let changed = notes
        .update(
            &id,
            Change {
                title: Some("Wedding reception".into()),
                ..Change::default()
            },
        )
        .expect("update");
    assert!(changed);
    assert_eq!(notes.on((2083, 8, 27))[0].title, "Wedding reception");

    assert!(notes.remove(&id));
    assert!(!notes.remove(&id));
    assert_eq!(notes.on((2083, 8, 27)).len(), 1);
}

#[test]
fn bad_notes_are_refused() {
    let mut notes = Notes::default();

    assert!(
        notes
            .add((2083, 8, 27), NoteKind::Event, "   ", "", false)
            .is_err()
    );
    assert!(
        notes
            .add((2083, 13, 1), NoteKind::Event, "x", "", false)
            .is_err()
    );
    assert!(
        notes
            .add((2083, 8, 33), NoteKind::Event, "x", "", false)
            .is_err()
    );
    assert!(
        notes
            .add(
                (2083, 8, 1),
                NoteKind::Event,
                &"x".repeat(MAX_TITLE + 1),
                "",
                false
            )
            .is_err()
    );
    assert!(notes.notes.is_empty());
}

#[test]
fn a_yearly_note_comes_back_on_the_same_bs_day() {
    let mut notes = Notes::default();

    notes
        .add((2080, 8, 27), NoteKind::Event, "Aama's birthday", "", true)
        .expect("add");

    assert_eq!(notes.on((2083, 8, 27)).len(), 1);
    assert_eq!(notes.on((2080, 8, 27)).len(), 1);
    // Not before the year it was written for.
    assert!(notes.on((2079, 8, 27)).is_empty());
    assert!(notes.on((2083, 8, 28)).is_empty());
}

#[test]
fn notes_go_on_the_calendar_days() {
    let mut notes = Notes::default();

    notes
        .add((2083, 8, 27), NoteKind::Event, "Wedding", "", false)
        .expect("add");
    // Kartik 29, shown before Mangsir 1 in Mangsir's grid.
    notes
        .add((2083, 7, 29), NoteKind::Note, "Chhath", "", false)
        .expect("add");

    let mut view = month(2083, 8).expect("mangsir");
    apply(&mut view, &notes);

    assert_eq!(view.days[26].notes[0].title, "Wedding");
    assert!(view.days[0].notes.is_empty());
    assert_eq!(
        view.cells[0].as_ref().expect("a day").notes[0].title,
        "Chhath"
    );
}

#[test]
fn notes_are_saved_privately_and_read_back() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("patro").join("notes.json");

    assert_eq!(Notes::load(&path).expect("none yet"), Notes::default());

    let mut notes = Notes::default();
    notes
        .add((2083, 8, 27), NoteKind::Event, "Wedding", "At 4", true)
        .expect("add");
    notes.save(&path).expect("save");

    assert_eq!(Notes::load(&path).expect("load"), notes);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // A damaged file is an error, never read as empty (which would overwrite it).
    std::fs::write(&path, "not json").expect("write");
    assert!(Notes::load(&path).is_err());
}

#[test]
fn search_finds_every_word() {
    let mut notes = Notes::default();

    notes
        .add((2083, 9, 1), NoteKind::Note, "Pay rent", "to Hari", false)
        .expect("add");
    notes
        .add((2083, 8, 1), NoteKind::Note, "Rent agreement", "", false)
        .expect("add");

    let found = notes.search("rent");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].bs, "2083-08-01");
    assert_eq!(notes.search("rent hari").len(), 1);
    assert!(notes.search("salary").is_empty());
}

#[test]
fn upcoming_notes_come_soonest_first_with_yearly_ones_on_their_next_day() {
    let mut notes = Notes::default();

    notes
        .add((2083, 9, 1), NoteKind::Note, "Pay rent", "", false)
        .expect("add");
    notes
        .add((2083, 8, 1), NoteKind::Note, "Past", "", false)
        .expect("add");
    notes
        .add((2070, 8, 10), NoteKind::Event, "Birthday", "", true)
        .expect("add");
    notes
        .add((2075, 9, 3), NoteKind::Event, "Anniversary", "", true)
        .expect("add");

    let next = notes.upcoming((2083, 8, 27), 10);
    let shown: Vec<(&str, (i32, u8, u8))> = next
        .iter()
        .map(|(note, date)| (note.title.as_str(), *date))
        .collect();

    assert_eq!(
        shown,
        [
            ("Pay rent", (2083, 9, 1)),
            ("Anniversary", (2083, 9, 3)),
            ("Birthday", (2084, 8, 10)),
        ]
    );
    assert_eq!(notes.upcoming((2083, 8, 27), 1).len(), 1);
}

#[test]
fn a_bs_date_is_read_as_numbers() {
    assert_eq!(parse_bs("2083-08-27"), Some((2083, 8, 27)));
    assert_eq!(parse_bs("2083-08"), None);
    assert_eq!(parse_bs("2083-08-27-1"), None);
    assert_eq!(parse_bs("today"), None);
}
