//! Earlier versions of a note: one file per note beside the notes file, readable by its owner
//! only. A version is kept when an edit starts after a pause, now and then during a long one,
//! and before anything that replaces a lot at once.

use super::{Check, Note, NoteKind};
use crate::disk;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Versions kept for each note; the oldest go first.
pub const KEEP: usize = 20;
/// A note left alone for this long is a version of its own once it is edited again.
const PAUSE: u64 = 5 * 60;
/// While someone keeps typing, one version is kept this often.
const EVERY: u64 = 10 * 60;
/// Losing at least this many characters, and half of the text, keeps a version at once.
const BIG_LOSS: usize = 200;

/// What a note said at one time. Its color, pin or folder are not part of a version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    /// When the note was last edited before it changed from this.
    pub at: u64,
    /// When this version was put away.
    pub kept: u64,
    pub kind: NoteKind,
    pub title: String,
    pub text: String,
    pub checks: Vec<Check>,
}

impl Version {
    pub(super) fn of(note: &Note, now: u64) -> Self {
        Self {
            at: note.updated,
            kept: now,
            kind: note.kind,
            title: note.title.clone(),
            text: note.text.clone(),
            checks: note.checks.clone(),
        }
    }

    pub fn is_of(&self, note: &Note) -> bool {
        self.title == note.title && self.text == note.text && self.checks == note.checks
    }

    /// Put it back into `note`.
    pub fn restore_to(&self, note: &mut Note) {
        note.kind = self.kind;
        note.title.clone_from(&self.title);
        note.text.clone_from(&self.text);
        note.checks.clone_from(&self.checks);
    }

    pub fn plain_text(&self) -> String {
        let mut note = Note::default();

        self.restore_to(&mut note);
        note.plain_text()
    }
}

/// The folder with the versions of the notes in `notes_file`.
pub fn folder(notes_file: &Path) -> PathBuf {
    notes_file.with_file_name("history")
}

/// `None` for an id that is no plain name: it comes from a file.
fn file(notes_file: &Path, id: &str) -> Option<PathBuf> {
    let plain = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric());

    plain.then(|| folder(notes_file).join(format!("{id}.json")))
}

/// The versions of a note, the newest first.
pub fn read(notes_file: &Path, id: &str) -> io::Result<Vec<Version>> {
    let Some(file) = file(notes_file, id) else {
        return Ok(Vec::new());
    };

    match fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub(super) fn is_due(old: &Note, new: &Note, last_kept: u64, now: u64) -> bool {
    let (before, after) = (old.text.chars().count(), new.text.chars().count());

    now.saturating_sub(old.updated) >= PAUSE
        || now.saturating_sub(last_kept.max(old.created)) >= EVERY
        || (before >= after + BIG_LOSS && after * 2 <= before)
}

/// Keep `old` before `new` replaces it, when it is time for a version or `always`.
pub(super) fn keep(
    notes_file: &Path,
    old: &Note,
    new: &Note,
    always: bool,
    now: u64,
) -> io::Result<()> {
    let version = Version::of(old, now);

    if old.is_empty() || version.is_of(new) {
        return Ok(());
    }

    let Some(file) = file(notes_file, &old.id) else {
        return Ok(());
    };
    let mut versions = read(notes_file, &old.id)?;
    let last = versions.first();

    if last.is_some_and(|last| last.is_of(old))
        || !(always || is_due(old, new, last.map_or(0, |last| last.kept), now))
    {
        return Ok(());
    }

    versions.insert(0, version);
    versions.truncate(KEEP);
    disk::replace_only(&file, &serde_json::to_vec(&versions)?)
}

/// The note `old` is called `new` now.
pub(super) fn rename(notes_file: &Path, old: &str, new: &str) {
    if let (Some(old), Some(new)) = (file(notes_file, old), file(notes_file, new)) {
        // Often there are none.
        let _ = fs::rename(old, new);
    }
}

/// Delete the versions of notes that are gone.
pub(super) fn prune(notes_file: &Path, notes: &[Note]) {
    let Ok(files) = fs::read_dir(folder(notes_file)) else {
        return;
    };

    for file in files.flatten() {
        let path = file.path();
        let known = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|id| notes.iter().any(|note| note.id == id));

        if !known {
            let _ = fs::remove_file(path);
        }
    }
}
