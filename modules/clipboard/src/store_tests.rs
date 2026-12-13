use super::*;
use crate::history::Limits;

#[test]
fn the_history_is_saved_and_read_back() {
    let dir = tempfile::tempdir().expect("dir");
    let store = Store::new(dir.path().join("clipboard"));
    let mut history = History::default();

    history.add(
        Entry::text("hello".into(), 10, Some("app".into())),
        Limits::default(),
        10,
    );
    history.set_pinned("hello", true);
    store.save(&history).expect("save");

    assert_eq!(store.load(), history);
}

#[cfg(unix)]
#[test]
fn files_and_folders_are_private() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("dir");
    let store = Store::new(dir.path().join("clipboard"));

    store.save(&History::default()).expect("save");
    let picture = store.save_image(b"\x89PNG data", "png").expect("picture");

    let mode = |path: &Path| fs::metadata(path).expect("meta").permissions().mode() & 0o777;

    assert_eq!(mode(store.dir()), 0o700);
    assert_eq!(mode(&store.images_dir()), 0o700);
    assert_eq!(mode(&store.dir().join("history.json")), 0o600);
    assert_eq!(mode(&picture.file), 0o600);
}

#[test]
fn a_damaged_file_is_an_empty_history() {
    let dir = tempfile::tempdir().expect("dir");
    let store = Store::new(dir.path());

    fs::write(dir.path().join("history.json"), b"{not json").expect("write");

    assert_eq!(store.load(), History::default());
    assert_eq!(
        Store::new(dir.path().join("missing")).load(),
        History::default()
    );
}

#[test]
fn pictures_are_saved_once_and_entries_without_them_are_dropped() {
    let dir = tempfile::tempdir().expect("dir");
    let store = Store::new(dir.path());

    let first = store.save_image(b"same bytes", "png").expect("first");
    let second = store.save_image(b"same bytes", "png").expect("second");

    assert_eq!(first, second);
    assert!(store.save_image(b"", "png").is_none());
    assert!(
        store
            .save_image(&vec![0; MAX_IMAGE_BYTES + 1], "png")
            .is_none()
    );

    let mut history = History::default();
    let mut outside = Picture {
        file: PathBuf::from("/etc/passwd"),
        extension: "png".into(),
        size: 1,
    };

    history.add(Entry::picture(first.clone(), 1, None), Limits::default(), 1);
    history.add(
        Entry::picture(outside.clone(), 2, None),
        Limits::default(),
        2,
    );
    outside.file = store.images_dir().join("gone.png");
    history.add(Entry::picture(outside, 3, None), Limits::default(), 3);
    store.save(&history).expect("save");

    let loaded = store.load();

    assert_eq!(loaded.entries.len(), 1);
    assert_eq!(loaded.entries[0].image.as_ref(), Some(&first));
}

#[test]
fn forgetting_deletes_only_this_stores_pictures() {
    let dir = tempfile::tempdir().expect("dir");
    let store = Store::new(dir.path().join("clipboard"));
    let elsewhere = dir.path().join("keep.png");

    fs::write(&elsewhere, b"x").expect("write");

    let picture = store.save_image(b"pic", "png").expect("picture");
    let leftover = store.save_image(b"leftover", "png").expect("leftover");
    let outside = Picture {
        file: elsewhere.clone(),
        extension: "png".into(),
        size: 1,
    };
    let mut history = History::default();

    history.add(
        Entry::picture(picture.clone(), 1, None),
        Limits::default(),
        1,
    );
    store.forget_unused(&history);
    assert!(picture.file.is_file());
    assert!(!leftover.file.exists());

    store.forget(&[
        Entry::picture(picture.clone(), 1, None),
        Entry::picture(outside, 1, None),
    ]);
    assert!(!picture.file.exists());
    assert!(elsewhere.is_file(), "never deletes outside the store");

    store.save(&history).expect("save");
    store.wipe();
    assert!(!store.dir().join("history.json").exists());
    assert!(!store.images_dir().exists());
}

#[test]
fn picture_names_follow_their_content() {
    assert_eq!(image_name(b"a", "png"), image_name(b"a", "png"));
    assert_ne!(image_name(b"a", "png"), image_name(b"b", "png"));
    assert!(image_name(b"a", "jpg").ends_with(".jpg"));
}
