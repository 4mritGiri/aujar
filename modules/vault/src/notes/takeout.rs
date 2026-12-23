//! Notes from Google Keep, as Google Takeout exports them: one JSON file per note.

use super::{Check, Color, Note, Place};
use serde::Deserialize;
use std::{fs, io, path::Path};

const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_FILES: usize = 50_000;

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
    attachments: Vec<serde::de::IgnoredAny>,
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

/// What a Takeout folder held.
#[derive(Debug, Default)]
pub struct Takeout {
    pub notes: Vec<Note>,
    /// Notes with pictures, drawings or recordings, which stay in the Takeout folder.
    pub with_attachments: usize,
}

/// One exported note, and whether it had attachments. `None` for JSON that is not a note.
fn parse(json: &[u8], now: u64) -> Option<(Note, bool)> {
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

    Some((note, !keep.attachments.is_empty()))
}

/// Read the notes in an unpacked Takeout: its `Keep` folder, or a folder that holds
/// `Keep` or `Takeout/Keep`.
pub fn read(folder: &Path, now: u64) -> io::Result<Takeout> {
    let inner = ["Takeout/Keep", "Keep"]
        .iter()
        .map(|name| folder.join(name))
        .find(|path| path.is_dir());
    let mut takeout = Takeout::default();

    for entry in fs::read_dir(inner.as_deref().unwrap_or(folder))?.take(MAX_FILES) {
        let path = entry?.path();
        let is_json = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));

        if !is_json || !fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE) {
            continue;
        }

        if let Some((note, attachments)) = parse(&fs::read(&path)?, now) {
            takeout.with_attachments += usize::from(attachments);

            if !note.is_empty() {
                takeout.notes.push(note);
            }
        }
    }

    Ok(takeout)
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
            let mut takeout = read(folder, 5).unwrap();

            takeout.notes.sort_by(|a, b| b.title.cmp(&a.title));
            assert_eq!((takeout.notes.len(), takeout.with_attachments), (2, 1));

            let shopping = &takeout.notes[0];
            assert_eq!((shopping.color, shopping.pinned), (Color::Green, true));
            assert_eq!(shopping.checks.len(), 2);
            assert!(shopping.checks[0].done);
            assert_eq!(shopping.labels, ["Home"]);
            assert_eq!(
                (shopping.created, shopping.updated),
                (1_700_000_000, 1_700_000_100)
            );

            let link = &takeout.notes[1];
            assert_eq!((link.place, link.pinned), (Place::Archive, false));
            assert_eq!(link.text, "read this\nhttps://example.com/a");
        }
    }
}

// endregion: --- Tests
