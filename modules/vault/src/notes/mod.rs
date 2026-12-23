//! Notes and checklists, like Google Keep's: colors, labels, pins, an archive, a trash that
//! empties itself, and reminders. One JSON file, readable by its owner only, not encrypted.

pub mod sketch;
pub mod stash;
pub mod takeout;

use crate::{disk, new_id};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

const DAY: u64 = 86_400;
/// How long a deleted note can still be restored.
pub const TRASH_DAYS: u64 = 7;
/// The largest notes file read.
const MAX_FILE: u64 = 128 * 1024 * 1024;

/// A note's background, with Keep's color names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    #[default]
    Default,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Brown,
    Gray,
}

impl Color {
    pub const ALL: [Self; 11] = [
        Self::Default,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Brown,
        Self::Gray,
    ];

    /// `None` for the default (the theme's own card color).
    pub fn rgb(self) -> Option<u32> {
        Some(match self {
            Self::Default => return None,
            Self::Red => 0xE0_5A_4F,
            Self::Orange => 0xE0_8A_3C,
            Self::Yellow => 0xD9_B4_3A,
            Self::Green => 0x5F_A8_5A,
            Self::Teal => 0x3F_A3_96,
            Self::Blue => 0x4C_8F_D6,
            Self::Purple => 0x8E_6F_D1,
            Self::Pink => 0xD0_6A_9C,
            Self::Brown => 0x9A_7B_5F,
            Self::Gray => 0x8A_90_98,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "No color",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Brown => "Brown",
            Self::Gray => "Gray",
        }
    }
}

/// One line of a checklist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    pub text: String,
    pub done: bool,
}

/// What a note is written on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    Plain,
    Ruled,
    Dots,
}

impl Paper {
    pub fn next(self) -> Self {
        match self {
            Self::Plain => Self::Ruled,
            Self::Ruled => Self::Dots,
            Self::Dots => Self::Plain,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Ruled => "ruled",
            Self::Dots => "dots",
        }
    }
}

/// Where a note is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    #[default]
    Notes,
    Archive,
    Trash,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub text: String,
    /// The checklist, shown under the text.
    pub checks: Vec<Check>,
    pub color: Color,
    pub labels: Vec<String>,
    pub pinned: bool,
    pub place: Place,
    /// When to remind, in seconds since the Unix epoch.
    pub remind_at: Option<u64>,
    pub created: u64,
    pub updated: u64,
    /// When it went to the trash.
    pub trashed_at: Option<u64>,
    pub paper: Paper,
    pub sketch: Option<sketch::Sketch>,
}

impl Note {
    /// A note from one piece of text.
    ///
    /// `#home` in it labels the note. Labels at the end leave the text; `#1` stays a number.
    pub fn from_text(text: &str) -> Self {
        let mut text = text.trim();
        let mut labels: Vec<String> = Vec::new();

        for label in text.split_whitespace().filter_map(hash_label) {
            if !labels
                .iter()
                .any(|known| known.to_lowercase() == label.to_lowercase())
            {
                labels.push(label.to_owned());
            }
        }

        while let Some(at) = text.rfind(char::is_whitespace)
            && hash_label(text[at..].trim_start()).is_some()
        {
            text = text[..at].trim_end();
        }

        Self {
            text: text.to_owned(),
            labels,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty()
            && self.text.trim().is_empty()
            && self.checks.iter().all(|check| check.text.trim().is_empty())
            && self.sketch.as_ref().is_none_or(sketch::Sketch::is_empty)
    }

    /// The titles this note links to, written `[[title]]`.
    pub fn links(&self) -> Vec<&str> {
        std::iter::once(self.text.as_str())
            .chain(self.checks.iter().map(|check| check.text.as_str()))
            .flat_map(links)
            .collect()
    }

    /// Whether it links to `title`.
    pub fn links_to(&self, title: &str) -> bool {
        let title = title.trim().to_lowercase();

        !title.is_empty() && self.links().iter().any(|link| link.to_lowercase() == title)
    }

    /// What to call it in a list: the title, else its first line of text.
    pub fn heading(&self) -> &str {
        std::iter::once(self.title.as_str())
            .chain(self.text.lines())
            .chain(self.checks.iter().map(|check| check.text.as_str()))
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("Empty note")
    }

    /// The whole note as text, checklist included (what "copy" gives).
    pub fn plain_text(&self) -> String {
        let mut parts = Vec::new();

        for part in [self.title.trim(), self.text.trim()] {
            if !part.is_empty() {
                parts.push(part.to_owned());
            }
        }

        for check in &self.checks {
            let mark = if check.done { 'x' } else { ' ' };

            parts.push(format!("[{mark}] {}", check.text));
        }

        parts.join("\n")
    }

    /// Whether every word of `query` is somewhere in the note. `#work` looks at labels only.
    pub fn matches(&self, query: &str) -> bool {
        let text = self.plain_text().to_lowercase();
        let labels: Vec<String> = self.labels.iter().map(|l| l.to_lowercase()).collect();

        query.to_lowercase().split_whitespace().all(|word| {
            match word.strip_prefix('#').filter(|label| !label.is_empty()) {
                Some(label) => labels.iter().any(|name| name.starts_with(label)),
                None => text.contains(word) || labels.iter().any(|name| name.contains(word)),
            }
        })
    }
}

/// The titles in `[[title]]` in `text`.
pub fn links(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|line| {
        line.split("[[").skip(1).filter_map(|rest| {
            let (title, _) = rest.split_once("]]")?;
            let title = title.trim();

            (!title.is_empty()).then_some(title)
        })
    })
}

/// The label in `#label`.
fn hash_label(word: &str) -> Option<&str> {
    word.strip_prefix('#').filter(|label| {
        label.starts_with(char::is_alphabetic) && !label.contains(['#', '/', '(', ')', ';'])
    })
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    notes: Vec<Note>,
}

/// The notes on disk. The launcher, its window and the `aujar` command can all have them open:
/// every change starts from what is on disk now.
#[derive(Debug, Default)]
pub struct Notes {
    path: PathBuf,
    notes: Vec<Note>,
    seen: Option<(SystemTime, u64)>,
}

impl Notes {
    /// Open the notes at `path` (none yet if there is no file). A file that cannot be read is
    /// an error, never an empty list that the next save would write over it.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut notes = Self {
            path: path.to_path_buf(),
            ..Self::default()
        };

        notes.refresh()?;
        Ok(notes)
    }

    fn stamp(&self) -> Option<(SystemTime, u64)> {
        let meta = fs::metadata(&self.path).ok()?;

        Some((meta.modified().ok()?, meta.len()))
    }

    /// Read the file again if something else changed it. Returns whether it did.
    pub fn refresh(&mut self) -> io::Result<bool> {
        let stamp = self.stamp();

        if stamp == self.seen {
            return Ok(false);
        }

        let notes = match fs::metadata(&self.path) {
            Ok(meta) if meta.len() > MAX_FILE => {
                return Err(io::Error::other("the notes file is too large"));
            }
            Ok(_) => {
                let file: File = serde_json::from_slice(&fs::read(&self.path)?)?;

                file.notes
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };

        self.notes = notes;
        self.seen = stamp;
        Ok(true)
    }

    /// Change the notes and save them. In memory they change only if saving worked.
    fn change<T>(&mut self, change: impl FnOnce(&mut Vec<Note>) -> T) -> io::Result<T> {
        self.refresh()?;

        let mut file = File {
            notes: self.notes.clone(),
        };
        let result = change(&mut file.notes);

        // Pinned first, then the newest edit.
        file.notes
            .sort_by_key(|note| (!note.pinned, std::cmp::Reverse(note.updated)));

        if file.notes != self.notes {
            disk::replace(&self.path, &serde_json::to_vec_pretty(&file)?)?;
            self.notes = file.notes;
            self.seen = self.stamp();
        }

        Ok(result)
    }

    /// Every note, pinned ones first, then by last edit.
    pub fn all(&self) -> &[Note] {
        &self.notes
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    /// The notes in `place` that match `query`.
    pub fn search(&self, place: Place, query: &str) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|note| note.place == place && note.matches(query))
            .collect()
    }

    /// Every label in use, sorted.
    pub fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = self
            .notes
            .iter()
            .filter(|note| note.place != Place::Trash)
            .flat_map(|note| note.labels.iter().cloned())
            .collect();

        labels.sort_by_key(|label| label.to_lowercase());
        labels.dedup();
        labels
    }

    /// Add a note; returns its id.
    pub fn add(&mut self, mut note: Note, now: u64) -> io::Result<String> {
        let id = new_id()?;

        note.id.clone_from(&id);
        note.created = now;
        note.updated = now;
        self.change(|notes| notes.push(note))?;
        Ok(id)
    }

    /// Change one note. `edited` moves it to the top as the newest; pinning or archiving does
    /// not. Returns whether it still exists.
    pub fn edit(
        &mut self,
        id: &str,
        edited: Option<u64>,
        edit: impl FnOnce(&mut Note),
    ) -> io::Result<bool> {
        self.change(|notes| {
            let Some(note) = notes.iter_mut().find(|note| note.id == id) else {
                return false;
            };
            let before = note.clone();

            edit(note);

            if let Some(now) = edited
                && *note != before
            {
                note.updated = now;
            }

            true
        })
    }

    /// Put a note in the notes, the archive or the trash.
    pub fn move_to(&mut self, id: &str, place: Place, now: u64) -> io::Result<bool> {
        self.edit(id, None, |note| {
            note.place = place;
            note.trashed_at = (place == Place::Trash).then_some(now);

            if place != Place::Notes {
                note.pinned = false;
            }
        })
    }

    /// Delete a note for good, from the copy of the last save too.
    pub fn remove(&mut self, id: &str) -> io::Result<()> {
        self.change(|notes| notes.retain(|note| note.id != id))?;
        self.drop_backup();
        Ok(())
    }

    /// Delete everything in the trash for good.
    pub fn empty_trash(&mut self) -> io::Result<()> {
        self.change(|notes| notes.retain(|note| note.place != Place::Trash))?;
        self.drop_backup();
        Ok(())
    }

    fn drop_backup(&self) {
        let _ = fs::remove_file(disk::backup_path(&self.path));
    }

    /// Delete what has been in the trash for [`TRASH_DAYS`].
    pub fn sweep(&mut self, now: u64) -> io::Result<()> {
        let old = |note: &Note| {
            note.place == Place::Trash
                && note
                    .trashed_at
                    .is_some_and(|at| now.saturating_sub(at) >= TRASH_DAYS * DAY)
        };

        if self.notes.iter().any(old) {
            self.change(|notes| notes.retain(|note| !old(note)))?;
            self.drop_backup();
        }

        Ok(())
    }

    /// The notes whose reminder has come, each once: their reminders are cleared.
    pub fn take_due(&mut self, now: u64) -> io::Result<Vec<Note>> {
        let due =
            |note: &Note| note.place != Place::Trash && note.remind_at.is_some_and(|at| at <= now);

        if !self.notes.iter().any(due) {
            return Ok(Vec::new());
        }

        self.change(|notes| {
            let mut found = Vec::new();

            for note in notes.iter_mut().filter(|note| due(note)) {
                found.push(note.clone());
                note.remind_at = None;
            }

            found
        })
    }

    /// Add notes from elsewhere with their own dates, leaving out those already here.
    /// Returns how many were added and how many left out.
    pub fn import(&mut self, new: Vec<Note>) -> io::Result<(usize, usize)> {
        let mut ids = Vec::with_capacity(new.len());

        for _ in &new {
            ids.push(new_id()?);
        }

        self.change(|notes| {
            let (mut added, mut skipped) = (0, 0);

            for (mut note, id) in new.into_iter().zip(ids) {
                let known = notes.iter().any(|old| {
                    old.created == note.created
                        && old.title == note.title
                        && old.text == note.text
                        && old.checks.len() == note.checks.len()
                });

                if known {
                    skipped += 1;
                } else {
                    note.id = id;
                    notes.push(note);
                    added += 1;
                }
            }

            (added, skipped)
        })
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, text: &str) -> Note {
        Note {
            title: title.to_owned(),
            text: text.to_owned(),
            ..Note::default()
        }
    }

    fn titles(notes: &[&Note]) -> Vec<String> {
        notes.iter().map(|note| note.title.clone()).collect()
    }

    #[test]
    fn notes_are_kept_pinned_first_and_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();
        let old = notes.add(note("old", ""), 1).unwrap();

        notes.add(note("new", ""), 2).unwrap();
        assert_eq!(titles(&notes.search(Place::Notes, "")), ["new", "old"]);

        notes.edit(&old, None, |note| note.pinned = true).unwrap();
        let notes = Notes::open(&path).unwrap();
        assert_eq!(titles(&notes.search(Place::Notes, "")), ["old", "new"]);
        // Pinning is not an edit.
        assert_eq!(notes.get(&old).unwrap().updated, 1);
    }

    #[test]
    fn two_programs_do_not_undo_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut window = Notes::open(&path).unwrap();
        let mut command = Notes::open(&path).unwrap();

        window.add(note("from the window", ""), 1).unwrap();
        command.add(note("from the command", ""), 2).unwrap();
        window.add(note("again", ""), 3).unwrap();

        assert_eq!(Notes::open(&path).unwrap().all().len(), 3);
    }

    #[test]
    fn a_damaged_file_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();

        notes.add(note("a", ""), 1).unwrap();
        fs::write(&path, "{ half").unwrap();

        assert!(Notes::open(&path).is_err());
        assert!(notes.add(note("b", ""), 2).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ half");
    }

    #[test]
    fn search_reads_everything_and_labels() {
        let mut shopping = note("Shopping", "for Dashain");
        shopping.checks = vec![Check {
            text: "Marigold garland".to_owned(),
            done: true,
        }];
        shopping.labels = vec!["Home".to_owned()];

        assert!(shopping.matches("marigold shop"));
        assert!(shopping.matches("#ho dashain"));
        assert!(!shopping.matches("#dashain"));
        assert!(shopping.matches(""));
        assert_eq!(
            shopping.plain_text(),
            "Shopping\nfor Dashain\n[x] Marigold garland"
        );
    }

    #[test]
    fn links_are_read_from_the_text_and_the_checklist() {
        let mut trip = note(
            "Trip",
            "See [[Fewa Mail]] and [[ himal bank ]], not [[]] or [[open",
        );

        trip.checks.push(Check {
            text: "Ask [[Maya]]".to_owned(),
            done: false,
        });

        assert_eq!(trip.links(), ["Fewa Mail", "himal bank", "Maya"]);
        assert!(trip.links_to("Himal Bank"));
        assert!(!trip.links_to("Himal"));
        assert!(!trip.links_to(""));
    }

    #[test]
    fn notes_from_before_sketches_still_open() {
        let old: Note = serde_json::from_str(r#"{"id":"1","title":"old"}"#).unwrap();

        assert_eq!(old.paper, Paper::Plain);
        assert!(old.sketch.is_none());
        assert!(!old.is_empty());
    }

    #[test]
    fn hash_words_label_a_quick_note() {
        let note = Note::from_text(" buy #milk for tea #home #घर #Home ");

        assert_eq!(note.text, "buy #milk for tea");
        assert_eq!(note.labels, ["milk", "home", "घर"]);

        let plain = Note::from_text("fix issue #12");

        assert_eq!(plain.text, "fix issue #12");
        assert!(plain.labels.is_empty());
        assert_eq!(Note::from_text("#home").text, "#home");
    }

    #[test]
    fn the_trash_keeps_notes_for_a_week() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        let mut notes = Notes::open(&path).unwrap();
        let id = notes.add(note("gone", ""), 1).unwrap();

        notes.move_to(&id, Place::Trash, 1000).unwrap();
        notes.sweep(1000 + 6 * DAY).unwrap();
        assert_eq!(notes.search(Place::Trash, "").len(), 1);

        notes.sweep(1000 + 7 * DAY).unwrap();
        assert!(notes.all().is_empty());
        assert!(!disk::backup_path(&path).exists());
    }

    #[test]
    fn a_restored_note_is_not_swept() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let id = notes.add(note("back", ""), 1).unwrap();

        notes.move_to(&id, Place::Trash, 1000).unwrap();
        notes.move_to(&id, Place::Notes, 2000).unwrap();
        notes.sweep(1000 + 30 * DAY).unwrap();
        assert_eq!(notes.search(Place::Notes, "").len(), 1);
    }

    #[test]
    fn a_reminder_comes_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let mut call = note("Call", "");

        call.remind_at = Some(100);
        notes.add(call, 1).unwrap();

        assert!(notes.take_due(99).unwrap().is_empty());
        assert_eq!(notes.take_due(100).unwrap().len(), 1);
        assert!(notes.take_due(101).unwrap().is_empty());
    }

    #[test]
    fn importing_twice_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut notes = Notes::open(&dir.path().join("notes.json")).unwrap();
        let mut old = note("Old", "text");

        old.created = 5;
        assert_eq!(notes.import(vec![old.clone()]).unwrap(), (1, 0));
        assert_eq!(notes.import(vec![old]).unwrap(), (0, 1));
    }
}

// endregion: --- Tests
