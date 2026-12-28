//! A phone as one more computer that syncs. It runs in a web page, which reads and writes the
//! folder and hands the files over; everything else is what the computers do ([`super::run`]).
//! The vault does not go along. Without a folder the notes are only on the phone, until they are
//! taken to one with [`Phone::adopt`].

use super::{
    Folders, Gone, Held, PARTED, PLAIN, Place, Record, Result, Round, Seen, Sheet, State, Store,
    SyncError, bytes_of, check_code, hex, is_plain, open_key, read_code, version_of,
};
use crate::{
    Secret, new_id,
    notes::{
        Note, NoteKind, Notes, files,
        history::{self, Version},
    },
    vault::{random, to_key},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::PathBuf,
};

/// What the copy on the phone is encrypted as.
const COPY: &str = "copy";

/// The most the earlier versions of one note take, in bytes. The newest is always kept.
const VERSIONS: usize = 512 * 1024;

/// A file to write into the folder: `objects/<name>`, `devices/<id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// What the phone keeps for the next time.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    device: String,
    sheet: Sheet,
    published: String,
    seen: BTreeMap<String, Seen>,
    seen_folders: String,
    notes: Vec<Note>,
    folders: Folders,
    files: BTreeMap<String, String>,
    versions: BTreeMap<String, Vec<Version>>,
}

pub struct Phone {
    state: State,
    store: Store,
    notes: Vec<Note>,
    folders: Folders,
    /// The pictures of all computers, and their contents.
    files: BTreeMap<String, String>,
    /// Earlier ones of the notes changed here, the newest first. They stay on the phone.
    versions: BTreeMap<String, Vec<Version>>,
    /// The sheet that [`Phone::outgoing`] gave, until [`Phone::sent`].
    pending: Option<String>,
}

/// The keys one after the other.
fn keys_in(bytes: &[u8]) -> Result<Vec<crate::vault::Key>> {
    let keys: Vec<_> = bytes
        .chunks(32)
        .map(to_key)
        .collect::<Option<_>>()
        .ok_or(SyncError::WrongCode)?;

    if keys.is_empty() {
        Err(SyncError::WrongCode)
    } else {
        Ok(keys)
    }
}

fn store_of(keys: &[crate::vault::Key]) -> Result<Store> {
    let (first, newer) = keys.split_first().ok_or(SyncError::WrongCode)?;
    let mut store = Store::new(PathBuf::new(), first);

    for key in newer {
        store.add_key(key);
    }

    store.held = Some(Held::default());
    Ok(store)
}

impl std::fmt::Debug for Phone {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Phone({} notes)", self.notes.len())
    }
}

impl Phone {
    /// `key_file` is the folder's `key`, `password` the sync password or a computer's code, and
    /// `kept` what [`Phone::keep`] gave the last time.
    pub fn open(key_file: &[u8], password: &str, name: &str, kept: Option<&[u8]>) -> Result<Self> {
        let key = match read_code(password) {
            Some(code) => check_code(code, key_file)?,
            None => open_key(key_file, password)?,
        };

        Self::with_key(key_file, &[key], name, kept)
    }

    /// Without a folder. [`Phone::key`] opens it the next time, with an empty key file.
    pub fn alone(name: &str) -> Result<Self> {
        let key: [u8; 32] = random()?;

        Self::open_again(&[], &key, name, None)
    }

    /// With the key from [`Phone::key`], for one that stays signed in. With Aujar Link there can be several,
    /// one after the other, the oldest first; there is no key file then.
    pub fn open_again(
        key_file: &[u8],
        key: &[u8],
        name: &str,
        kept: Option<&[u8]>,
    ) -> Result<Self> {
        Self::with_key(key_file, &keys_in(key)?, name, kept)
    }

    fn with_key(
        key_file: &[u8],
        keys: &[crate::vault::Key],
        name: &str,
        kept: Option<&[u8]>,
    ) -> Result<Self> {
        let store = store_of(keys)?;
        let [first, newer @ ..] = keys else {
            return Err(SyncError::WrongCode);
        };

        // One of another folder does not open, and is not this one's.
        let kept: Kept = kept
            .and_then(|copy| store.open_bytes(COPY, copy))
            .and_then(|copy| serde_json::from_slice(&copy).ok())
            .unwrap_or_default();
        let device = if is_plain(&kept.device) {
            kept.device
        } else {
            new_id()?
        };
        let mut sheet = kept.sheet;

        sheet.version = PLAIN;
        sheet.name = name.trim().chars().take(60).collect();

        Ok(Self {
            state: State {
                device,
                key: Secret::new(hex(first.as_slice())),
                newer: newer
                    .iter()
                    .map(|key| Secret::new(hex(key.as_slice())))
                    .collect(),
                lock: hex(key_file),
                sheet,
                published: kept.published,
                seen: kept.seen,
                seen_folders: kept.seen_folders,
                ..State::default()
            },
            store,
            notes: kept.notes,
            folders: kept.folders,
            files: kept.files,
            versions: kept.versions,
            pending: None,
        })
    }

    /// Whoever has it can read the folder. All of them, when there are several.
    pub fn key(&self) -> Option<Vec<u8>> {
        std::iter::once(&self.state.key)
            .chain(&self.state.newer)
            .map(|key| super::unhex(key.reveal()))
            .collect::<Option<Vec<_>>>()
            .map(|keys| keys.concat())
    }

    /// Use these keys of the list of devices from now on: there is a new one when a device was removed. Whether
    /// they are others than before; then [`Phone::key`] and [`Phone::keep`] have to be kept together. An error
    /// when they belong to other notes.
    pub fn set_keys(&mut self, keys: &[u8]) -> Result<bool> {
        if self.key().is_some_and(|known| known == keys) {
            return Ok(false);
        }

        let keys = keys_in(keys)?;

        if keys
            .first()
            .is_none_or(|first| hex(first.as_slice()) != self.state.key.reveal())
        {
            return Err(SyncError::OtherKey);
        }

        self.store = store_of(&keys)?;
        self.state.newer = keys[1..]
            .iter()
            .map(|key| Secret::new(hex(key.as_slice())))
            .collect();
        Ok(true)
    }

    /// Go from a folder to Aujar Link with the same notes and the same key. What is known of their versions stays,
    /// so nothing comes twice. In the list of devices this phone is a new one, whose sheet only it signs, so it
    /// gets another name here.
    pub fn move_to_link(&mut self) -> Result<()> {
        self.state.device = new_id()?;
        self.state.published = String::new();
        self.state.lock = String::new();
        self.pending = None;
        self.look_again();
        Ok(())
    }

    /// The notes as they are here, encrypted, for [`Phone::open`].
    pub fn keep(&self) -> Result<Vec<u8>> {
        self.store.seal(
            COPY,
            &bytes_of(&Kept {
                device: self.state.device.clone(),
                sheet: self.state.sheet.clone(),
                published: self.state.published.clone(),
                seen: self.state.seen.clone(),
                seen_folders: self.state.seen_folders.clone(),
                notes: self.notes.clone(),
                folders: self.folders.clone(),
                files: self.files.clone(),
                versions: self.versions.clone(),
            })?,
        )
    }

    /// Take over the notes and folders of a phone that had no sync folder. Its pictures come with
    /// [`Phone::adopt_picture`].
    pub fn adopt(&mut self, other: &Self) {
        for note in &other.notes {
            if self.get(&note.id).is_none() {
                self.notes.push(note.clone());
            }
        }

        for (id, versions) in &other.versions {
            self.versions
                .entry(id.clone())
                .or_insert_with(|| versions.clone());
        }

        self.folders.kept.extend(other.folders.kept.iter().cloned());

        for (mine, more) in self
            .folders
            .marks
            .all()
            .into_iter()
            .zip(other.folders.marks.clone().all())
        {
            mine.append(more);
        }

        let marks = self.folders.marks.all();

        for list in std::iter::once(&mut self.folders.kept).chain(marks) {
            list.sort();
            list.dedup();
        }
    }

    /// The names of the pictures known here.
    pub fn pictures(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    /// Keep a picture of another phone under the name the notes have for it.
    pub fn adopt_picture(&mut self, name: &str, bytes: &[u8]) -> Result<Write> {
        let object = self.store.name_of(bytes);
        let write = Write {
            path: format!("objects/{object}"),
            bytes: self.store.seal(&object, bytes)?,
        };

        self.files.insert(name.to_owned(), object.clone());
        self.state.sheet.files.insert(name.to_owned(), object);
        Ok(write)
    }

    // ---- Syncing ---------------------------------------------------------------------------

    /// Start over with the folder as it is now.
    pub fn look_again(&mut self) {
        self.store.held = Some(Held::default());
    }

    /// Hand over the file `path` of the folder.
    pub fn hand_over(&mut self, path: &str, bytes: Vec<u8>) {
        if let Some(held) = &mut self.store.held {
            held.files.insert(path.to_owned(), bytes);
        }
    }

    /// Bring the notes together with the computers' `devices` that were handed over. Gives the
    /// files that are needed for it, and changes nothing before it has them, or before `last`:
    /// there are no more now, and the rest has to wait.
    pub fn take_in(&mut self, last: bool) -> Result<Vec<String>> {
        if let Some(held) = &self.store.held {
            held.missing.borrow_mut().clear();
        }

        self.part()?;

        let (mut others, _) = self.store.sheets()?;

        others.remove(&self.state.device);
        self.forget_missing("devices/");

        let mut round = Round::new(
            &self.state,
            &self.store,
            &self.notes,
            self.folders.clone(),
            &others,
        );

        // Nothing is lost here by itself: what is not there was deleted.
        round.changed_here(true, Gone::Delete)?;

        for (device, sheet) in &others {
            round.take_notes(device, sheet)?;
            round.take_folders(sheet)?;
        }

        let Round {
            sheet,
            seen,
            seen_folders,
            current,
            folders,
            ..
        } = round;
        let missing: Vec<String> = self
            .store
            .held
            .iter()
            .flat_map(|held| held.missing.borrow().iter().cloned().collect::<Vec<_>>())
            .collect();

        if !missing.is_empty() && !last {
            return Ok(missing);
        }

        for sheet in others.values() {
            for (name, object) in &sheet.files {
                self.files.insert(name.clone(), object.clone());
            }
        }

        self.state.sheet = sheet;
        self.state.seen = seen;
        self.state.seen_folders = seen_folders;
        self.notes = current.into_values().collect();
        self.folders = folders;

        // The notes have what was in them.
        if let Some(held) = &mut self.store.held {
            held.files.retain(|path, _| path.starts_with("devices/"));
        }

        Ok(Vec::new())
    }

    /// Another one goes by this phone's name: a copy of its data is used somewhere else, or it was put back from
    /// a backup. See `run`.
    fn part(&mut self) -> Result<()> {
        let device = self.state.device.clone();
        let parted = self.store.root.join(PARTED).join(&device);
        let own = self.store.open(&device, &parted).or_else(|| {
            self.store
                .open(&device, &self.store.sheet(&device))
                .filter(|sheet| self.store.name_of(sheet) != self.state.published)
        });

        self.forget_missing(PARTED);

        let Some(sheet) = own else {
            return Ok(());
        };

        self.state.device = new_id()?;
        self.state.published = String::new();

        if let Ok(there) = serde_json::from_slice::<Sheet>(&sheet) {
            self.state
                .sheet
                .part_from(&there, &device, &self.state.device);

            // From now on it is one of the others.
            let sealed = self.store.seal(&device, &sheet)?;

            if let Some(held) = &mut self.store.held {
                held.files.remove(&format!("{PARTED}/{device}"));
                held.files.insert(format!("devices/{device}"), sealed);
            }
        }

        Ok(())
    }

    fn forget_missing(&self, start: &str) {
        if let Some(held) = &self.store.held {
            held.missing
                .borrow_mut()
                .retain(|path| !path.starts_with(start));
        }
    }

    /// The files the others do not have yet, in the order to write them. `there` are the names in
    /// `objects`. Call [`Phone::sent`] once all of them are written.
    pub fn outgoing(&mut self, there: &[String], now: u64) -> Result<Vec<Write>> {
        let there: HashSet<&String> = there.iter().collect();
        let missing = |record: &Record| {
            record
                .object
                .as_ref()
                .is_some_and(|object| !there.contains(object))
        };
        let mut out = Vec::new();

        for note in &self.notes {
            let Some(record) = self
                .state
                .sheet
                .notes
                .get_mut(&note.id)
                .filter(|record| missing(record))
            else {
                continue;
            };
            let bytes = bytes_of(note)?;
            let object = self.store.name_of(&bytes);

            // As the notes were at the last `take_in`.
            if self
                .state
                .seen
                .get(&note.id)
                .is_some_and(|seen| seen.object == object)
            {
                out.push(Write {
                    path: format!("objects/{object}"),
                    bytes: self.store.seal(&object, &bytes)?,
                });
                record.object = Some(object);
            }
        }

        if missing(&self.state.sheet.folders) {
            let bytes = bytes_of(&self.folders)?;
            let object = self.store.name_of(&bytes);

            if self.state.sheet.folders.object.as_ref() == Some(&object) {
                out.push(Write {
                    path: format!("objects/{object}"),
                    bytes: self.store.seal(&object, &bytes)?,
                });
            }
        }

        self.state.sheet.version = version_of(&self.notes);

        let device = &self.state.device;
        let is_there = self.store.open(device, &self.store.sheet(device)).is_some();

        if is_there && self.store.name_of(&bytes_of(&self.state.sheet)?) == self.state.published {
            return Ok(out);
        }

        self.state.sheet.at = now;

        let bytes = bytes_of(&self.state.sheet)?;

        out.push(Write {
            path: format!("devices/{device}"),
            bytes: self.store.seal(device, &bytes)?,
        });
        self.pending = Some(self.store.name_of(&bytes));
        Ok(out)
    }

    /// Everything from [`Phone::outgoing`] is in the folder.
    pub fn sent(&mut self) {
        if let Some(name) = self.pending.take() {
            self.state.published = name;
        }
    }

    /// What this phone goes by in the folder.
    pub fn device(&self) -> &str {
        &self.state.device
    }

    /// The names of the computers that take part.
    pub fn computers(&self) -> Vec<String> {
        let sheets = self.store.sheets().map(|(sheets, _)| sheets);

        sheets
            .into_iter()
            .flatten()
            .filter(|(id, _)| *id != self.state.device)
            .map(|(_, sheet)| sheet.name)
            .collect()
    }

    // ---- Notes -----------------------------------------------------------------------------

    /// Pinned first, then the newest edit.
    pub fn notes(&self) -> Vec<&Note> {
        let mut notes: Vec<&Note> = self.notes.iter().collect();

        notes.sort_by_key(|note| (!note.pinned, std::cmp::Reverse(note.updated)));
        notes
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    /// Every folder there is something in, or that was made on its own, with those around it.
    pub fn folders(&self) -> Vec<String> {
        let mut folders = BTreeSet::new();

        for folder in self
            .notes
            .iter()
            .filter(|note| note.place != Place::Trash)
            .map(|note| &note.folder)
            .chain(&self.folders.kept)
        {
            let mut end = 0;

            for part in folder.split('/').filter(|part| !part.is_empty()) {
                end += part.len();
                folders.insert(folder[..end].to_owned());
                end += 1;
            }
        }

        folders.into_iter().collect()
    }

    /// Locked itself, or in a locked folder.
    pub fn is_locked(&self, note: &Note) -> bool {
        note.locked
            || self
                .folders
                .marks
                .locks
                .iter()
                .any(|folder| note.is_in(folder))
    }

    pub fn add(&mut self, mut note: Note, now: u64) -> Result<String> {
        note.id = new_id()?;
        note.created = now;
        note.updated = now;

        let id = note.id.clone();

        self.notes.push(note);
        Ok(id)
    }

    /// Change a note that is not locked. `words`: it counts as edited. Whether it was changed.
    pub fn edit(&mut self, id: &str, words: Option<u64>, edit: impl FnOnce(&mut Note)) -> bool {
        let locked = self.get(id).is_none_or(|note| self.is_locked(note));
        let Some(note) = self.notes.iter_mut().find(|note| note.id == id && !locked) else {
            return false;
        };
        let before = note.clone();

        edit(note);

        if *note == before {
            return false;
        }

        if let Some(now) = words {
            let after = note.clone();

            note.updated = now;
            self.keep_version(&before, &after, false, now);
        }

        true
    }

    /// What the computers do with their notes and folders, done here.
    pub fn with<T>(&mut self, act: impl FnOnce(&mut Notes) -> std::io::Result<T>) -> Result<T> {
        let mut notes = Notes::loose(
            std::mem::take(&mut self.notes),
            std::mem::take(&mut self.folders.kept),
            std::mem::take(&mut self.folders.marks),
        );
        let result = act(&mut notes);

        self.notes = notes.notes;
        self.folders.kept = notes.kept;
        self.folders.marks = notes.marks;
        self.versions
            .retain(|id, _| self.notes.iter().any(|note| note.id == *id));
        Ok(result?)
    }

    /// The folders with what is set for them.
    pub fn look<T>(&self, look: impl FnOnce(&Notes) -> T) -> T {
        look(&Notes::loose(
            Vec::new(),
            self.folders.kept.clone(),
            self.folders.marks.clone(),
        ))
    }

    // ---- Versions --------------------------------------------------------------------------

    fn keep_version(&mut self, old: &Note, new: &Note, always: bool, now: u64) {
        let version = Version::of(old, now);
        let versions = self.versions.entry(old.id.clone()).or_default();
        let last = versions.first();

        if old.is_empty()
            || version.is_of(new)
            || last.is_some_and(|last| last.is_of(old))
            || !(always || history::is_due(old, new, last.map_or(0, |last| last.kept), now))
        {
            return;
        }

        versions.insert(0, version);
        versions.truncate(history::KEEP);

        let mut size = 0;
        let fits = versions
            .iter()
            .take_while(|version| {
                size += version.text.len();
                size <= VERSIONS
            })
            .count();

        versions.truncate(fits.max(1));
    }

    /// Earlier versions of a note, the newest first.
    pub fn versions(&self, id: &str) -> &[Version] {
        self.versions.get(id).map_or(&[], Vec::as_slice)
    }

    /// Go back to a version. What the note says now is kept as one.
    pub fn restore(&mut self, id: &str, at: usize, now: u64) -> bool {
        let Some(version) = self.versions(id).get(at).cloned() else {
            return false;
        };
        let Some(before) = self.get(id).cloned() else {
            return false;
        };

        // Without a time: `edit` would decide by itself whether to keep one.
        if !self.edit(id, None, |note| {
            version.restore_to(note);
            note.updated = now;
        }) {
            return false;
        }

        if let Some(after) = self.get(id).cloned() {
            self.keep_version(&before, &after, true, now);
        }

        true
    }

    /// Write `text` into a note that still says `before`. A database or a board is no text.
    pub fn write(&mut self, id: &str, title: &str, before: &str, text: &str, now: u64) -> bool {
        let fits = self
            .get(id)
            .is_some_and(|note| note.kind.is_text() && note.text == before);

        fits && {
            self.edit(id, Some(now), |note| {
                title.trim().clone_into(&mut note.title);
                text.clone_into(&mut note.text);
            });
            true
        }
    }

    pub fn move_to(&mut self, id: &str, place: Place, now: u64) -> bool {
        self.edit(id, None, |note| {
            note.place = place;
            note.trashed_at = (place == Place::Trash).then_some(now);
            note.pinned &= place == Place::Notes;
        })
    }

    /// A new note, with `#labels` and a folder as given.
    pub fn note_from(text: &str, title: &str, folder: &str, document: bool) -> Note {
        Note {
            kind: if document {
                NoteKind::Document
            } else {
                NoteKind::Markdown
            },
            title: title.trim().to_owned(),
            text: text.trim_end().to_owned(),
            folder: crate::notes::clean_folder(folder),
            ..Note::default()
        }
    }

    // ---- Pictures --------------------------------------------------------------------------

    /// The file of the folder that has the picture `name` (`files/...`).
    pub fn picture_file(&self, name: &str) -> Option<String> {
        self.files
            .get(name)
            .filter(|object| is_plain(object))
            .map(|object| format!("objects/{object}"))
    }

    /// What is in the file of a picture.
    pub fn picture(&self, name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        self.store.open_bytes(self.files.get(name)?, bytes)
    }

    /// Keep a picture taken with the phone. Gives what a note calls it, and the file to write.
    pub fn add_picture(&mut self, ending: &str, bytes: &[u8]) -> Result<(String, Write)> {
        if bytes.len() as u64 > files::LARGEST {
            return Err(SyncError::Io(std::io::Error::other(
                "the picture is too large",
            )));
        }

        let ending: String = ending
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(8)
            .collect();
        let name = format!("files/{}.{ending}", new_id()?);
        let write = self.adopt_picture(&name, bytes)?;

        Ok((name, write))
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "phone_tests.rs"]
mod tests;

// endregion: --- Tests
