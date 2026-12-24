//! A copy of the notes as Markdown files in a folder that something else carries elsewhere:
//! Dropbox, Google Drive, Nextcloud, Syncthing. One way only: notes are never changed from
//! there. A file someone else changed there, or put there, is never written over or deleted.

use super::{Note, NoteKind, Place, files, library};
use crate::disk;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
};

/// The folder made in the one that was chosen.
pub const NAME: &str = "Aujar Notes";
/// What was written there, so that only that is touched again.
const LIST: &str = ".aujar-copy.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Written {
    /// Each file's path, and what was in it.
    files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub written: usize,
    pub removed: usize,
    /// Changed there by someone else, and left alone.
    pub kept: usize,
}

fn stamp(bytes: &[u8]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;

    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }

    format!("{}-{hash:016x}", bytes.len())
}

/// What a note is written as.
fn text(note: &Note, depth: usize) -> (String, &'static str) {
    if note.kind == NoteKind::Board {
        return (note.text.clone(), "excalidraw");
    }

    // The pictures are beside the folders.
    let up = "../".repeat(depth);
    let text = library::markdown(note).replace("](files/", &format!("]({up}files/"));

    (text, "md")
}

/// Every file there should be: its path, and where its bytes come from.
fn wanted(notes_file: &Path, notes: &[Note]) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    // Not every system tells `Trip.md` from `trip.md`.
    let mut taken = HashSet::new();

    for note in notes.iter().filter(|note| note.place != Place::Trash) {
        let folders: Vec<String> = note
            .folder
            .split('/')
            .map(library::file_name)
            .filter(|name| !name.is_empty())
            .collect();
        let (text, ending) = text(note, folders.len());
        let name = library::file_name(note.heading());
        let name = if name.is_empty() { "Untitled" } else { &name };
        let folder: String = folders.iter().map(|name| format!("{name}/")).collect();
        let path = (1..)
            .map(|number| match number {
                1 => format!("{folder}{name}.{ending}"),
                number => format!("{folder}{name} {number}.{ending}"),
            })
            .find(|path| taken.insert(path.to_lowercase()))
            .unwrap_or_default();

        for word in note.text.split("files/").skip(1) {
            let name: String = word
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || ".-_".contains(*c))
                .collect();
            let known = format!("files/{name}");

            if !out.contains_key(&known)
                && let Some(bytes) =
                    files::find(notes_file, &known).and_then(|file| fs::read(file).ok())
            {
                out.insert(known, bytes);
            }
        }

        out.insert(path, text.into_bytes());
    }

    out
}

/// The file `path` in `folder`; `None` for one that would be somewhere else.
fn inside(folder: &Path, path: &str) -> Option<PathBuf> {
    let path = Path::new(path);

    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then(|| folder.join(path))
}

/// Bring the copy in `chosen` up to date.
pub fn run(notes_file: &Path, notes: &[Note], chosen: &Path) -> io::Result<Counts> {
    // The folder is gone when its drive is not there: do not make another one.
    if !chosen.is_dir() {
        return Err(io::Error::other(format!(
            "{} is not there",
            chosen.display()
        )));
    }

    let folder = chosen.join(NAME);
    let list = folder.join(LIST);
    let mut known: Written = match fs::read(&list) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Written::default(),
        Err(error) => return Err(error),
    };
    let wanted = wanted(notes_file, notes);
    let mut counts = Counts::default();

    for (path, bytes) in &wanted {
        let Some(file) = inside(&folder, path) else {
            continue;
        };
        let new = stamp(bytes);
        let there = match fs::read(&file) {
            Ok(there) => Some(stamp(&there)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };

        match there {
            Some(there) if there == new => {}
            Some(there) if known.files.get(path) != Some(&there) => {
                counts.kept += 1;
                continue;
            }
            _ => {
                disk::replace_only(&file, bytes)?;
                counts.written += 1;
            }
        }

        known.files.insert(path.clone(), new);
    }

    let gone: Vec<String> = known
        .files
        .keys()
        .filter(|path| !wanted.contains_key(*path))
        .cloned()
        .collect();

    for path in gone {
        let old = known.files.remove(&path);
        let Some(file) = inside(&folder, &path) else {
            continue;
        };

        if fs::read(&file).is_ok_and(|bytes| Some(stamp(&bytes)) == old) {
            fs::remove_file(&file)?;
            counts.removed += 1;

            // Folders that are empty now; one with anything in it stays.
            for around in file.ancestors().skip(1).take_while(|dir| *dir != folder) {
                if fs::remove_dir(around).is_err() {
                    break;
                }
            }
        }
    }

    if counts.written + counts.removed > 0 || !list.exists() {
        disk::replace_only(&list, &serde_json::to_vec_pretty(&known)?)?;
    }

    Ok(counts)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, folder: &str, text: &str) -> Note {
        Note {
            title: title.to_owned(),
            folder: folder.to_owned(),
            text: text.to_owned(),
            ..Note::default()
        }
    }

    #[test]
    fn the_copy_follows_the_notes_and_leaves_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let notes_file = dir.path().join("notes.json");
        let cloud = dir.path().join("cloud");
        let copy = cloud.join(NAME);

        assert!(run(&notes_file, &[], &cloud).is_err(), "no such folder");
        fs::create_dir(&cloud).unwrap();

        let picture = files::keep(&notes_file, "a.png", b"png").unwrap();
        let mut notes = vec![
            note("Trip", "Work/2026", &format!("![]({picture})")),
            note("Milk", "", "two"),
        ];
        let first = run(&notes_file, &notes, &cloud).unwrap();

        assert_eq!((first.written, first.removed, first.kept), (3, 0, 0));
        assert!(copy.join(&picture).exists());
        assert!(
            fs::read_to_string(copy.join("Work/2026/Trip.md"))
                .unwrap()
                .contains(&format!("](../../{picture})"))
        );
        assert_eq!(run(&notes_file, &notes, &cloud).unwrap(), Counts::default());

        // Someone else's words there are never lost.
        fs::write(copy.join("Milk.md"), "three, please").unwrap();
        fs::write(copy.join("Work/mine.txt"), "mine").unwrap();
        notes[1].text = "four".to_owned();
        assert_eq!(run(&notes_file, &notes, &cloud).unwrap().kept, 1);
        assert_eq!(
            fs::read_to_string(copy.join("Milk.md")).unwrap(),
            "three, please"
        );

        // Deleted here, deleted there; but not what was changed or is not ours.
        assert_eq!(run(&notes_file, &[], &cloud).unwrap().removed, 2);
        assert!(!copy.join("Work/2026").exists());
        assert!(copy.join("Milk.md").exists() && copy.join("Work/mine.txt").exists());
    }

    #[test]
    fn a_list_from_elsewhere_reaches_no_other_file() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join(NAME);
        let other = dir.path().join("other.txt");

        fs::create_dir(&copy).unwrap();
        fs::write(&other, "x").unwrap();
        fs::write(
            copy.join(LIST),
            format!("{{\"files\":{{\"../other.txt\":\"{}\"}}}}", stamp(b"x")),
        )
        .unwrap();
        run(&dir.path().join("notes.json"), &[], dir.path()).unwrap();
        assert!(other.exists());
    }
}

// endregion: --- Tests
