//! The same notes on several computers, through a folder that something else carries between
//! them: Syncthing, Dropbox, Nextcloud, a USB stick. Everything in it is encrypted with a key
//! that only a password opens.
//!
//! In the folder [`NAME`]:
//!
//! * `key`: the key, wrapped with the password (Argon2id). Written once.
//! * `devices/<id>`: what one computer has: for each note a clock and the name of its contents.
//!   Only that computer writes it, so two never write the same file.
//! * `objects/<name>`: a note, a picture. Named by a keyed hash of what is in it, and never
//!   changed.
//!
//! A clock counts each computer's changes of a note. Of two versions, one is newer when its clock
//! is nowhere behind; when each is ahead somewhere, both were changed apart and are put together
//! by [`super::merge`]. A computer that missed a round, or a folder that arrives in pieces, only
//! makes it take longer.
//!
//! The vault can go along: its file as a whole, encrypted as it is, with a clock of its own. A newer
//! one replaces an older one also while it is locked. Two that were changed apart wait until it is
//! unlocked, because only then can they be put together.

#[cfg(not(target_arch = "wasm32"))]
pub mod linked;
pub mod phone;
pub mod wifi;

use super::{Marks, Note, Notes, Place, files, history, merge, set};
use crate::{
    Secret, Vault, VaultKey, disk, new_id,
    totp::base32,
    vault::{
        Kdf, Key, MIN_PASSWORD, NONCE, SALT, VaultError, WRAP,
        apart::{self, Together},
        encode, open, random, seal_with, take, to_key, wrap,
    },
};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashSet, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// The folder made in the one that was chosen.
pub const NAME: &str = "Aujar Sync";
/// A sheet of this computer that it does not know: it was put back from a backup. By its name, in
/// a folder of its own, where only [`linked`] writes and [`run`] looks.
const PARTED: &str = "parted";
const MAGIC: &[u8; 4] = b"AJS1";
/// What the files say about themselves. A higher one is from a later Aujar.
const VERSION: u32 = 2;
/// Of files without anything that an Aujar before [`VERSION`] does not know.
const PLAIN: u32 = 1;
const PAD: usize = 512;
/// What the code that connects a computer starts with.
pub const CODE: &str = "AUJAR-SYNC:1:";
/// The largest file read from the folder: a kept file and what encryption adds.
const LARGEST: u64 = files::LARGEST + 4096;
/// How long contents stay that no computer names any more: one that comes back may still ask.
const KEEP: u64 = 7 * 86_400;
/// A lock older than this is from a run that was stopped.
const STALE: Duration = Duration::from_secs(5 * 60);
/// This many notes gone at once, and more than half of them, is not believed without asking.
const MANY: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("Sync is not set up")]
    Off,
    #[error("The folder {} is not there now", .0.display())]
    NotThere(PathBuf),
    #[error("Wrong sync password")]
    WrongPassword,
    #[error("This code is for another sync folder, or not complete")]
    WrongCode,
    #[error("The other computers have no other vault now. Sync again")]
    NoOtherVault,
    #[error("The vault: {0}")]
    Vault(#[from] VaultError),
    #[error("The password needs at least {MIN_PASSWORD} characters")]
    ShortPassword,
    #[error("The folder is still being copied to this computer. Try again when it is complete")]
    Incomplete,
    #[error(
        "The folder was set up again with another password. Stop syncing here, then start again"
    )]
    OtherKey,
    #[error("Another computer has a newer Aujar. Update this one to go on")]
    NewerAujar,
    #[error("{0} notes are gone from this computer")]
    ManyGone(usize),
    #[error("Another sync is still running")]
    Busy,
    #[error("The sync folder is damaged")]
    Damaged,
    #[error("The computer does not know this phone any more. Connect it again")]
    Stranger,
    #[error(
        "A device was removed, so your notes have a new key, which older apps cannot take. Update \
         Aujar Notes on the phone, then use Add a phone"
    )]
    NewKey,
    #[error("Could not encrypt the notes")]
    Crypto,
    #[error("{0}")]
    Io(#[from] io::Error),
}

type Result<T> = std::result::Result<T, SyncError>;

impl From<serde_json::Error> for SyncError {
    fn from(error: serde_json::Error) -> Self {
        Self::Io(error.into())
    }
}

/// What to do when many notes are gone from here at once: see [`SyncError::ManyGone`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Gone {
    #[default]
    Ask,
    /// They were lost: take them from the folder again.
    BringBack,
    /// They were deleted: delete them on the other computers too.
    Delete,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Notes changed here by another computer.
    pub received: usize,
    /// Notes the others get from here.
    pub sent: usize,
    /// Changed on two computers so that both versions are kept: the names of the second ones.
    pub twice: Vec<String>,
    /// Empty folders, or what is set for folders, changed.
    pub folders: bool,
    /// Notes and files that have not arrived in the folder yet.
    pub waiting: usize,
    /// The vault here is a newer one now.
    pub vault_changed: bool,
    /// Why the vaults are not the same yet.
    pub vault_waits: Option<VaultWaits>,
}

/// What the vault waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultWaits {
    /// It was changed on two computers: it has to be unlocked to put them together.
    Unlock,
    /// The other computers have another one, made on its own: see [`join_vaults`].
    Other,
    Failed(String),
}

/// The vault on this computer, for [`run`].
#[derive(Debug, Clone, Copy)]
pub struct VaultHere<'a> {
    pub path: &'a Path,
    /// While it is unlocked.
    pub key: Option<&'a VaultKey>,
}

/// A computer that takes part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// When it last had something new.
    pub at: u64,
    /// This computer.
    pub here: bool,
}

type Clock = BTreeMap<String, u64>;

/// Which version of a note a computer has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    clock: Clock,
    /// Its contents; none once it is deleted for good.
    #[serde(skip_serializing_if = "Option::is_none")]
    object: Option<String>,
    /// The computer it was last changed on.
    by: String,
    /// Versions it was made from, the newest last. Two that were changed apart are put together by
    /// what each made of the last one they have in common.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    past: Vec<Past>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Past {
    clock: Clock,
    object: String,
}

/// Versions remembered beside those that another computer still has. Any older one will do too.
const PAST: usize = 6;

impl Record {
    /// Count a change made on `device`. `others` are the versions other computers have.
    fn change(&mut self, device: &str, object: Option<String>, others: &[&Clock]) {
        self.leave(others);
        *self.clock.entry(device.to_owned()).or_default() += 1;
        self.object = object;
        device.clone_into(&mut self.by);
    }

    /// What it is now is a version of the past.
    fn leave(&mut self, others: &[&Clock]) {
        if let Some(object) = &self.object
            && self.past.iter().all(|past| past.clock != self.clock)
        {
            self.past.push(Past {
                clock: self.clock.clone(),
                object: object.clone(),
            });
        }

        self.past.sort_by_cached_key(|past| age(&past.clock));

        let last = self.past.len().saturating_sub(PAST);
        let had: Vec<Option<usize>> = others
            .iter()
            .map(|other| self.past.iter().rposition(|past| is_in(&past.clock, other)))
            .collect();
        let mut at = 0;

        self.past.retain(|_| {
            at += 1;
            at > last || had.contains(&Some(at - 1))
        });
    }

    /// Go on from `other`, which is newer.
    fn follow(&mut self, other: &Self, others: &[&Clock]) {
        self.leave(others);

        let past = std::mem::take(&mut self.past);

        *self = other.clone();
        self.remember(past);
    }

    /// Take in the clock and the past of `other`.
    fn join(&mut self, other: &Self) {
        join(&mut self.clock, &other.clock);
        self.remember(other.past.clone());
    }

    /// See [`Sheet::part_from`].
    fn part_from(&mut self, there: &Self, old: &str, new: &str) {
        let Some(count) = self.clock.get(old).copied() else {
            return;
        };
        let is_known = |clock: &Clock, object: &Option<String>| {
            (there.clock == *clock && there.object == *object)
                || there
                    .past
                    .iter()
                    .any(|past| past.clock == *clock && Some(&past.object) == object.as_ref())
        };

        // The same change, or one that the other went on from.
        if is_known(&self.clock, &self.object) {
            return;
        }

        // The last that both had.
        let common = self
            .past
            .iter()
            .filter(|past| is_known(&past.clock, &Some(past.object.clone())))
            .filter_map(|past| past.clock.get(old).copied())
            .max()
            .unwrap_or(0)
            .min(count);

        if common == 0 {
            self.clock.remove(old);
        } else {
            self.clock.insert(old.to_owned(), common);
        }

        self.clock.insert(new.to_owned(), 1);

        let clock = &self.clock;

        self.past.retain(|past| is_in(&past.clock, clock));

        if self.by == old {
            new.clone_into(&mut self.by);
        }
    }

    fn remember(&mut self, past: Vec<Past>) {
        for one in past {
            if self.past.iter().all(|known| known.clock != one.clock) {
                self.past.push(one);
            }
        }

        self.past.sort_by_cached_key(|past| age(&past.clock));
    }

    /// The contents of the versions both come from, the newest first.
    fn common<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a str> {
        let mut both: Vec<&Past> = self
            .past
            .iter()
            .chain(&other.past)
            .filter(|past| is_in(&past.clock, &self.clock) && is_in(&past.clock, &other.clock))
            .collect();

        both.sort_by_cached_key(|past| std::cmp::Reverse(age(&past.clock)));
        both.into_iter().map(|past| past.object.as_str())
    }
}

/// Orders versions so that a newer one comes after those it was made from, and the same on every
/// computer.
fn age(clock: &Clock) -> (u64, Vec<(String, u64)>) {
    (
        clock.values().sum(),
        clock
            .iter()
            .map(|(id, count)| (id.clone(), *count))
            .collect(),
    )
}

/// Whether the version `past` is part of `clock`.
fn is_in(past: &Clock, clock: &Clock) -> bool {
    compare(past, clock).is_some_and(|order| order.is_le())
}

/// The versions the other computers have of what `of` gives.
fn clocks<'a>(
    others: &'a BTreeMap<String, Sheet>,
    of: impl Fn(&'a Sheet) -> Option<&'a Record>,
) -> Vec<&'a Clock> {
    others
        .values()
        .filter_map(of)
        .map(|record| &record.clock)
        .collect()
}

/// What one computer has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Sheet {
    version: u32,
    name: String,
    at: u64,
    notes: BTreeMap<String, Record>,
    folders: Record,
    /// The vault's file; nothing when it does not go along.
    vault: Record,
    /// `files/<name>` and its contents.
    files: BTreeMap<String, String>,
}

impl Sheet {
    /// `there` was written by another one that went by the same name `old`, and this computer
    /// counts under `new` from now on. What both counted under `old` since they went apart are
    /// different changes with the same number: here they get the new name, or one of the two
    /// would be taken for the other and be lost.
    fn part_from(&mut self, there: &Self, old: &str, new: &str) {
        let nothing = Record::default();

        for (id, record) in &mut self.notes {
            record.part_from(there.notes.get(id).unwrap_or(&nothing), old, new);
        }

        self.folders.part_from(&there.folders, old, new);
        self.vault.part_from(&there.vault, old, new);
    }
}

/// The folders without notes, and what is set for folders.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Folders {
    kept: Vec<String>,
    marks: Marks,
}

/// What a note was here after the last run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    /// Its contents as this Aujar writes them.
    object: String,
    trashed: bool,
}

/// What this computer knows, in a file beside the notes. The key is in it: whoever reads this file
/// can read the notes beside it as well.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    folder: PathBuf,
    device: String,
    key: Secret,
    /// Later keys, the newest last: with Aujar Link there is a new one when a device is removed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    newer: Vec<Secret>,
    /// The wrapped key in the folder, to know it again.
    lock: String,
    sheet: Sheet,
    /// The sheet as it was last written to the folder.
    published: String,
    seen: BTreeMap<String, Seen>,
    seen_folders: String,
    /// The vault goes along.
    with_vault: bool,
    seen_vault: String,
    /// Contents this computer does not name any more, and since when.
    dropped: BTreeMap<String, u64>,
}

fn state_path(notes_file: &Path) -> PathBuf {
    notes_file.with_file_name("sync.json")
}

impl State {
    fn load(notes_file: &Path) -> Result<Self> {
        match fs::read(state_path(notes_file)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(SyncError::Off),
            Err(error) => Err(error.into()),
        }
    }

    fn save(&self, notes_file: &Path) -> Result<()> {
        disk::replace_only(&state_path(notes_file), &serde_json::to_vec(self)?)?;
        Ok(())
    }

    fn store(&self) -> Result<Store> {
        let read = |key: &Secret| {
            unhex(key.reveal())
                .and_then(|key| to_key(&key))
                .ok_or(SyncError::Damaged)
        };
        let mut store = Store::new(self.folder.join(NAME), &read(&self.key)?);

        for key in &self.newer {
            store.add_key(&read(key)?);
        }

        Ok(store)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// An id or a name made here: safe as the name of a file.
fn is_plain(name: &str) -> bool {
    (16..=64).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// One run at a time, also of another process.
struct Lock(PathBuf);

impl Lock {
    fn take(notes_file: &Path) -> Result<Self> {
        let path = notes_file.with_file_name("sync.lock");
        let old = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > STALE));

        if old {
            let _ = fs::remove_file(&path);
        }

        match fs::File::options().write(true).create_new(true).open(&path) {
            Ok(_) => Ok(Self(path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(SyncError::Busy),
            Err(error) => Err(error.into()),
        }
    }

    /// Still at it.
    fn touch(&self) {
        let _ = fs::File::options()
            .write(true)
            .open(&self.0)
            .and_then(|file| file.set_modified(SystemTime::now()));
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Files of the folder that were handed over, where this program cannot read it itself.
#[derive(Default)]
struct Held {
    /// By folder and name: `objects/<name>`.
    files: BTreeMap<String, Vec<u8>>,
    /// What was looked for and is not among them.
    missing: RefCell<BTreeSet<String>>,
}

/// The encrypted folder.
struct Store {
    root: PathBuf,
    /// In place of what is at `root`.
    held: Option<Held>,
    /// What everything new is encrypted with.
    seal: Key,
    nonces: Key,
    /// What older files are encrypted with.
    older: Vec<Key>,
    /// Always of the first key: the same contents keep their name.
    names: Key,
}

/// A key for one use, made from the key of the folder.
fn sub(key: &Key, name: &str) -> Key {
    Key::new(keyed(key, &[b"aujar sync", name.as_bytes()]))
}

fn keyed(key: &Key, parts: &[&[u8]]) -> [u8; 32] {
    // A key of any length is fine for HMAC.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key.as_slice()) else {
        unreachable!("HMAC takes any key")
    };

    for part in parts {
        mac.update(&(part.len() as u64).to_le_bytes());
        mac.update(part);
    }

    mac.finalize().into_bytes().into()
}

/// The bytes of a file in the folder; `None` when it is not there or is nothing to read.
fn read_plain(path: &Path) -> Option<Vec<u8>> {
    // Not through a link: the folder is not only ours.
    let meta = fs::symlink_metadata(path).ok()?;

    (meta.is_file() && meta.len() <= LARGEST).then_some(())?;
    fs::read(path).ok()
}

/// Write in one step. Not with the permissions of [`disk::replace`]: a USB stick has none.
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }

    let part = path.with_extension("part");

    disk::write_private(&part, bytes)?;
    fs::rename(&part, path)
}

impl Store {
    fn new(root: PathBuf, key: &Key) -> Self {
        Self {
            root,
            held: None,
            seal: sub(key, "seal"),
            nonces: sub(key, "nonces"),
            older: Vec::new(),
            names: sub(key, "names"),
        }
    }

    /// Encrypt with this one from now on.
    fn add_key(&mut self, key: &Key) {
        self.nonces = sub(key, "nonces");
        self.older
            .push(std::mem::replace(&mut self.seal, sub(key, "seal")));
    }

    fn name_of(&self, bytes: &[u8]) -> String {
        hex(&keyed(&self.names, &[bytes])[..20])
    }

    fn object(&self, name: &str) -> PathBuf {
        self.root.join("objects").join(name)
    }

    fn sheet(&self, device: &str) -> PathBuf {
        self.root.join("devices").join(device)
    }

    /// Encrypt for the file `name`, which then cannot stand in for another one.
    fn seal(&self, name: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        let length = (bytes.len() as u64).to_le_bytes();
        let padded = (length.len() + bytes.len()).div_ceil(PAD) * PAD;
        let mut plain = Vec::with_capacity(padded);

        plain.extend_from_slice(&length);
        plain.extend_from_slice(bytes);
        plain.resize(padded, 0);

        // Made from the text: the same file from two computers is the same to the byte, and no
        // other text ever has it.
        let mut nonce = [0; NONCE];

        nonce.copy_from_slice(&keyed(&self.nonces, &[name.as_bytes(), &plain])[..NONCE]);
        seal_with(nonce, &self.seal, name.as_bytes(), &plain).map_err(|_| SyncError::Crypto)
    }

    /// The bytes of `<folder>/<name>`.
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        let Some(held) = &self.held else {
            return read_plain(path);
        };
        let name = path
            .strip_prefix(&self.root)
            .ok()?
            .to_str()?
            .replace('\\', "/");
        let file = held.files.get(&name).cloned();

        if file.is_none() {
            held.missing.borrow_mut().insert(name);
        }

        file
    }

    fn list(&self, folder: &str) -> io::Result<Vec<String>> {
        let Some(held) = &self.held else {
            return list(&self.root.join(folder));
        };

        Ok(held
            .files
            .keys()
            .filter_map(|path| path.strip_prefix(folder)?.strip_prefix('/'))
            .filter(|name| is_plain(name))
            .map(str::to_owned)
            .collect())
    }

    fn open(&self, name: &str, path: &Path) -> Option<Vec<u8>> {
        self.open_bytes(name, &self.read(path)?)
    }

    fn open_bytes(&self, name: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        let plain = std::iter::once(&self.seal)
            .chain(self.older.iter().rev())
            .find_map(|key| open(key, name.as_bytes(), sealed))?;
        let mut rest = plain.as_slice();
        let length = usize::try_from(u64::from_le_bytes(take(&mut rest)?)).ok()?;

        rest.get(..length).map(<[u8]>::to_vec)
    }

    fn read_object(&self, name: &str) -> Option<Vec<u8>> {
        is_plain(name).then(|| self.open(name, &self.object(name)))?
    }

    fn write_object(&self, name: &str, bytes: &[u8]) -> Result<()> {
        put(&self.object(name), &self.seal(name, bytes)?)?;
        Ok(())
    }

    fn read_json<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&self.read_object(name)?).ok()
    }

    /// The note `id` that `record` names.
    fn note(&self, id: &str, record: &Record) -> Option<Note> {
        self.read_json(record.object.as_deref()?)
            .filter(|note: &Note| note.id == id)
    }

    fn read_sheet(&self, device: &str) -> Option<Sheet> {
        serde_json::from_slice(&self.open(device, &self.sheet(device))?).ok()
    }

    /// Every computer's sheet that can be read, and how many cannot be yet.
    fn sheets(&self) -> Result<(BTreeMap<String, Sheet>, usize)> {
        let mut sheets = BTreeMap::new();
        let mut unreadable = 0;

        for file in self.list("devices")? {
            match self.read_sheet(&file) {
                Some(sheet) if sheet.version > VERSION => return Err(SyncError::NewerAujar),
                Some(sheet) => {
                    sheets.insert(file, sheet);
                }
                None => unreadable += 1,
            }
        }

        Ok((sheets, unreadable))
    }
}

/// The names in a folder that were made here. What another program put there is left alone.
fn list(folder: &Path) -> io::Result<Vec<String>> {
    let files = match fs::read_dir(folder) {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };

    Ok(files
        .flatten()
        .filter_map(|file| file.file_name().into_string().ok())
        .filter(|name| is_plain(name))
        .collect())
}

// ---- The key -------------------------------------------------------------------------------

/// The folder to work in when `chosen` was chosen: that one, or the one around it when the made
/// one itself was chosen.
fn around(chosen: &Path) -> &Path {
    match chosen.parent() {
        Some(parent) if chosen.ends_with(NAME) && chosen.join("key").exists() => parent,
        _ => chosen,
    }
}

/// Whether another computer has set up sync in `chosen`: then its password is asked for.
pub fn is_in_use(chosen: &Path) -> bool {
    around(chosen).join(NAME).join("key").is_file()
}

fn make_key(password: &str, kdf: Kdf) -> Result<(Key, Vec<u8>)> {
    let key = Key::new(random().map_err(|_| SyncError::Crypto)?);
    let file = key_file(&key, password, kdf)?;

    Ok((key, file))
}

fn key_file(key: &Key, password: &str, kdf: Kdf) -> Result<Vec<u8>> {
    let crypto = |_: VaultError| SyncError::Crypto;
    let salt: [u8; SALT] = random().map_err(crypto)?;
    let mut file = MAGIC.to_vec();

    for number in [kdf.memory_kib, kdf.passes, kdf.lanes] {
        file.extend_from_slice(&number.to_le_bytes());
    }

    file.extend_from_slice(&salt);

    let by_password = kdf.key(password, &salt).map_err(crypto)?;

    file.extend_from_slice(&wrap(&by_password, b"sync", key).map_err(crypto)?);
    Ok(file)
}

fn open_key(file: &[u8], password: &str) -> Result<Key> {
    let mut rest = file;
    let number = |rest: &mut &[u8]| take(rest).map(u32::from_le_bytes);
    let read = (|| {
        (take::<4>(&mut rest).as_ref() == Some(MAGIC)).then_some(())?;

        let kdf = Kdf {
            memory_kib: number(&mut rest)?,
            passes: number(&mut rest)?,
            lanes: number(&mut rest)?,
        };

        Some((kdf, take::<SALT>(&mut rest)?, take::<WRAP>(&mut rest)?))
    })();
    let (kdf, salt, wrapped) = read
        .filter(|(kdf, ..)| kdf.is_sane())
        .ok_or(SyncError::Damaged)?;
    let by_password = kdf.key(password, &salt).map_err(|_| SyncError::Crypto)?;

    open(&by_password, b"sync", &wrapped)
        .and_then(|key| to_key(&key))
        .ok_or(SyncError::WrongPassword)
}

fn mark_of(key: &Key, file: &[u8]) -> [u8; 8] {
    let mut mark = [0; 8];

    mark.copy_from_slice(&keyed(key, &[b"code", file])[..8]);
    mark
}

/// What another computer can be connected with in place of the password, shown as a QR code: the
/// key itself, and what tells that it is of this folder. Whoever has it can read the folder.
pub fn code(notes_file: &Path) -> Result<Secret> {
    let state = State::load(notes_file)?;

    if !state.newer.is_empty() {
        return Err(SyncError::NewKey);
    }

    let bytes = |text: &str| unhex(text).ok_or(SyncError::Damaged);
    let mut parts = zeroize::Zeroizing::new(bytes(state.key.reveal())?);
    let key = to_key(&parts).ok_or(SyncError::Damaged)?;

    parts.extend_from_slice(&mark_of(&key, &bytes(&state.lock)?));
    Ok(Secret::new(format!("{CODE}{}", encode(&parts).reveal())))
}

/// What follows [`CODE`]; `None` for a password.
fn read_code(text: &str) -> Option<&str> {
    let text = text.trim();

    text.get(..CODE.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(CODE))
        .then(|| &text[CODE.len()..])
}

fn check_code(code: &str, file: &[u8]) -> Result<Key> {
    let bytes = base32(code).ok_or(SyncError::WrongCode)?;
    let (key, mark) = bytes.split_at_checked(32).ok_or(SyncError::WrongCode)?;
    let key = to_key(key).ok_or(SyncError::WrongCode)?;

    if mark != mark_of(&key, file) {
        return Err(SyncError::WrongCode);
    }

    Ok(key)
}

/// Sync the notes through `chosen` from now on, with the password of the other computers or
/// their [`code`], or a new password when this is the first. `name` is what the others call this computer. Slow on
/// purpose, like the vault's. Nothing is copied before [`run`].
pub fn start(notes_file: &Path, chosen: &Path, password: &str, name: &str) -> Result<()> {
    start_with(notes_file, chosen, password, name, Kdf::STANDARD)
}

fn start_with(
    notes_file: &Path,
    chosen: &Path,
    password: &str,
    name: &str,
    kdf: Kdf,
) -> Result<()> {
    if !chosen.is_dir() {
        return Err(SyncError::NotThere(chosen.to_owned()));
    }

    let chosen = around(chosen);
    let root = chosen.join(NAME);
    let path = root.join("key");
    let (key, file) = match read_plain(&path) {
        Some(file) => match read_code(password) {
            Some(code) => (check_code(code, &file)?, file),
            None => (open_key(&file, password)?, file),
        },
        None if path.exists() => return Err(SyncError::Damaged),
        // Another computer's notes are there, but not its key: a new one would lock them out.
        None if root.join("devices").exists() || root.join("objects").exists() => {
            return Err(SyncError::Incomplete);
        }
        // A code of a folder that is not this one.
        None if read_code(password).is_some() => return Err(SyncError::WrongCode),
        None => {
            if password.chars().count() < MIN_PASSWORD {
                return Err(SyncError::ShortPassword);
            }

            let (key, file) = make_key(password, kdf)?;

            put(&path, &file)?;
            (key, file)
        }
    };
    let state = State {
        folder: chosen.to_owned(),
        device: new_id()?,
        key: Secret::new(hex(key.as_slice())),
        lock: hex(&file),
        sheet: Sheet {
            version: PLAIN,
            name: clean_name(name),
            ..Sheet::default()
        },
        ..State::default()
    };

    state.save(notes_file)
}

/// What the others call this computer.
fn clean_name(name: &str) -> String {
    let name: String = name.trim().chars().take(60).collect();

    if name.is_empty() {
        "Computer".to_owned()
    } else {
        name
    }
}

/// Do not sync any more. The notes stay, here and on the other computers, and so does the folder.
pub fn stop(notes_file: &Path) -> Result<()> {
    let _lock = Lock::take(notes_file)?;

    match fs::remove_file(state_path(notes_file)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// The folder that was chosen, when sync is on.
pub fn folder(notes_file: &Path) -> Option<PathBuf> {
    State::load(notes_file).ok().map(|state| state.folder)
}

/// Whether the vault goes along from this computer.
pub fn has_vault(notes_file: &Path) -> bool {
    State::load(notes_file).is_ok_and(|state| state.with_vault)
}

/// Let the vault go along, or not any more. The one on this computer stays as it is.
pub fn set_vault(notes_file: &Path, on: bool) -> Result<()> {
    let _lock = Lock::take(notes_file)?;
    let mut state = State::load(notes_file)?;

    if state.with_vault != on {
        state.with_vault = on;
        state.sheet.vault = Record::default();
        state.seen_vault = String::new();
        state.save(notes_file)?;
    }

    Ok(())
}

/// The other computers have a vault of their own ([`VaultWaits::Other`]): put the entries of the
/// one here, which is unlocked, into it. It opens with `password`, the master password of the
/// other one, from then on. Slow on purpose, like unlocking.
pub fn join_vaults(
    notes_file: &Path,
    vault: &Path,
    key: &VaultKey,
    password: &str,
) -> Result<Vault> {
    let _lock = Lock::take(notes_file)?;
    let mut state = State::load(notes_file)?;
    let store = state.store()?;
    let (sheets, _) = store.sheets()?;
    let own = fs::read(vault)?;
    let id = apart::identity(&own);
    let other = sheets.iter().find_map(|(device, sheet)| {
        if *device == state.device
            || compare(&state.sheet.vault.clock, &sheet.vault.clock)
                .is_some_and(|order| order.is_ge())
        {
            return None;
        }

        let file = store.read_object(sheet.vault.object.as_deref()?)?;

        (apart::identity(&file).is_some() && apart::identity(&file) != id)
            .then_some((&sheet.vault, file))
    });
    let (record, theirs) = other.ok_or(SyncError::NoOtherVault)?;
    let joined = apart::adopt(vault, key, &theirs, password)?;
    let object = store.name_of(&fs::read(vault)?);

    state.sheet.vault.join(record);
    state
        .sheet
        .vault
        .change(&state.device, Some(object.clone()), &[]);
    state.seen_vault = object;
    state.save(notes_file)?;
    Ok(joined)
}

/// The computers that take part, this one first.
pub fn devices(notes_file: &Path) -> Result<Vec<Device>> {
    let state = State::load(notes_file)?;
    let (sheets, _) = state.store()?.sheets()?;
    let mut devices: Vec<Device> = sheets
        .into_iter()
        .map(|(id, sheet)| Device {
            here: id == state.device,
            id,
            name: sheet.name,
            at: sheet.at,
        })
        .collect();

    devices.sort_by_key(|device| (!device.here, std::cmp::Reverse(device.at)));
    Ok(devices)
}

/// Take a computer that is not used any more off the list. Its notes are on the others; if it
/// syncs again it is back.
pub fn forget(notes_file: &Path, device: &str) -> Result<()> {
    let state = State::load(notes_file)?;

    if !is_plain(device) || device == state.device {
        return Ok(());
    }

    match fs::remove_file(state.store()?.sheet(device)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Changes when there may be something to do: the notes here, or a sheet in the folder, are not
/// what they were. `None` when sync is off.
pub fn stamp(notes_file: &Path, vault: &Path) -> Option<u64> {
    let folder = folder(notes_file)?;
    let mut hash = DefaultHasher::new();
    let of = |path: &Path| {
        let meta = fs::metadata(path).ok()?;

        Some((meta.modified().ok()?, meta.len()))
    };

    folder.hash(&mut hash);
    of(notes_file).hash(&mut hash);
    of(vault).hash(&mut hash);

    let devices = folder.join(NAME).join("devices");
    let mut names = list(&devices).unwrap_or_default();

    names.sort_unstable();

    for name in names {
        of(&devices.join(&name)).hash(&mut hash);
        name.hash(&mut hash);
    }

    Some(hash.finish())
}

// ---- A run ---------------------------------------------------------------------------------

/// `None` when each is ahead of the other somewhere.
fn compare(a: &Clock, b: &Clock) -> Option<std::cmp::Ordering> {
    let behind = |a: &Clock, b: &Clock| {
        a.iter()
            .any(|(device, count)| b.get(device).is_none_or(|other| other < count))
    };

    match (behind(b, a), behind(a, b)) {
        (false, false) => Some(std::cmp::Ordering::Equal),
        (true, false) => Some(std::cmp::Ordering::Less),
        (false, true) => Some(std::cmp::Ordering::Greater),
        (true, true) => None,
    }
}

fn join(clock: &mut Clock, other: &Clock) {
    for (device, count) in other {
        let own = clock.entry(device.clone()).or_default();

        *own = (*own).max(*count);
    }
}

fn bytes_of<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(value)?)
}

/// The version that could not be merged, as a note of its own. It gets the same id on every
/// computer that comes to this.
fn beside(note: &Note, store: &Store, from: &str) -> Result<(String, Note)> {
    let words = bytes_of(&(&note.title, &note.text, &note.checks, &note.sketch))?;
    let id = store.name_of(&[note.id.as_bytes(), &words].concat())[..16].to_owned();
    let mut copy = note.clone();

    copy.id.clone_from(&id);
    copy.title = format!("{} (from {from})", first_chars(note.heading()));
    copy.pinned = false;
    copy.locked = false;
    copy.set_reminder(None, None);
    Ok((id, copy))
}

fn first_chars(text: &str) -> String {
    text.chars().take(80).collect()
}

/// Bring the notes here and in the folder together.
pub fn run(notes_file: &Path, vault: VaultHere, now: u64, gone: Gone) -> Result<Report> {
    let lock = Lock::take(notes_file)?;
    let mut state = State::load(notes_file)?;
    let store = state.store()?;

    // Its drive or service is not there: do not start a new one in its place.
    match read_plain(&store.root.join("key")) {
        Some(key) if hex(&key) == state.lock => {}
        Some(_) => return Err(SyncError::OtherKey),
        None => return Err(SyncError::NotThere(store.root)),
    }

    let (mut others, unreadable) = store.sheets()?;

    // Someone else goes by this name: this folder was copied to another computer, or put back
    // from a backup. Two that count as one would undo each other's changes.
    let parted = store.root.join(PARTED).join(&state.device);
    // Also when it says the same as ours: the others do not take what follows on ours.
    let own = store.open(&state.device, &parted).or_else(|| {
        store
            .open(&state.device, &store.sheet(&state.device))
            .filter(|sheet| store.name_of(sheet) != state.published)
    });

    if let Some(sheet) = own {
        let old = std::mem::replace(&mut state.device, new_id()?);

        state.published = String::new();

        if let Ok(there) = serde_json::from_slice(&sheet) {
            state.sheet.part_from(&there, &old, &state.device);
            others.insert(old, there);
        }
    }

    others.remove(&state.device);

    let mut notes = Notes::open(notes_file)?;

    if state.sheet.notes.is_empty() {
        same_ids(&mut notes, &store, &others)?;
    }

    let folders = Folders {
        kept: notes.kept.clone(),
        marks: notes.marks.clone(),
    };
    let mut round = Round::new(&state, &store, notes.all(), folders, &others);

    round.changed_here(notes_file.exists(), gone)?;

    // What to go back to for notes that are changed again before the result is written.
    let scanned = round.sheet.clone();

    for (device, sheet) in &others {
        round.take_notes(device, sheet)?;
        round.take_folders(sheet)?;
        lock.touch();
    }

    let left = round.write(&mut notes, now)?;

    for id in &left {
        match scanned.notes.get(id) {
            Some(record) => round.sheet.notes.insert(id.clone(), record.clone()),
            None => round.sheet.notes.remove(id),
        };
    }

    let Round {
        sheet,
        seen,
        seen_folders,
        mut report,
        ..
    } = round;

    let before = std::mem::replace(&mut state.sheet, sheet);

    state.seen = seen;
    state.seen_folders = seen_folders;
    report.waiting += unreadable;
    // First what the notes here are now: if the rest fails, the next run goes on from it.
    state.save(notes_file)?;

    // Its name is another one now.
    if parted.is_file() {
        fs::remove_file(&parted)?;
    }

    copy_files(
        notes_file,
        &notes,
        &store,
        &mut state,
        &others,
        &mut report,
        &lock,
    )?;

    if state.with_vault {
        // Whatever is wrong with the vault, the notes go on.
        if let Err(error) = take_vault(vault, &store, &mut state, &others, &mut report) {
            report.vault_waits = Some(VaultWaits::Failed(error.to_string()));
        }

        state.save(notes_file)?;
    }

    publish(&notes, &store, &mut state, now, &lock)?;
    clean_up(&store, &mut state, &before, &others, now)?;
    state.save(notes_file)?;
    Ok(report)
}

/// The first run on a computer that has the same notes under other ids, as when both imported
/// them from the same place: they are the same notes from now on.
fn same_ids(notes: &mut Notes, store: &Store, others: &BTreeMap<String, Sheet>) -> Result<()> {
    let plain = |note: &Note| {
        bytes_of(&Note {
            id: String::new(),
            updated: 0,
            ..note.clone()
        })
    };
    let known: HashSet<&String> = others
        .values()
        .flat_map(|sheet| sheet.notes.keys())
        .collect();
    let mut here: BTreeMap<Vec<u8>, Vec<String>> = BTreeMap::new();

    for note in notes.all() {
        if !known.contains(&note.id) && !note.is_empty() {
            here.entry(plain(note)?).or_default().push(note.id.clone());
        }
    }

    if here.is_empty() {
        return Ok(());
    }

    let mut renamed: BTreeMap<String, String> = BTreeMap::new();
    let mut done = HashSet::new();

    for (id, record) in others.values().flat_map(|sheet| &sheet.notes) {
        if done.contains(id) || notes.get(id).is_some() {
            continue;
        }

        if let Some(note) = store.note(id, record)
            && let Some(old) = here.get_mut(&plain(&note)?).and_then(Vec::pop)
        {
            done.insert(id);
            renamed.insert(old, id.clone());
        }
    }

    if renamed.is_empty() {
        return Ok(());
    }

    let path = notes.path().to_owned();

    notes.change(|notes| {
        for note in notes {
            if let Some(id) = renamed.get(&note.id) {
                history::rename(&path, &note.id, id);
                note.id.clone_from(id);
            }
        }
    })?;
    Ok(())
}

/// One run, as far as it is only thought about: nothing is written before [`Round::write`].
struct Round<'a> {
    store: &'a Store,
    state: &'a State,
    others: &'a BTreeMap<String, Sheet>,
    before: BTreeMap<String, Note>,
    current: BTreeMap<String, Note>,
    folders_before: Folders,
    folders: Folders,
    sheet: Sheet,
    seen: BTreeMap<String, Seen>,
    seen_folders: String,
    report: Report,
}

impl<'a> Round<'a> {
    fn new(
        state: &'a State,
        store: &'a Store,
        notes: &[Note],
        folders: Folders,
        others: &'a BTreeMap<String, Sheet>,
    ) -> Self {
        let before: BTreeMap<String, Note> = notes
            .iter()
            // One written into the file by hand can have any id.
            .filter(|note| is_plain(&note.id))
            .map(|note| (note.id.clone(), note.clone()))
            .collect();

        Self {
            store,
            state,
            others,
            current: before.clone(),
            before,
            folders_before: folders.clone(),
            folders,
            sheet: state.sheet.clone(),
            seen: state.seen.clone(),
            seen_folders: state.seen_folders.clone(),
            report: Report::default(),
        }
    }

    /// Count what was changed on this computer since the last run.
    /// `there`: the notes' file exists.
    fn changed_here(&mut self, there: bool, gone: Gone) -> Result<()> {
        let me = &self.state.device;

        for (id, note) in &self.before {
            let object = self.store.name_of(&bytes_of(note)?);
            let seen = self.seen.entry(id.clone()).or_default();

            if seen.object != object {
                let record = self.sheet.notes.entry(id.clone()).or_default();

                let known = clocks(self.others, |sheet| sheet.notes.get(id));

                record.change(me, Some(object.clone()), &known);
                self.report.sent += 1;
            }

            *seen = Seen {
                object,
                trashed: note.place == Place::Trash,
            };
        }

        let alive = self
            .sheet
            .notes
            .values()
            .filter(|record| record.object.is_some())
            .count();
        let missing: Vec<String> = self
            .sheet
            .notes
            .iter()
            .filter(|(id, record)| record.object.is_some() && !self.before.contains_key(*id))
            .map(|(id, _)| id.clone())
            .collect();
        // From the Trash they go all the time.
        let sudden = missing
            .iter()
            .filter(|id| self.seen.get(*id).is_some_and(|seen| !seen.trashed))
            .count();
        let odd = (sudden >= MANY && sudden * 2 > alive) || (sudden > 0 && !there);

        if odd && gone == Gone::Ask {
            return Err(SyncError::ManyGone(sudden));
        }

        for id in missing {
            let Some(record) = self.sheet.notes.get_mut(&id) else {
                continue;
            };

            // Also those that were in the Trash: they were lost with the others.
            if gone == Gone::BringBack {
                match self.store.note(&id, record) {
                    Some(note) => {
                        self.see(&id, &note)?;
                        self.current.insert(id, note);
                    }
                    None => {
                        // Not in the folder now. Without a record, another computer's is new.
                        self.sheet.notes.remove(&id);
                        self.seen.remove(&id);
                        self.report.waiting += 1;
                    }
                }

                continue;
            }

            let known = clocks(self.others, |sheet| sheet.notes.get(&id));

            record.change(me, None, &known);
            self.seen.remove(&id);
            self.report.sent += 1;
        }

        let object = self.store.name_of(&bytes_of(&self.folders)?);

        // Nothing set and nothing known is nothing to tell.
        if object != self.seen_folders
            && !(self.folders == Folders::default() && self.sheet.folders.clock.is_empty())
        {
            let known = clocks(self.others, |sheet| Some(&sheet.folders));

            self.sheet.folders.change(me, Some(object.clone()), &known);
            self.report.folders = true;
        }

        self.seen_folders = object;
        Ok(())
    }

    fn see(&mut self, id: &str, note: &Note) -> Result<()> {
        self.seen.insert(
            id.to_owned(),
            Seen {
                object: self.store.name_of(&bytes_of(note)?),
                trashed: note.place == Place::Trash,
            },
        );
        Ok(())
    }

    /// Take in what another computer has.
    fn take_notes(&mut self, device: &str, sheet: &Sheet) -> Result<()> {
        let others = self.others;

        for (id, theirs) in &sheet.notes {
            if !is_plain(id) {
                continue;
            }

            let mine = self.sheet.notes.get(id).cloned().unwrap_or_default();
            let order = compare(&mine.clock, &theirs.clock);

            if matches!(
                order,
                Some(std::cmp::Ordering::Equal | std::cmp::Ordering::Greater)
            ) {
                continue;
            }

            let note = match &theirs.object {
                Some(_) => match self.store.note(id, theirs) {
                    Some(note) => Some(note),
                    None => {
                        self.report.waiting += 1;
                        continue;
                    }
                },
                None => None,
            };

            let known = clocks(others, |sheet| sheet.notes.get(id));
            let mut record = mine.clone();

            // Newer there.
            if order.is_some() {
                record.follow(theirs, &known);
                self.set(id, note, record)?;
                continue;
            }

            let here = self.current.get(id).cloned();

            record.leave(&known);
            record.join(theirs);

            // Changed in both places, to the same.
            if here == note {
                self.sheet.notes.insert(id.clone(), record);
                continue;
            }

            let result = match (here, note) {
                (Some(here), Some(note)) => {
                    let base = mine
                        .common(theirs)
                        .find_map(|object| self.store.read_json::<Note>(object));
                    let merged = merge::merge(base.as_ref(), &here, &note);

                    if let Some(other) = merged.other {
                        let by = if other == note {
                            &theirs.by
                        } else {
                            &record.by
                        };
                        let from = if *by == self.state.device {
                            self.sheet.name.clone()
                        } else {
                            others
                                .get(by)
                                .or_else(|| others.get(device))
                                .map_or_else(String::new, |sheet| sheet.name.clone())
                        };

                        self.add_beside(&other, &from)?;
                    }

                    Some(merged.note)
                }
                // Deleted for good on one computer and changed on the other: it stays, unless
                // all that happened to it was the Trash.
                (Some(note), None) | (None, Some(note)) => {
                    (note.place != Place::Trash).then_some(note)
                }
                (None, None) => None,
            };
            let object = match &result {
                Some(note) => Some(self.store.name_of(&bytes_of(note)?)),
                None => None,
            };

            record.change(&self.state.device, object, &known);
            self.set(id, result, record)?;
        }

        Ok(())
    }

    fn set(&mut self, id: &str, note: Option<Note>, record: Record) -> Result<()> {
        self.sheet.notes.insert(id.to_owned(), record);

        match note {
            Some(note) => {
                self.see(id, &note)?;
                self.current.insert(id.to_owned(), note);
            }
            None => {
                self.seen.remove(id);
                self.current.remove(id);
            }
        }

        Ok(())
    }

    /// Keep the version that could not be merged beside the note.
    fn add_beside(&mut self, note: &Note, from: &str) -> Result<()> {
        let (id, copy) = beside(note, self.store, from)?;

        // Another computer was faster, or it was looked at and deleted.
        if self.sheet.notes.contains_key(&id) {
            return Ok(());
        }

        let mut record = Record::default();
        let object = self.store.name_of(&bytes_of(&copy)?);

        record.change(&self.state.device, Some(object), &[]);
        self.report.twice.push(copy.title.clone());
        self.set(&id, Some(copy), record)
    }

    fn take_folders(&mut self, sheet: &Sheet) -> Result<()> {
        let theirs = &sheet.folders;
        let order = compare(&self.sheet.folders.clock, &theirs.clock);

        if matches!(
            order,
            Some(std::cmp::Ordering::Equal | std::cmp::Ordering::Greater)
        ) {
            return Ok(());
        }

        let read = |record: &Record| -> Option<Folders> {
            self.store.read_json(record.object.as_deref()?)
        };
        let Some(new) = read(theirs) else {
            self.report.waiting += 1;
            return Ok(());
        };

        self.report.folders |= new != self.folders;

        let known = clocks(self.others, |sheet| Some(&sheet.folders));
        let record = &mut self.sheet.folders;

        if order.is_some() {
            record.follow(theirs, &known);
            self.folders = new;
        } else {
            let base = record
                .common(theirs)
                .find_map(|object| self.store.read_json(object))
                .unwrap_or_default();

            record.leave(&known);
            record.join(theirs);

            if new != self.folders {
                self.folders = both_folders(base, self.folders.clone(), new);

                let object = self.store.name_of(&bytes_of(&self.folders)?);

                record.change(&self.state.device, Some(object), &known);
            }
        }

        self.seen_folders = self.store.name_of(&bytes_of(&self.folders)?);
        Ok(())
    }

    /// Write what changed into the notes. Gives the ids of those that were changed here in the
    /// meantime: they wait for the next run.
    fn write(&mut self, notes: &mut Notes, now: u64) -> Result<Vec<String>> {
        let ids: BTreeSet<&String> = self.before.keys().chain(self.current.keys()).collect();
        let changed: Vec<String> = ids
            .into_iter()
            .filter(|id| self.before.get(*id) != self.current.get(*id))
            .cloned()
            .collect();
        let folders = self.folders != self.folders_before;

        if changed.is_empty() && !folders {
            return Ok(Vec::new());
        }

        for id in &changed {
            // The text from before can be brought back here.
            if let (Some(old), Some(new)) = (self.before.get(id), self.current.get(id)) {
                let _ = history::keep(notes.path(), old, new, false, now);
            }
        }

        let (left, folders_left) = notes.change_file(|file| {
            let mut left = Vec::new();

            for id in &changed {
                let at = file.notes.iter().position(|note| note.id == *id);

                if at.map(|at| &file.notes[at]) != self.before.get(id) {
                    left.push(id.clone());
                    continue;
                }

                match (at, self.current.get(id)) {
                    (Some(at), Some(note)) => file.notes[at] = note.clone(),
                    (None, Some(note)) => file.notes.push(note.clone()),
                    (Some(at), None) => {
                        file.notes.remove(at);
                    }
                    (None, None) => {}
                }
            }

            let same =
                file.folders == self.folders_before.kept && file.marks == self.folders_before.marks;

            if folders && same {
                file.folders.clone_from(&self.folders.kept);
                file.marks.clone_from(&self.folders.marks);
            }

            (left, folders && !same)
        })?;

        if folders_left {
            // Theirs is not in the notes: ask again next time.
            self.sheet.folders = self.state.sheet.folders.clone();
            self.seen_folders = self.state.seen_folders.clone();
        }

        for id in &left {
            match self.state.seen.get(id) {
                Some(seen) => self.seen.insert(id.clone(), seen.clone()),
                None => self.seen.remove(id),
            };
        }

        self.report.received = changed.len() - left.len();

        // What was deleted for good elsewhere is not kept here either.
        if changed.iter().any(|id| !self.current.contains_key(id)) {
            notes.drop_backup();
        }

        Ok(left)
    }
}

fn both_folders(mut base: Folders, mut a: Folders, mut b: Folders) -> Folders {
    let mut kept = merge::sets(&base.kept, &a.kept, &b.kept);
    let mut marks = Marks::default();

    kept.sort();

    for (((to, base), a), b) in marks
        .all()
        .into_iter()
        .zip(base.marks.all())
        .zip(a.marks.all())
        .zip(b.marks.all())
    {
        *to = merge::sets(base, a, b);
        to.sort();
    }

    // Two orders for one folder: one of them.
    for folder in marks.by_edit.clone() {
        set(&mut marks.by_date, &folder, false);
        set(&mut marks.by_title, &folder, false);
    }

    for folder in marks.by_date.clone() {
        set(&mut marks.by_title, &folder, false);
    }

    Folders { kept, marks }
}

/// Bring the vault here and in the folder together, as far as that can be done.
fn take_vault(
    here: VaultHere,
    store: &Store,
    state: &mut State,
    others: &BTreeMap<String, Sheet>,
    report: &mut Report,
) -> Result<()> {
    let read = || match fs::read(here.path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    let own = read()?;
    let known = clocks(others, |sheet| Some(&sheet.vault));
    let mut record = state.sheet.vault.clone();

    match &own {
        Some(own) => {
            if apart::identity(own).is_none() {
                return Err(VaultError::NotAVault.into());
            }

            let object = store.name_of(own);

            if object != state.seen_vault {
                record.change(&state.device, Some(object.clone()), &known);
                state.seen_vault = object;
            }
        }
        // There is none, or not any more: never a reason to delete the others.
        None => {
            record = Record::default();
            state.seen_vault = String::new();
        }
    }

    state.sheet.vault = record.clone();

    let mut current = own.clone();

    for sheet in others.values() {
        let theirs = &sheet.vault;
        let order = compare(&record.clock, &theirs.clock);

        if order.is_some_and(|order| order.is_ge()) {
            continue;
        }

        let Some(file) = theirs
            .object
            .as_deref()
            .and_then(|object| store.read_object(object))
            .filter(|file| apart::identity(file).is_some())
        else {
            report.waiting += 1;
            continue;
        };

        let Some(mine) = current.as_ref().filter(|_| order.is_none()) else {
            // Newer there.
            record.follow(theirs, &known);
            current = Some(file);
            continue;
        };

        if *mine != file {
            if apart::identity(mine) != apart::identity(&file) {
                report.vault_waits = Some(VaultWaits::Other);
                continue;
            }

            let Some(key) = here.key else {
                report.vault_waits = Some(VaultWaits::Unlock);
                continue;
            };
            let old = record
                .common(theirs)
                .find_map(|object| store.read_object(object));

            match apart::together(key, old.as_deref(), mine, &file)? {
                // Encrypted twice, it looks different: both computers take the same one.
                Together::Same => {
                    if theirs.object > record.object {
                        record.object.clone_from(&theirs.object);
                        current = Some(file);
                    }
                }
                Together::File(file) => {
                    record.leave(&known);
                    record.join(theirs);
                    record.change(&state.device, Some(store.name_of(&file)), &known);
                    current = Some(file);
                }
            }
        }

        record.join(theirs);
    }

    let Some(file) = current else {
        return Ok(());
    };

    if own.as_ref() != Some(&file) {
        // Changed here just now: the next run sees it.
        if read()? != own {
            report.waiting += 1;
            return keep_vault(store, own.as_deref());
        }

        disk::replace(here.path, &file)?;
        report.vault_changed = true;
    }

    state.seen_vault = store.name_of(&file);
    record.object = Some(state.seen_vault.clone());
    state.sheet.vault = record;
    keep_vault(store, Some(&file))
}

fn keep_vault(store: &Store, file: Option<&[u8]>) -> Result<()> {
    if let Some(file) = file {
        let object = store.name_of(file);

        if !store.object(&object).is_file() {
            store.write_object(&object, file)?;
        }
    }

    Ok(())
}

/// Put the pictures and files of the notes into the folder, and take out those that are not here.
fn copy_files(
    notes_file: &Path,
    notes: &Notes,
    store: &Store,
    state: &mut State,
    others: &BTreeMap<String, Sheet>,
    report: &mut Report,
    lock: &Lock,
) -> Result<()> {
    let there: HashSet<String> = list(&store.root.join("objects"))?.into_iter().collect();
    let named: BTreeSet<String> = notes.all().iter().flat_map(|note| note.files()).collect();
    let mut known = BTreeMap::new();

    for name in named {
        let Some(file) = files::find(notes_file, &name) else {
            continue;
        };
        let object = state
            .sheet
            .files
            .get(&name)
            .or_else(|| others.values().find_map(|sheet| sheet.files.get(&name)))
            .cloned();
        let here = file.is_file();

        match object {
            Some(object) if here && there.contains(&object) => {
                known.insert(name, object);
            }
            _ if here => {
                let bytes = fs::read(&file)?;
                let object = store.name_of(&bytes);

                if !there.contains(&object) {
                    store.write_object(&object, &bytes)?;
                    lock.touch();
                }

                known.insert(name, object);
            }
            Some(object) => match store.read_object(&object) {
                Some(bytes) => {
                    disk::replace_only(&file, &bytes)?;
                    lock.touch();
                    known.insert(name, object);
                }
                None => report.waiting += 1,
            },
            // Lost before sync was on: no computer has it.
            None => {}
        }
    }

    state.sheet.files = known;
    Ok(())
}

/// An Aujar that does not know the shelf would write its notes without it, which looks as if the
/// things on it were taken off. It has to stop, but only when there is a shelf.
fn version_of<'a>(notes: impl IntoIterator<Item = &'a Note>) -> u32 {
    if notes.into_iter().any(|note| !note.gathered.is_empty()) {
        VERSION
    } else {
        PLAIN
    }
}

/// Write the contents that are not in the folder yet, and then the sheet that names them.
fn publish(notes: &Notes, store: &Store, state: &mut State, now: u64, lock: &Lock) -> Result<()> {
    let there: HashSet<String> = list(&store.root.join("objects"))?.into_iter().collect();
    let missing = |record: &Record| {
        record
            .object
            .as_ref()
            .is_some_and(|object| !there.contains(object))
    };

    for (id, record) in &mut state.sheet.notes {
        if !missing(record) {
            continue;
        }

        // Changed again just now: the next run writes it.
        let Some(note) = notes.get(id) else {
            continue;
        };
        let bytes = bytes_of(note)?;
        let object = store.name_of(&bytes);

        if state.seen.get(id).is_none_or(|seen| seen.object != object) {
            continue;
        }

        store.write_object(&object, &bytes)?;
        record.object = Some(object);
        lock.touch();
    }

    if missing(&state.sheet.folders) {
        let bytes = bytes_of(&Folders {
            kept: notes.kept.clone(),
            marks: notes.marks.clone(),
        })?;
        let object = store.name_of(&bytes);

        if object == state.seen_folders {
            store.write_object(&object, &bytes)?;
            state.sheet.folders.object = Some(object);
        }
    }

    state.sheet.version = version_of(notes.all());

    if store.name_of(&bytes_of(&state.sheet)?) == state.published
        && store.sheet(&state.device).is_file()
    {
        return Ok(());
    }

    state.sheet.at = now;

    let bytes = bytes_of(&state.sheet)?;

    put(
        &store.sheet(&state.device),
        &store.seal(&state.device, &bytes)?,
    )?;
    state.published = store.name_of(&bytes);
    Ok(())
}

/// The contents a sheet names.
fn names(sheet: &Sheet) -> impl Iterator<Item = &String> {
    sheet
        .notes
        .values()
        .chain([&sheet.folders, &sheet.vault])
        .flat_map(|record| {
            let past = record.past.iter().map(|past| &past.object);

            record.object.iter().chain(past)
        })
        .chain(sheet.files.values())
}

/// Delete contents this computer once named and no computer names any more, after a while. Never
/// others: they may belong to a sheet that has not arrived yet.
fn clean_up(
    store: &Store,
    state: &mut State,
    before: &Sheet,
    others: &BTreeMap<String, Sheet>,
    now: u64,
) -> Result<()> {
    let used: HashSet<&String> = others
        .values()
        .chain([&state.sheet])
        .flat_map(names)
        .collect();

    for object in names(before) {
        if !used.contains(object) {
            state.dropped.entry(object.clone()).or_insert(now);
        }
    }

    let mut left = BTreeMap::new();

    for (object, since) in std::mem::take(&mut state.dropped) {
        if used.contains(&object) {
            continue;
        }

        if now.saturating_sub(since) < KEEP {
            left.insert(object, since);
        } else if is_plain(&object) {
            match fs::remove_file(store.object(&object)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
    }

    state.dropped = left;
    Ok(())
}

// region:    --- Tests

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;

// endregion: --- Tests
