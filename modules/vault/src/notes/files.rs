//! Pictures and other files in notes: copies, in a folder beside the notes file. A note names
//! one as `files/<name>`.

use super::Note;
use crate::{disk, new_id};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

/// The largest file kept.
pub const LARGEST: u64 = 100 * 1024 * 1024;
/// A file no note names is deleted only when it is older: it may be in a note just being typed.
const YOUNG: Duration = Duration::from_secs(86_400);

pub fn folder(notes_file: &Path) -> PathBuf {
    notes_file.with_file_name("files")
}

/// The file on disk that a note calls `path`; `None` for one that is not in the folder.
pub fn find(notes_file: &Path, path: &str) -> Option<PathBuf> {
    let name = path.strip_prefix("files/")?;
    // A note from somewhere else must not reach other files.
    let plain = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':']);

    plain.then(|| folder(notes_file).join(name))
}

/// The files `text` names, each as `files/<name>`.
pub(super) fn named(text: &str) -> impl Iterator<Item = String> {
    text.split("files/").skip(1).map(|rest| {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || ".-_".contains(*c))
            .collect();

        format!("files/{name}")
    })
}

/// The ending of a file name, when it is a plain one.
pub(super) fn ending(name: &str) -> Option<String> {
    let (_, ending) = name.rsplit_once('.')?;

    (1..=8).contains(&ending.len()).then_some(())?;
    ending
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric())
        .then(|| ending.to_lowercase())
}

/// Keep `bytes`; returns what a note calls them. `name` gives the ending.
pub fn keep(notes_file: &Path, name: &str, bytes: &[u8]) -> io::Result<String> {
    if bytes.len() as u64 > LARGEST {
        return Err(io::Error::other("the file is larger than 100 MB"));
    }

    let ending = ending(name).map_or_else(String::new, |ending| format!(".{ending}"));
    let name = format!("{}{ending}", new_id()?);

    disk::replace_only(&folder(notes_file).join(&name), bytes)?;
    Ok(format!("files/{name}"))
}

/// Keep a copy of the file at `path`.
pub fn keep_file(notes_file: &Path, path: &Path) -> io::Result<String> {
    let meta = fs::metadata(path)?;

    if !meta.is_file() {
        return Err(io::Error::other("that is not a file"));
    }

    // Before reading it all.
    if meta.len() > LARGEST {
        return Err(io::Error::other("the file is larger than 100 MB"));
    }

    let name = path.file_name().unwrap_or_default().to_string_lossy();

    keep(notes_file, &name, &fs::read(path)?)
}

/// Delete the files that no note and no earlier version of one names any more.
pub fn prune(notes_file: &Path, notes: &[Note]) {
    let Ok(files) = fs::read_dir(folder(notes_file)) else {
        return;
    };
    let mut texts: Vec<String> = notes
        .iter()
        .map(|note| note.text.clone())
        .chain(notes.iter().flat_map(Note::files))
        .collect();

    if let Ok(versions) = fs::read_dir(super::history::folder(notes_file)) {
        for version in versions.flatten() {
            match fs::read_to_string(version.path()) {
                Ok(text) => texts.push(text),
                // Not known what it names: delete nothing.
                Err(_) => return,
            }
        }
    }

    for file in files.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let old = file
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > YOUNG));

        if old && !texts.iter().any(|text| text.contains(&name)) {
            let _ = fs::remove_file(file.path());
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_kept_beside_the_notes() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes.json");
        let path = keep(&notes, "My Photo.PNG", b"abc").unwrap();

        assert!(path.starts_with("files/") && path.ends_with(".png"));
        assert_eq!(fs::read(find(&notes, &path).unwrap()).unwrap(), b"abc");

        for odd in [
            "files/../notes.json",
            "files/",
            "files/.x",
            "/etc/passwd",
            "files/a/b",
        ] {
            assert_eq!(find(&notes, odd), None, "{odd}");
        }

        // `name.x/y` has no ending to take over.
        assert!(!keep(&notes, "a.b/c", b"").unwrap().contains('.'));
    }

    #[test]
    fn only_old_files_that_nothing_names_go() {
        let dir = tempfile::tempdir().unwrap();
        let notes = dir.path().join("notes.json");
        let old = std::time::SystemTime::now() - 3 * YOUNG;
        let [named, unnamed, shelved, young] = [0; 4].map(|_| keep(&notes, "a.png", b"x").unwrap());

        for path in [&named, &unnamed, &shelved] {
            fs::File::options()
                .write(true)
                .open(find(&notes, path).unwrap())
                .unwrap()
                .set_modified(old)
                .unwrap();
        }

        prune(
            &notes,
            &[Note {
                text: format!("![]({named})"),
                gathered: vec![super::super::Clip::file(&shelved, "", "", 1).unwrap()],
                ..Note::default()
            }],
        );

        let there = |path: &str| find(&notes, path).unwrap().exists();

        assert!(there(&named) && !there(&unnamed));
        assert!(there(&shelved) && there(&young));
    }
}

// endregion: --- Tests
