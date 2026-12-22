use super::*;

/// A fresh folder under the system's temporary folder, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "aujar-file-ops-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn names_split_before_the_extension() {
    assert_eq!(split_name("report.pdf", false), ("report", ".pdf"));
    assert_eq!(split_name("photos.tar.gz", false), ("photos", ".tar.gz"));
    assert_eq!(split_name(".bashrc", false), (".bashrc", ""));
    assert_eq!(split_name("Makefile", false), ("Makefile", ""));
    assert_eq!(split_name("v1.2", true), ("v1.2", ""));
}

#[test]
fn a_taken_name_gets_copy_numbers() {
    let scratch = Scratch::new("names");
    let dir = &scratch.0;

    assert_eq!(free_name(dir, "a.txt", false, false), dir.join("a.txt"));
    fs::write(dir.join("a.txt"), "x").unwrap();
    assert_eq!(
        free_name(dir, "a.txt", false, false),
        dir.join("a (copy).txt")
    );
    fs::write(dir.join("a (copy).txt"), "x").unwrap();
    assert_eq!(
        free_name(dir, "a.txt", false, true),
        dir.join("a (copy 2).txt")
    );

    assert_eq!(new_folder_path(dir), dir.join("New Folder"));
    fs::create_dir(dir.join("New Folder")).unwrap();
    assert_eq!(new_folder_path(dir), dir.join("New Folder 2"));
}

#[test]
fn bad_names_are_refused() {
    assert!(check_name("").is_err());
    assert!(check_name("  ").is_err());
    assert!(check_name("..").is_err());
    assert!(check_name("a/b").is_err());
    assert!(check_name("notes 2.txt").is_ok());
}

#[test]
fn copy_duplicate_and_move_never_overwrite() {
    let scratch = Scratch::new("copy");
    let dir = &scratch.0;
    let folder = dir.join("docs");
    let inner = folder.join("inner");

    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("x.txt"), "hello").unwrap();

    // A copy beside it.
    let twin = duplicate(&folder).unwrap();
    assert_eq!(twin, dir.join("docs (copy)"));
    assert_eq!(
        fs::read_to_string(twin.join("inner/x.txt")).unwrap(),
        "hello"
    );

    // Into another folder, where the name is free.
    let other = dir.join("other");
    fs::create_dir(&other).unwrap();
    let copied = copy_into(&folder, &other).unwrap();
    assert_eq!(copied, other.join("docs"));

    // A folder cannot go inside itself.
    assert!(copy_into(&folder, &inner).is_err());
    assert!(move_into(&folder, &inner).is_err());

    // Moving where the name is taken keeps both.
    let moved = move_into(&twin, &other).unwrap();
    assert_eq!(moved, other.join("docs (copy)"));
    assert!(!twin.exists());

    // Moving into its own folder changes nothing.
    assert_eq!(move_into(&folder, dir).unwrap(), folder);
}

#[test]
fn rename_and_delete() {
    let scratch = Scratch::new("rename");
    let dir = &scratch.0;
    let file = dir.join("old.txt");

    fs::write(&file, "x").unwrap();
    fs::write(dir.join("taken.txt"), "y").unwrap();

    assert!(
        rename(&file, "taken.txt")
            .unwrap_err()
            .contains("already exists")
    );
    assert!(rename(&file, "a/b").is_err());

    let renamed = rename(&file, " new.txt ").unwrap();
    assert_eq!(renamed, dir.join("new.txt"));
    assert!(!file.exists());

    let made = new_folder(dir).unwrap();
    fs::write(made.join("inside"), "z").unwrap();
    remove(&made).unwrap();
    remove(&renamed).unwrap();
    assert!(!made.exists() && !renamed.exists());
}

#[test]
fn archives_are_recognised() {
    assert!(is_archive("a.zip"));
    assert!(is_archive("b.TAR.GZ"));
    assert!(is_archive("c.7z"));
    assert!(!is_archive(".zip"));
    assert!(!is_archive("notes.txt"));
}
