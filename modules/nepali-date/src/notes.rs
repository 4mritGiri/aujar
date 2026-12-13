//! Your events and notes on the patro's days.
//!
//! Kept on this computer only, in one JSON file readable by you alone
//! (`~/.local/share/aujar/patro/notes.json`). Each is on a BS date and can repeat every year
//! on that BS day (birthdays and anniversaries kept by the Nepali calendar move against AD
//! dates). The launcher, the top bar (through `aujar nepali-date note`) and the command line
//! all read and write this file: each change reads it again first, then writes it whole and
//! renames it into place, so a half-written file is never read.

use crate::calendar::{GridDay, MonthView, day_info};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Longest title and longest note text, in characters.
pub const MAX_TITLE: usize = 200;
pub const MAX_TEXT: usize = 5000;

/// An event shows on the calendar by name; a note is something to remember about the day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    #[default]
    Event,
    Note,
}

impl NoteKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "event" | "events" => Some(Self::Event),
            "note" | "notes" => Some(Self::Note),
            _ => None,
        }
    }
}

/// One of your events or notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    /// The BS date: `2083-08-27`.
    pub bs: String,
    #[serde(default)]
    pub kind: NoteKind,
    pub title: String,
    /// Longer text, if any.
    #[serde(default)]
    pub text: String,
    /// Again every year on the same BS month and day (from its year on).
    #[serde(default)]
    pub yearly: bool,
    /// When it was written, in seconds since 1970.
    #[serde(default)]
    pub created: u64,
}

impl Note {
    /// `(year, month, day)` of its BS date.
    pub fn date(&self) -> Option<(i32, u8, u8)> {
        parse_bs(&self.bs)
    }

    /// Whether it falls on the BS day `date`.
    pub fn falls_on(&self, date: (i32, u8, u8)) -> bool {
        let Some(own) = self.date() else {
            return false;
        };

        own == date || (self.yearly && date.0 > own.0 && (own.1, own.2) == (date.1, date.2))
    }
}

/// `2083-08-27` as numbers.
pub fn parse_bs(text: &str) -> Option<(i32, u8, u8)> {
    let mut parts = text.trim().split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;

    parts.next().is_none().then_some((year, month, day))
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    notes: Vec<Note>,
}

/// All your events and notes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    pub notes: Vec<Note>,
}

/// What a change gives: the title, text and repeat of a note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub title: Option<String>,
    pub text: Option<String>,
    pub yearly: Option<bool>,
}

/// Where your notes are kept: `$XDG_DATA_HOME/aujar/patro/notes.json`
/// (`%APPDATA%\aujar\patro\notes.json` on Windows).
pub fn notes_path() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    };

    base.unwrap_or_else(std::env::temp_dir)
        .join("aujar")
        .join("patro")
        .join("notes.json")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .unwrap_or(0)
}

/// A title or text, trimmed and within its length; `what` names it in the error.
fn clean(text: &str, max: usize, what: &str) -> Result<String, String> {
    let text = text.trim();

    if text.chars().count() > max {
        return Err(format!("the {what} is longer than {max} characters"));
    }

    Ok(text.to_owned())
}

impl Notes {
    /// The notes in `path`; none when it does not exist yet. A file that cannot be read is an
    /// error (never treated as empty, so it is not overwritten).
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(format!("could not read {}: {error}", path.display())),
        };

        let file: File = serde_json::from_str(&text)
            .map_err(|error| format!("{} is not a notes file: {error}", path.display()))?;

        Ok(Self { notes: file.notes })
    }

    /// Write them to `path` whole, readable by you alone.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let dir = path.parent().ok_or("the notes file has no folder")?;

        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        private(dir, 0o700);

        let file = File {
            version: 1,
            notes: self.notes.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|error| error.to_string())?;
        let part = path.with_extension("json.part");

        std::fs::write(&part, text).map_err(|error| error.to_string())?;
        private(&part, 0o600);
        std::fs::rename(&part, path).map_err(|error| error.to_string())
    }

    /// Add an event or note on the BS day `date`; its id.
    pub fn add(
        &mut self,
        date: (i32, u8, u8),
        kind: NoteKind,
        title: &str,
        text: &str,
        yearly: bool,
    ) -> Result<String, String> {
        day_info(date.0, date.1, date.2)?;

        let title = clean(title, MAX_TITLE, "title")?;
        let text = clean(text, MAX_TEXT, "note")?;

        if title.is_empty() {
            return Err("write what the event or note is".to_owned());
        }

        let created = now();
        let mut id = format!("n{created:x}");
        let mut extra = 1u32;

        while self.notes.iter().any(|note| note.id == id) {
            id = format!("n{created:x}-{extra}");
            extra += 1;
        }

        self.notes.push(Note {
            id: id.clone(),
            bs: format!("{}-{:02}-{:02}", date.0, date.1, date.2),
            kind,
            title,
            text,
            yearly,
            created,
        });

        Ok(id)
    }

    /// Change a note; false when there is no such note.
    pub fn update(&mut self, id: &str, change: Change) -> Result<bool, String> {
        let Some(note) = self.notes.iter_mut().find(|note| note.id == id) else {
            return Ok(false);
        };

        if let Some(title) = change.title {
            let title = clean(&title, MAX_TITLE, "title")?;

            if title.is_empty() {
                return Err("the title cannot be empty".to_owned());
            }

            note.title = title;
        }

        if let Some(text) = change.text {
            note.text = clean(&text, MAX_TEXT, "note")?;
        }

        if let Some(yearly) = change.yearly {
            note.yearly = yearly;
        }

        Ok(true)
    }

    /// Remove a note; false when there is no such note.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.notes.len();

        self.notes.retain(|note| note.id != id);

        self.notes.len() != before
    }

    /// The notes on the BS day `date` (events first).
    pub fn on(&self, date: (i32, u8, u8)) -> Vec<&Note> {
        let mut found: Vec<&Note> = self
            .notes
            .iter()
            .filter(|note| note.falls_on(date))
            .collect();

        found.sort_by_key(|note| (note.kind != NoteKind::Event, note.created));
        found
    }

    /// The notes from the BS day `from` on, each with the day it next falls on, soonest first
    /// (a yearly note on its next anniversary).
    pub fn upcoming(&self, from: (i32, u8, u8), limit: usize) -> Vec<(&Note, (i32, u8, u8))> {
        let mut found: Vec<(&Note, (i32, u8, u8))> = self
            .notes
            .iter()
            .filter_map(|note| {
                let own = note.date()?;

                if !note.yearly {
                    return (own >= from).then_some((note, own));
                }

                let mut year = own.0.max(from.0);

                if year == from.0 && (own.1, own.2) < (from.1, from.2) {
                    year += 1;
                }

                Some((note, (year, own.1, own.2)))
            })
            .collect();

        found.sort_by_key(|(note, date)| (*date, note.created));
        found.truncate(limit);
        found
    }

    /// Notes whose title or text holds `words` (each, ignoring case), soonest date first.
    pub fn search(&self, words: &str) -> Vec<&Note> {
        let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
        let mut found: Vec<&Note> = self
            .notes
            .iter()
            .filter(|note| {
                let haystack = format!("{} {}", note.title, note.text).to_lowercase();

                words.iter().all(|word| haystack.contains(word))
            })
            .collect();

        found.sort_by(|a, b| a.bs.cmp(&b.bs));
        found
    }
}

/// Put your notes on the month's days (and the neighbouring days in its grid).
pub fn apply(view: &mut MonthView, notes: &Notes) {
    let fill = |day: &mut GridDay| {
        if let Some(date) = parse_bs(&day.bs) {
            day.notes = notes.on(date).into_iter().cloned().collect();
        }
    };

    view.days.iter_mut().for_each(fill);
    view.cells.iter_mut().flatten().for_each(fill);
}

#[cfg(unix)]
fn private(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;

    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn private(_path: &Path, _mode: u32) {}

// region:    --- Tests

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;

// endregion: --- Tests
