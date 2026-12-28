//! Notes that go from device to device over Aujar Link (`docs/adr/0003-aujar-link.md`). Every
//! computer has a sync folder of its own, which nothing else carries; Link brings the files from
//! one to the other ([`Kept`]), and [`super::run`] works on it as on any other.
//!
//! A phone has such a folder too. There the page puts the notes together ([`super::phone`]), and the app
//! carries the files, also while the page is closed ([`Kept::phone`]).

use super::{
    KEEP, LARGEST, Lock, NAME, PARTED, PLAIN, Result, Sheet, State, Store, SyncError, clean_name,
    hex, key_file, list, names, put, read_plain, unhex, wifi::serve,
};
use crate::{
    Secret, disk, new_id,
    vault::{Kdf, to_key},
};
use aujar_link::{exchange::Files, keys::Key};
use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// Nobody types this password: it is random and forgotten at once.
const QUICK: Kdf = Kdf {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

/// The key of the folder these notes are synced through now, to go on with.
pub fn first_key(notes_file: &Path) -> Option<Key> {
    let state = State::load(notes_file).ok()?;

    // With later keys it is in a list of devices already.
    state
        .newer
        .is_empty()
        .then(|| unhex(state.key.reveal())?.try_into().ok().map(Key))?
}

fn lock_for(keys: &[Key]) -> Result<Vec<u8>> {
    let key = keys
        .first()
        .and_then(|key| to_key(&key.0))
        .ok_or(SyncError::Damaged)?;
    let password = Secret::new(format!("{}{}", new_id()?, new_id()?));

    key_file(&key, password.reveal(), QUICK)
}

fn secrets(keys: &[Key]) -> Vec<Secret> {
    keys.iter().map(|key| Secret::new(hex(&key.0))).collect()
}

/// Sync through `folder`, which is this computer's own, from now on. `keys` are those of the
/// list of devices. When the notes were synced with the first of them until now, all that is
/// known about their versions stays, so nothing comes twice; the folder of before is left as it
/// is.
pub fn start(notes_file: &Path, folder: &Path, keys: &[Key], name: &str) -> Result<()> {
    let _lock = Lock::take(notes_file)?;
    let root = folder.join(NAME);
    let [first, newer @ ..] = keys else {
        return Err(SyncError::Damaged);
    };
    let known = State::load(notes_file)
        .ok()
        .filter(|state| state.key.reveal() == hex(&first.0));
    let state = match known {
        Some(mut state) => {
            let from = state.folder.join(NAME);

            if from != root {
                bring(&state, notes_file, &from, &root)?;
            }

            // Phones that were let in know the folder by this.
            if newer.is_empty()
                && let Some(lock) = unhex(&state.lock)
            {
                put(&root.join("key"), &lock)?;
            } else {
                let lock = lock_for(keys)?;

                put(&root.join("key"), &lock)?;
                state.lock = hex(&lock);
            }

            folder.clone_into(&mut state.folder);
            state.newer = secrets(newer);
            state
        }
        None => {
            let lock = lock_for(keys)?;

            // What another list of devices left.
            erase_folder(folder)?;
            put(&root.join("key"), &lock)?;
            State {
                folder: folder.to_owned(),
                device: new_id()?,
                key: Secret::new(hex(&first.0)),
                newer: secrets(newer),
                lock: hex(&lock),
                sheet: Sheet {
                    version: PLAIN,
                    name: clean_name(name),
                    ..Sheet::default()
                },
                ..State::default()
            }
        }
    };

    state.save(notes_file)
}

/// Copy what this computer and its phones have into the new folder. What other computers wrote
/// comes from them.
fn bring(state: &State, notes_file: &Path, from: &Path, to: &Path) -> Result<()> {
    let own = std::iter::once(state.device.clone())
        .chain(
            serve::phones(notes_file)
                .into_iter()
                .map(|phone| phone.device),
        )
        .filter(|name| super::is_plain(name))
        .map(|name| ("devices", name));
    // Not there now, as a USB stick that was taken out: they are written again from the notes.
    let contents = list(&from.join("objects")).unwrap_or_default();

    for (folder, name) in contents
        .into_iter()
        .map(|name| ("objects", name))
        .chain(own)
    {
        let to = to.join(folder).join(&name);

        if let Some(bytes) = read_plain(&from.join(folder).join(&name))
            && !to.is_file()
        {
            put(&to, &bytes)?;
        }
    }

    Ok(())
}

/// Delete what Aujar made in `folder`, and nothing else.
pub fn erase_folder(folder: &Path) -> io::Result<()> {
    for path in [folder.join(NAME), folder.to_owned()] {
        let gone = if path == folder {
            // Only when nothing else is in it.
            let _ = fs::remove_dir(&path);
            Ok(())
        } else {
            fs::remove_dir_all(&path)
        };

        match gone {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }

    Ok(())
}

/// The files of the folder, as Link carries them.
pub struct Kept {
    /// Where `devices` and `objects` are.
    root: PathBuf,
    of: Of,
}

enum Of {
    /// A computer: what it knows is beside its notes.
    Computer {
        notes_file: PathBuf,
        folder: PathBuf,
    },
    /// A phone: the keys come from the list of devices, and its sheet is the one that the page wrote.
    Phone { keys: Mutex<Vec<Key>> },
}

/// The file with the name of the phone's own sheet.
const OWN: &str = "own";

impl Kept {
    pub fn new(notes_file: &Path, folder: &Path) -> Self {
        Self {
            root: folder.join(NAME),
            of: Of::Computer {
                notes_file: notes_file.to_owned(),
                folder: folder.to_owned(),
            },
        }
    }

    /// Of a phone, whose folder is `root`.
    pub fn phone(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            of: Of::Phone {
                keys: Mutex::new(Vec::new()),
            },
        }
    }

    /// `None` when the notes are not synced through this folder.
    fn state(&self) -> Option<State> {
        let Of::Computer { notes_file, folder } = &self.of else {
            return None;
        };

        State::load(notes_file)
            .ok()
            .filter(|state| state.folder == *folder)
    }

    fn store(&self) -> Option<Store> {
        let Of::Phone { keys } = &self.of else {
            return self.state()?.store().ok();
        };
        let keys = keys.lock().unwrap_or_else(PoisonError::into_inner);

        store_with(&self.root, &keys)
    }

    fn path(&self, folder: &str, name: &str) -> Option<PathBuf> {
        super::is_plain(name).then(|| self.root.join(folder).join(name))
    }

    /// Write what the page of a phone gives: `objects/<name>`, or its own sheet, `devices/<id>`.
    pub fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let (folder, name) = path
            .split_once('/')
            .filter(|(folder, name)| {
                matches!(*folder, "devices" | "objects") && super::is_plain(name)
            })
            .ok_or(io::ErrorKind::InvalidInput)?;

        put_apart(&self.root.join(folder).join(name), bytes)?;

        if folder == "devices" {
            let own = self.root.join(OWN);
            let before = fs::read_to_string(&own).unwrap_or_default();

            if before != name {
                put_apart(&own, name.as_bytes())?;

                // It goes by another name because of this.
                if let Some(parted) = self.path(PARTED, &before) {
                    let _ = fs::remove_file(parted);
                }
            }
        }

        Ok(())
    }

    /// Delete contents that no device names any more. A phone has nobody else who does it. What is new
    /// stays: its sheet may be on its way.
    pub fn tidy(&self) -> io::Result<()> {
        let Some(store) = self.store() else {
            return Ok(());
        };
        let mut used = HashSet::new();

        for id in list(&self.root.join("devices"))? {
            // One that cannot be read may name anything.
            let Some(sheet) = store.read_sheet(&id) else {
                return Ok(());
            };

            used.extend(names(&sheet).cloned());
        }

        for name in list(&self.root.join("objects"))? {
            let path = self.root.join("objects").join(&name);
            let is_old = fs::metadata(&path)?
                .modified()?
                .elapsed()
                .is_ok_and(|age| age.as_secs() >= KEEP);

            if is_old && !used.contains(&name) {
                fs::remove_file(&path)?;
            }
        }

        Ok(())
    }

    fn read(&self, folder: &str, name: &str) -> Option<Vec<u8>> {
        read_plain(&self.path(folder, name)?)
    }
}

fn store_with(root: &Path, keys: &[Key]) -> Option<Store> {
    let (first, newer) = keys.split_first()?;
    let mut store = Store::new(root.to_owned(), &to_key(&first.0)?);

    for key in newer {
        store.add_key(&to_key(&key.0)?);
    }

    Some(store)
}

/// Another name while it is written than [`super::run`] uses, which may write the same file.
fn put_apart(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }

    let part = path.with_extension(format!("{}.part", new_id()?));

    disk::write_private(&part, bytes)?;
    fs::rename(&part, path)
}

impl Files for Kept {
    fn use_keys(&self, keys: &[Key]) -> io::Result<()> {
        let Some((first, newer)) = keys.split_first() else {
            return Ok(());
        };
        let notes_file = match &self.of {
            Of::Computer { notes_file, .. } => notes_file,
            Of::Phone { keys: known } => {
                *known.lock().unwrap_or_else(PoisonError::into_inner) = keys.to_vec();
                return Ok(());
            }
        };
        let differs =
            |state: &State| state.key.reveal() == hex(&first.0) && state.newer != secrets(newer);

        if !self.state().is_some_and(|state| differs(&state)) {
            return Ok(());
        }

        // A run that is on writes what it knew when it began.
        let _lock = wait_for_lock(notes_file)?;
        let Some(mut state) = self.state().filter(differs) else {
            return Ok(());
        };
        let lock = lock_for(keys).map_err(io::Error::other)?;

        put(&self.root.join("key"), &lock)?;
        state.lock = hex(&lock);
        state.newer = secrets(newer);
        // Phones that came in the old way have only the first key.
        state.save(notes_file).map_err(io::Error::other)
    }

    fn own(&self) -> Vec<String> {
        let Of::Computer { notes_file, .. } = &self.of else {
            return fs::read_to_string(self.root.join(OWN))
                .ok()
                .filter(|name| super::is_plain(name))
                .into_iter()
                .collect();
        };
        let Some(state) = self.state() else {
            return Vec::new();
        };
        let phones = serve::phones(notes_file)
            .into_iter()
            .map(|phone| phone.device)
            .filter(|device| !device.is_empty());

        std::iter::once(state.device).chain(phones).collect()
    }

    fn sheet(&self, id: &str) -> Option<Vec<u8>> {
        self.read("devices", id)
    }

    fn is_sheet(&self, id: &str, bytes: &[u8]) -> bool {
        super::is_plain(id)
            && self
                .store()
                .and_then(|store| store.open_bytes(id, bytes))
                .is_some_and(|plain| serde_json::from_slice::<Sheet>(&plain).is_ok())
    }

    fn put_sheet(&self, id: &str, bytes: &[u8]) -> io::Result<()> {
        self.path("devices", id)
            .map_or(Ok(()), |path| put_apart(&path, bytes))
    }

    fn was_put_back(&self, id: &str, bytes: &[u8]) -> io::Result<()> {
        self.path(PARTED, id)
            .map_or(Ok(()), |path| put_apart(&path, bytes))
    }

    fn missing(&self, new: &[(String, Vec<u8>)]) -> Vec<String> {
        let Some(store) = self.store() else {
            return Vec::new();
        };
        let known: Vec<String> = list(&self.root.join("devices")).unwrap_or_default();
        let there: HashSet<String> = list(&self.root.join("objects"))
            .unwrap_or_default()
            .into_iter()
            .collect();
        let sheets =
            known
                .iter()
                .filter_map(|id| store.read_sheet(id))
                .chain(new.iter().filter_map(|(id, bytes)| {
                    serde_json::from_slice(&store.open_bytes(id, bytes)?).ok()
                }));
        let mut missing = BTreeSet::new();

        for sheet in sheets {
            missing.extend(
                names(&sheet)
                    .filter(|name| super::is_plain(name) && !there.contains(*name))
                    .cloned(),
            );
        }

        missing.into_iter().collect()
    }

    fn content(&self, name: &str) -> Option<Vec<u8>> {
        self.read("objects", name)
    }

    fn put_content(&self, name: &str, bytes: &[u8]) -> io::Result<bool> {
        let Some(path) = self.path("objects", name) else {
            return Ok(false);
        };
        let fits = self.store().is_some_and(|store| {
            store
                .open_bytes(name, bytes)
                .is_some_and(|plain| store.name_of(&plain) == name)
        });

        if fits {
            put_apart(&path, bytes)?;
        }

        Ok(fits)
    }

    fn largest(&self) -> usize {
        usize::try_from(LARGEST).unwrap_or(usize::MAX)
    }
}

fn wait_for_lock(notes_file: &Path) -> io::Result<Lock> {
    for _ in 0..100 {
        match Lock::take(notes_file) {
            Err(SyncError::Busy) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(error) => return Err(io::Error::other(error)),
            Ok(lock) => return Ok(lock),
        }
    }

    Err(io::ErrorKind::WouldBlock.into())
}

// region:    --- Tests

#[cfg(test)]
#[path = "linked_tests.rs"]
mod tests;

// endregion: --- Tests
