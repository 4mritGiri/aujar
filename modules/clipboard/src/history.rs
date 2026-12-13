//! The entries and their rules.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Longer copies are not history material (a whole file's contents).
pub const MAX_TEXT_CHARS: usize = 20_000;

/// A picture saved for an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub file: PathBuf,
    /// `png`, `jpg`, ...
    pub extension: String,
    pub size: u64,
}

/// One thing that was copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The text, or a picture's file path: what makes two copies the same entry.
    pub text: String,
    /// Unix time in seconds.
    pub copied_at: u64,
    /// Kept on top, never trimmed or expired, and kept by "Clear history".
    #[serde(default)]
    pub pinned: bool,
    /// The application it was copied from, when known.
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub image: Option<Picture>,
}

impl Entry {
    pub fn text(text: String, copied_at: u64, app: Option<String>) -> Self {
        Self {
            text,
            copied_at,
            pinned: false,
            app,
            image: None,
        }
    }

    pub fn picture(picture: Picture, copied_at: u64, app: Option<String>) -> Self {
        Self {
            text: picture.file.to_string_lossy().into_owned(),
            copied_at,
            pinned: false,
            app,
            image: Some(picture),
        }
    }
}

/// How much is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Entries that are not pinned.
    pub max_entries: usize,
    /// Pictures among them.
    pub max_images: usize,
    /// Entries older than this go (0: no age limit).
    pub keep_days: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 200,
            max_images: 30,
            keep_days: 30,
        }
    }
}

/// The history, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub entries: Vec<Entry>,
}

impl History {
    /// Add a copy. The same text copied again moves to the top with the new time (and stays
    /// pinned if it was). Returns the entries that no longer fit, whose pictures the caller
    /// deletes. A text that is empty or too long is not added.
    pub fn add(&mut self, mut entry: Entry, limits: Limits, now: u64) -> Vec<Entry> {
        if entry.image.is_none() {
            let trimmed = entry.text.trim();

            if trimmed.is_empty() || trimmed.chars().count() > MAX_TEXT_CHARS {
                return Vec::new();
            }

            entry.text = trimmed.to_owned();
        }

        if let Some(index) = self.entries.iter().position(|old| old.text == entry.text) {
            let old = self.entries.remove(index);

            entry.pinned |= old.pinned;
        }

        self.entries.insert(0, entry);
        self.trim(limits, now)
    }

    /// Pin or unpin the entry with this text. Returns whether there was one.
    pub fn set_pinned(&mut self, text: &str, pinned: bool) -> bool {
        match self.entries.iter_mut().find(|entry| entry.text == text) {
            Some(entry) => {
                entry.pinned = pinned;
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, text: &str) -> Option<Entry> {
        let index = self.entries.iter().position(|entry| entry.text == text)?;

        Some(self.entries.remove(index))
    }

    /// "Clear history": everything but the pinned entries (or everything). Returns what went.
    pub fn clear(&mut self, keep_pinned: bool) -> Vec<Entry> {
        let (kept, gone) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|entry| keep_pinned && entry.pinned);

        self.entries = kept;

        gone
    }

    /// Apply the limits; pinned entries always stay. Returns what went.
    pub fn trim(&mut self, limits: Limits, now: u64) -> Vec<Entry> {
        let oldest = (limits.keep_days > 0).then(|| now.saturating_sub(limits.keep_days * 86_400));
        let mut entries = 0;
        let mut images = 0;
        let mut gone = Vec::new();

        for entry in std::mem::take(&mut self.entries) {
            if entry.pinned {
                self.entries.push(entry);
                continue;
            }

            let expired = oldest.is_some_and(|oldest| entry.copied_at < oldest);
            let too_many_images = entry.image.is_some() && images >= limits.max_images;

            if expired || entries >= limits.max_entries || too_many_images {
                gone.push(entry);
                continue;
            }

            entries += 1;
            images += usize::from(entry.image.is_some());
            self.entries.push(entry);
        }

        gone
    }

    /// The entries in the order shown: pinned first, then the rest, newest first within each.
    pub fn shown(&self) -> impl Iterator<Item = &Entry> {
        self.entries
            .iter()
            .filter(|entry| entry.pinned)
            .chain(self.entries.iter().filter(|entry| !entry.pinned))
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;

// endregion: --- Tests
