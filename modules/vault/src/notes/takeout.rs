//! Notes from Google Keep, as Google Takeout exports them: one JSON file per note, and beside
//! them the pictures, drawings and recordings.

use super::{Check, Color, Note, NoteKind, Notes, Place, files};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_FILES: usize = 50_000;
/// What a picture or a recording may end with when it is not what its note says: Takeout writes
/// `.jpeg` in the note and calls the file `.jpg`.
const ENDINGS: [&str; 10] = [
    "jpg", "jpeg", "png", "gif", "webp", "3gp", "amr", "m4a", "aac", "mp4",
];

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct KeepNote {
    color: String,
    is_trashed: bool,
    is_pinned: bool,
    is_archived: bool,
    title: String,
    text_content: String,
    list_content: Vec<KeepCheck>,
    labels: Vec<KeepLabel>,
    /// Links Keep collected from the text.
    annotations: Vec<KeepLink>,
    /// Pictures, drawings and recordings: files beside this one.
    attachments: Vec<KeepFile>,
    created_timestamp_usec: Option<u64>,
    user_edited_timestamp_usec: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct KeepCheck {
    text: String,
    is_checked: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct KeepLabel {
    name: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct KeepLink {
    url: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct KeepFile {
    file_path: String,
    mimetype: String,
}

impl KeepFile {
    /// Whether it can be shown in the note.
    fn is_picture(&self) -> bool {
        [
            "image/jpeg",
            "image/jpg",
            "image/png",
            "image/gif",
            "image/webp",
        ]
        .contains(&self.mimetype.as_str())
    }

    /// What it is called when it is not shown.
    fn name(&self) -> &str {
        if self.mimetype.starts_with("audio/") {
            "Recording"
        } else if self.mimetype.starts_with("image/") {
            "Picture"
        } else {
            "File"
        }
    }

    /// Where it is in one of `folders`. A note names a file beside it, and never another one.
    fn find(&self, folders: &[PathBuf]) -> Option<PathBuf> {
        let name = Path::new(&self.file_path);

        if self.file_path.contains(['/', '\\', ':']) || name.file_name() != Some(name.as_os_str()) {
            return None;
        }

        let names = std::iter::once(name.to_path_buf())
            .chain(ENDINGS.iter().map(|ending| name.with_extension(ending)));

        names
            .flat_map(|name| folders.iter().map(move |folder| folder.join(&name)))
            // Not a link to somewhere else.
            .find(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()))
    }
}

/// A note, and what was attached to it.
struct Found {
    note: Note,
    files: Vec<KeepFile>,
}

/// What a Takeout folder held.
#[derive(Default)]
pub struct Takeout {
    found: Vec<Found>,
    /// Where the notes and their files are. A large export comes in several parts.
    folders: Vec<PathBuf>,
}

/// What became of an import.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Brought {
    pub added: usize,
    /// They were here already.
    pub known: usize,
    /// They were here without their pictures, and have them now.
    pub completed: usize,
    /// Pictures, drawings and recordings that are not in the folder, or could not be copied.
    pub lost: usize,
}

/// One exported note. `None` for JSON that is not a note.
fn parse(json: &[u8], now: u64) -> Option<Found> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;

    // `Labels.json` and other Takeout files have none of these.
    if value.get("textContent").is_none()
        && value.get("listContent").is_none()
        && value.get("userEditedTimestampUsec").is_none()
    {
        return None;
    }

    let keep: KeepNote = serde_json::from_value(value).ok()?;
    let seconds = |micros: Option<u64>| micros.filter(|at| *at > 0).map(|at| at / 1_000_000);
    let updated = seconds(keep.user_edited_timestamp_usec);
    let created = seconds(keep.created_timestamp_usec)
        .or(updated)
        .unwrap_or(now);
    let place = match (keep.is_trashed, keep.is_archived) {
        (true, _) => Place::Trash,
        (_, true) => Place::Archive,
        _ => Place::Notes,
    };
    let mut text = keep.text_content;

    for link in keep.annotations {
        if !link.url.is_empty() && !text.contains(&link.url) {
            if !text.is_empty() {
                text.push('\n');
            }

            text.push_str(&link.url);
        }
    }

    let note = Note {
        title: keep.title,
        text,
        checks: keep
            .list_content
            .into_iter()
            .map(|check| Check {
                text: check.text,
                done: check.is_checked,
            })
            .collect(),
        color: match keep.color.as_str() {
            "RED" => Color::Red,
            "ORANGE" => Color::Orange,
            "YELLOW" => Color::Yellow,
            "GREEN" => Color::Green,
            "TEAL" => Color::Teal,
            "BLUE" | "CERULEAN" => Color::Blue,
            "PURPLE" => Color::Purple,
            "PINK" => Color::Pink,
            "BROWN" => Color::Brown,
            "GRAY" => Color::Gray,
            _ => Color::Default,
        },
        labels: keep.labels.into_iter().map(|label| label.name).collect(),
        pinned: keep.is_pinned && place == Place::Notes,
        place,
        created,
        updated: updated.unwrap_or(created),
        trashed_at: (place == Place::Trash).then_some(now),
        ..Note::default()
    };

    Some(Found {
        note,
        files: keep.attachments,
    })
}

/// The folders with notes in `folder`: itself, its `Keep` or `Takeout/Keep`, or those of the parts
/// in it.
fn folders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let within = |folder: &Path| {
        ["Takeout/Keep", "Keep"]
            .into_iter()
            .map(|name| folder.join(name))
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>()
    };
    let mut found = within(folder);

    if found.is_empty() {
        for entry in fs::read_dir(folder)?.take(MAX_FILES) {
            let entry = entry?;

            if entry.file_type()?.is_dir() {
                found.extend(within(&entry.path()));
            }
        }

        found.sort();
    }

    if found.is_empty() {
        found.push(folder.to_path_buf());
    }

    Ok(found)
}

/// Read the notes in an unpacked Takeout: its `Keep` folder, or a folder that holds `Keep` or
/// `Takeout/Keep`, or several parts with those.
pub fn read(folder: &Path, now: u64) -> io::Result<Takeout> {
    let folders = folders(folder)?;
    let mut found = Vec::new();

    for folder in &folders {
        for entry in fs::read_dir(folder)?.take(MAX_FILES) {
            let path = entry?.path();
            let is_json = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));

            if !is_json || !fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE) {
                continue;
            }

            found.extend(
                parse(&fs::read(&path)?, now)
                    .filter(|found| !found.note.is_empty() || !found.files.is_empty()),
            );
        }
    }

    Ok(Takeout { found, folders })
}

/// Copy the file at `from` beside the notes. Its name comes from what is in it, so that the same
/// one is there once, however often it is imported.
fn copy(notes_file: &Path, from: &Path) -> io::Result<String> {
    if fs::metadata(from)?.len() > files::LARGEST {
        return Err(io::Error::other("the file is larger than 100 MB"));
    }

    let bytes = fs::read(from)?;
    let mut name = String::from("files/keep-");

    for byte in &Sha256::digest(&bytes)[..12] {
        let _ = write!(name, "{byte:02x}");
    }

    if let Some(ending) = from
        .file_name()
        .and_then(|name| files::ending(name.to_str()?))
    {
        name.push('.');
        name.push_str(&ending);
    }

    let to = files::find(notes_file, &name)
        .ok_or_else(|| io::Error::other("that name cannot be used"))?;

    if !to.exists() {
        crate::disk::replace_only(&to, &bytes)?;
    }

    Ok(name)
}

/// `note` as a document with `links` over its text, as Keep shows them.
fn with_files(note: &Note, links: &[String]) -> Note {
    let mut parts = links.to_vec();

    if !note.text.trim().is_empty() {
        parts.push(note.text.clone());
    }

    if !note.checks.is_empty() {
        let checks: Vec<String> = note
            .checks
            .iter()
            .map(|check| {
                let mark = if check.done { 'x' } else { ' ' };

                format!("- [{mark}] {}", check.text.replace('\n', " "))
            })
            .collect();

        parts.push(checks.join("\n"));
    }

    Note {
        kind: NoteKind::Document,
        text: parts.join("\n\n"),
        checks: Vec::new(),
        ..note.clone()
    }
}

impl Takeout {
    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// Put the notes with yours, and copy their files. This can take a while.
    pub fn bring(self, notes: &mut Notes) -> io::Result<Brought> {
        let mut brought = Brought::default();
        let mut ready = Vec::with_capacity(self.found.len());

        // First, so that no note names a picture that is not there.
        for Found { note, files } in self.found {
            let (mut links, mut names) = (Vec::new(), Vec::new());

            for file in &files {
                let copied = file
                    .find(&self.folders)
                    .and_then(|from| copy(notes.path(), &from).ok());
                let Some(name) = copied else {
                    brought.lost += 1;
                    continue;
                };

                links.push(if file.is_picture() {
                    format!("![]({name})")
                } else {
                    format!("[{}]({name})", file.name())
                });
                names.push(name);
            }

            let full = if links.is_empty() {
                note.clone()
            } else {
                with_files(&note, &links)
            };

            // Only a picture, and that is lost.
            if !full.is_empty() {
                ready.push((crate::new_id()?, note, full, names));
            }
        }

        let locked: Vec<String> = notes
            .all()
            .iter()
            .filter(|note| notes.is_locked(note))
            .map(|note| note.id.clone())
            .collect();

        notes.change(|notes| {
            for (id, plain, full, names) in ready {
                let same = |old: &Note, new: &Note| {
                    old.text == new.text && old.checks.len() == new.checks.len()
                };
                let known = notes.iter_mut().find(|old| {
                    old.created == plain.created
                        && old.title == plain.title
                        && (same(old, &plain)
                            || same(old, &full)
                            // Written in since.
                            || names.iter().any(|name| old.text.contains(name.as_str())))
                });

                match known {
                    // It came before Aujar took the files along.
                    Some(old)
                        if !names.is_empty() && same(old, &plain) && !locked.contains(&old.id) =>
                    {
                        old.kind = full.kind;
                        old.text = full.text;
                        old.checks = full.checks;
                        brought.completed += 1;
                    }
                    Some(_) => brought.known += 1,
                    None => {
                        notes.push(Note { id, ..full });
                        brought.added += 1;
                    }
                }
            }

            brought
        })
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_unpacked_takeout() {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().join("Takeout/Keep");

        fs::create_dir_all(&keep).unwrap();
        fs::write(
            keep.join("shopping.json"),
            r#"{"color":"GREEN","isTrashed":false,"isPinned":true,"isArchived":false,
                "listContent":[{"textHtml":"<p>Rice</p>","text":"Rice","isChecked":true},
                               {"text":"Oil","isChecked":false}],
                "title":"Shopping","userEditedTimestampUsec":1700000100000000,
                "createdTimestampUsec":1700000000000000,"labels":[{"name":"Home"}]}"#,
        )
        .unwrap();
        fs::write(
            keep.join("link.json"),
            r#"{"color":"DEFAULT","isTrashed":false,"isPinned":true,"isArchived":true,
                "textContent":"read this","title":"",
                "annotations":[{"url":"https://example.com/a","source":"WEBLINK"}],
                "attachments":[{"filePath":"a.jpg","mimetype":"image/jpeg"}],
                "userEditedTimestampUsec":1700000100000000}"#,
        )
        .unwrap();
        fs::write(keep.join("Labels.json"), r#"{"labels":[{"name":"Home"}]}"#).unwrap();
        fs::write(keep.join("shopping.html"), "<html>").unwrap();

        // From the folder above and from the notes' own folder.
        for folder in [dir.path(), &keep] {
            let mut found = read(folder, 5).unwrap().found;

            found.sort_by(|a, b| b.note.title.cmp(&a.note.title));
            assert_eq!(found.len(), 2);
            assert_eq!(found[1].files.len(), 1);

            let shopping = &found[0].note;
            assert_eq!((shopping.color, shopping.pinned), (Color::Green, true));
            assert_eq!(shopping.checks.len(), 2);
            assert!(shopping.checks[0].done);
            assert_eq!(shopping.labels, ["Home"]);
            assert_eq!(
                (shopping.created, shopping.updated),
                (1_700_000_000, 1_700_000_100)
            );

            let link = &found[1].note;
            assert_eq!((link.place, link.pinned), (Place::Archive, false));
            assert_eq!(link.text, "read this\nhttps://example.com/a");
        }
    }

    fn keep_note(title: &str, more: &str) -> String {
        format!(
            r#"{{"title":"{title}","textContent":"","createdTimestampUsec":1700000000000000,{more}}}"#
        )
    }

    #[test]
    fn files_come_along_once() {
        let dir = tempfile::tempdir().unwrap();
        // An export in two parts.
        let first = dir.path().join("in/one/Takeout/Keep");
        let second = dir.path().join("in/two/Takeout/Keep");

        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(
            first.join("a.json"),
            keep_note(
                "Trip",
                r#""listContent":[{"text":"Pack","isChecked":true}],"attachments":[
                    {"filePath":"a.jpeg","mimetype":"image/jpeg"},
                    {"filePath":"b.3gp","mimetype":"audio/3gpp"},
                    {"filePath":"gone.png","mimetype":"image/png"}]"#,
            ),
        )
        .unwrap();
        // Nothing but a picture.
        fs::write(
            first.join("c.json"),
            keep_note(
                "",
                r#""attachments":[{"filePath":"c.png","mimetype":"image/png"}]"#,
            ),
        )
        .unwrap();
        fs::write(first.join("a.jpg"), b"photo").unwrap();
        fs::write(second.join("b.3gp"), b"sound").unwrap();
        fs::write(second.join("c.png"), b"photo 2").unwrap();

        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let bring = |notes: &mut Notes| {
            read(&dir.path().join("in"), 5)
                .unwrap()
                .bring(notes)
                .unwrap()
        };

        assert_eq!(
            bring(&mut notes),
            Brought {
                added: 2,
                lost: 1,
                ..Brought::default()
            }
        );

        let trip = notes
            .all()
            .iter()
            .find(|note| note.title == "Trip")
            .unwrap();
        let id = trip.id.clone();
        let lines: Vec<&str> = trip.text.split("\n\n").collect();

        assert_eq!(trip.kind, NoteKind::Document);
        assert!(lines[0].starts_with("![](files/keep-") && lines[0].ends_with(".jpg)"));
        assert!(lines[1].starts_with("[Recording](files/keep-") && lines[1].ends_with(".3gp)"));
        assert_eq!(lines[2], "- [x] Pack");

        let path = lines[0].trim_start_matches("![](").trim_end_matches(')');
        assert_eq!(
            fs::read(files::find(notes.path(), path).unwrap()).unwrap(),
            b"photo"
        );

        // Again, also after writing in it.
        notes
            .edit(&id, None, |note| note.text.push_str("\n\nMore"))
            .unwrap();

        let again = bring(&mut notes);

        assert_eq!((again.added, again.known, again.completed), (0, 2, 0));
        assert_eq!(notes.all().len(), 2);
    }

    #[test]
    fn a_note_that_came_without_its_pictures_gets_them() {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().join("Keep");

        fs::create_dir_all(&keep).unwrap();
        fs::write(
            keep.join("a.json"),
            keep_note(
                "Trip",
                r#""labels":[],"attachments":[{"filePath":"a.png","mimetype":"image/png"}]"#,
            ),
        )
        .unwrap();

        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let first = read(dir.path(), 5).unwrap().bring(&mut notes).unwrap();

        assert_eq!((first.added, first.lost), (1, 1));
        fs::write(keep.join("a.png"), b"photo").unwrap();

        let then = read(dir.path(), 5).unwrap().bring(&mut notes).unwrap();

        assert_eq!((then.added, then.completed, then.lost), (0, 1, 0));
        assert_eq!(notes.all().len(), 1);
        assert!(notes.all()[0].text.starts_with("![](files/keep-"));
    }

    #[test]
    fn a_note_reaches_only_files_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().join("Keep");

        fs::create_dir_all(&keep).unwrap();
        fs::write(dir.path().join("secret.png"), b"x").unwrap();

        let find = |path: &str| {
            KeepFile {
                file_path: path.to_owned(),
                mimetype: "image/png".to_owned(),
            }
            .find(std::slice::from_ref(&keep))
        };

        for path in [
            "../secret.png",
            "",
            "..",
            &dir.path().join("secret.png").to_string_lossy(),
        ] {
            assert_eq!(find(path), None, "{path}");
        }

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("secret.png"), keep.join("l.png")).unwrap();
            assert_eq!(find("l.png"), None);
        }
    }
}

// endregion: --- Tests
