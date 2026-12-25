//! The vault file, designed after NexDesk's vault (a separate file with its own password).
//!
//! * One random 256-bit *data key* encrypts the entries (XChaCha20-Poly1305, a new nonce at
//!   every save).
//! * The data key is stored twice, wrapped: under a key derived from the **master password**
//!   (Argon2id, random salt) and under a random **recovery key** that is shown once. Either one
//!   opens the vault; neither is stored anywhere, so without them nobody can read it.
//! * The header is authenticated: a changed file does not open.
//! * The entries are padded, so the file's size does not tell how many there are.
//!
//! Layout (integers little-endian):
//! `"AJV1" | m_kib u32 | t u32 | p u32 | salt[16] | n1[24] | wrap1[48] | n2[24] | wrap2[48]`,
//! then `nb[24] | body`, where the body is `length u32 | entries as JSON | zeros`.

pub(crate) mod apart;

use crate::{Address, Card, Secret, disk, new_id, notes::TRASH_DAYS};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"AJV1";
pub(crate) const SALT: usize = 16;
pub(crate) const NONCE: usize = 24;
/// A wrapped data key: nonce, key and authentication tag.
pub(crate) const WRAP: usize = NONCE + 32 + 16;
/// Magic, key settings, salt and both wrapped keys.
const HEADER: usize = 4 + 12 + SALT + 2 * WRAP;
const PAD: usize = 512;
const DAY: u64 = 86_400;

/// Shortest master password.
pub const MIN_PASSWORD: usize = 8;
/// Old passwords kept per entry, for when a change on the website did not go through.
const OLD_PASSWORDS: usize = 5;
/// The largest vault file read.
const MAX_FILE: u64 = 64 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("Wrong master password")]
    WrongPassword,
    #[error("Wrong recovery key")]
    WrongRecoveryKey,
    #[error("The vault file is damaged")]
    Damaged,
    #[error("The master password needs at least {MIN_PASSWORD} characters")]
    ShortPassword,
    #[error("This is not an Aujar vault file")]
    NotAVault,
    #[error("Another program changed the vault: lock it and unlock it again")]
    Changed,
    #[error("There is already a vault here")]
    Exists,
    #[error("Could not encrypt the vault")]
    Crypto,
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

type Result<T> = std::result::Result<T, VaultError>;

/// What an entry is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A website's or app's sign-in.
    #[default]
    Login,
    /// A private note.
    Note,
    /// A payment card, in [`Item::card`].
    Card,
    /// In [`Item::address`].
    Address,
}

/// A password an entry had before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldPassword {
    pub password: Secret,
    /// When it was replaced, in seconds since the Unix epoch.
    pub until: u64,
}

/// One entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub password: Secret,
    pub url: String,
    /// The one-time code's secret (base32 or an `otpauth://` address).
    pub totp: Secret,
    pub notes: Secret,
    pub favorite: bool,
    pub created: u64,
    pub updated: u64,
    pub old_passwords: Vec<OldPassword>,
    pub labels: Vec<String>,
    /// When it went to the trash; it stays there for [`TRASH_DAYS`].
    pub trashed_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<Address>,
}

impl Item {
    /// Whether every word of `query` is in the title, the username or the address. Passwords
    /// and notes are never searched, so results cannot hint at them.
    pub fn matches(&self, query: &str) -> bool {
        let kept = match (&self.card, &self.address) {
            (Some(card), _) => format!("card {}", card.name()),
            (_, Some(address)) => format!("address {}", address.about()),
            _ => String::new(),
        };
        let text = format!("{} {} {} {kept}", self.title, self.username, self.url).to_lowercase();

        query
            .to_lowercase()
            .split_whitespace()
            .all(|word| text.contains(word))
    }

    /// The website to open: only `http(s)` addresses, with `https://` added when missing.
    pub fn web_address(&self) -> Option<String> {
        let url = self.url.trim();

        if url.is_empty() || url.contains(char::is_whitespace) {
            return None;
        }

        let lower = url.to_ascii_lowercase();

        if lower.starts_with("https://") || lower.starts_with("http://") {
            return Some(url.to_owned());
        }

        // `android://...`, `javascript:...`: not a website. `host:8443/path` is.
        let host = url.split('/').next().unwrap_or_default();
        let port_only = host
            .split_once(':')
            .is_none_or(|(_, port)| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()));

        (!url.contains("://") && host.contains('.') && port_only).then(|| format!("https://{url}"))
    }
}

/// How slow it is to try a master password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kdf {
    pub(crate) memory_kib: u32,
    pub(crate) passes: u32,
    pub(crate) lanes: u32,
}

impl Kdf {
    /// 64 MiB and 3 passes: a fraction of a second here, and as much for every guess.
    pub(crate) const STANDARD: Self = Self {
        memory_kib: 64 * 1024,
        passes: 3,
        lanes: 1,
    };

    /// A file from elsewhere must not make Aujar use gigabytes or run for minutes.
    pub(crate) fn is_sane(self) -> bool {
        (8..=1024 * 1024).contains(&self.memory_kib)
            && (1..=12).contains(&self.passes)
            && (1..=16).contains(&self.lanes)
            && self.memory_kib >= 8 * self.lanes
    }

    pub(crate) fn key(self, password: &str, salt: &[u8; SALT]) -> Result<Key> {
        let params = Params::new(self.memory_kib, self.passes, self.lanes, Some(32))
            .map_err(|_| VaultError::Damaged)?;
        let mut key = Zeroizing::new([0u8; 32]);

        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), salt, key.as_mut())
            .map_err(|_| VaultError::Crypto)?;

        Ok(key)
    }
}

pub(crate) type Key = Zeroizing<[u8; 32]>;

/// The readable part of the file.
#[derive(Clone)]
struct Header {
    kdf: Kdf,
    salt: [u8; SALT],
    by_password: [u8; WRAP],
    by_recovery: [u8; WRAP],
}

impl Header {
    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER);

        bytes.extend_from_slice(MAGIC);

        for number in [self.kdf.memory_kib, self.kdf.passes, self.kdf.lanes] {
            bytes.extend_from_slice(&number.to_le_bytes());
        }

        bytes.extend_from_slice(&self.salt);
        bytes.extend_from_slice(&self.by_password);
        bytes.extend_from_slice(&self.by_recovery);
        bytes
    }

    /// The header and the encrypted rest of the file at `path`.
    fn read(path: &Path) -> Result<(Self, Vec<u8>)> {
        if fs::metadata(path)?.len() > MAX_FILE {
            return Err(VaultError::NotAVault);
        }

        Self::parse(&fs::read(path)?)
    }

    fn parse(file: &[u8]) -> Result<(Self, Vec<u8>)> {
        let mut rest = file;

        if take::<4>(&mut rest).as_ref() != Some(MAGIC) {
            return Err(VaultError::NotAVault);
        }

        let header = (|| {
            Some(Self {
                kdf: Kdf {
                    memory_kib: u32::from_le_bytes(take(&mut rest)?),
                    passes: u32::from_le_bytes(take(&mut rest)?),
                    lanes: u32::from_le_bytes(take(&mut rest)?),
                },
                salt: take(&mut rest)?,
                by_password: take(&mut rest)?,
                by_recovery: take(&mut rest)?,
            })
        })()
        .filter(|header| header.kdf.is_sane())
        .ok_or(VaultError::Damaged)?;

        Ok((header, rest.to_vec()))
    }

    /// The data key, if `password` is the master password.
    fn unwrap_with_password(&self, password: &str) -> Result<Key> {
        let key = self.kdf.key(password, &self.salt)?;

        open(&key, b"master", &self.by_password)
            .and_then(|key| to_key(&key))
            .ok_or(VaultError::WrongPassword)
    }

    /// Wrap the data key with a new master password.
    fn set_password(&mut self, password: &str, data_key: &Key) -> Result<()> {
        self.salt = random()?;
        self.by_password = wrap(&self.kdf.key(password, &self.salt)?, b"master", data_key)?;
        Ok(())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Contents {
    items: Vec<Item>,
}

/// An unlocked vault. Dropping it wipes the key and the entries' secrets from memory.
pub struct Vault {
    path: PathBuf,
    header: Header,
    key: Key,
    items: Vec<Item>,
    /// The file as this vault last read or wrote it.
    seen: Cell<Option<(SystemTime, u64)>>,
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = fs::metadata(path).ok()?;

    Some((meta.modified().ok()?, meta.len()))
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Vault({} entries)", self.items.len())
    }
}

impl Vault {
    pub fn exists(path: &Path) -> bool {
        path.is_file()
    }

    /// Make a new, empty vault at `path`. Never replaces one. Returns it with the recovery key,
    /// which must be shown now: it is not kept.
    pub fn create(path: &Path, password: &str) -> Result<(Self, Secret)> {
        Self::create_with(path, password, Kdf::STANDARD)
    }

    pub(crate) fn create_with(path: &Path, password: &str, kdf: Kdf) -> Result<(Self, Secret)> {
        check_password(password)?;

        if path.exists() {
            return Err(VaultError::Exists);
        }

        let key: Key = Zeroizing::new(random()?);
        let recovery: Key = Zeroizing::new(random()?);
        let mut header = Header {
            kdf,
            salt: [0; SALT],
            by_password: [0; WRAP],
            by_recovery: wrap(&recovery, b"recovery", &key)?,
        };

        header.set_password(password, &key)?;

        let vault = Self {
            path: path.to_path_buf(),
            header,
            key,
            items: Vec::new(),
            seen: Cell::new(None),
        };

        vault.save(&vault.header, &vault.items)?;
        Ok((vault, encode_recovery(&recovery)))
    }

    /// Unlock with the master password. Slow on purpose: keep it off the UI thread.
    pub fn open(path: &Path, password: &str) -> Result<Self> {
        let (header, body) = Header::read(path)?;
        let key = header.unwrap_with_password(password)?;

        Self::read(path, header, key, &body)
    }

    /// Unlock with the recovery key. Ask for a new master password right after.
    pub fn open_with_recovery(path: &Path, recovery: &str) -> Result<Self> {
        let recovery = decode_recovery(recovery).ok_or(VaultError::WrongRecoveryKey)?;
        let (header, body) = Header::read(path)?;
        let key = open(&recovery, b"recovery", &header.by_recovery)
            .and_then(|key| to_key(&key))
            .ok_or(VaultError::WrongRecoveryKey)?;

        Self::read(path, header, key, &body)
    }

    pub(crate) fn open_with(path: &Path, key: Key) -> Result<Self> {
        let (header, body) = Header::read(path)?;

        Self::read(path, header, key, &body)
    }

    fn read(path: &Path, header: Header, key: Key, body: &[u8]) -> Result<Self> {
        let seen = stamp(path);
        let contents = contents(&header, &key, body)?;

        Ok(Self {
            path: path.to_path_buf(),
            header,
            key,
            items: contents.items,
            seen: Cell::new(seen),
        })
    }

    fn save(&self, header: &Header, items: &[Item]) -> Result<()> {
        // Saving writes everything: it must not undo what another program saved.
        if stamp(&self.path) != self.seen.get() {
            return Err(VaultError::Changed);
        }

        disk::replace(&self.path, &to_file(header, &self.key, items)?)?;
        self.seen.set(stamp(&self.path));
        Ok(())
    }

    /// Every entry that is not in the trash: favorites first, then by title.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.trashed_at.is_none())
    }

    /// The entries in the trash.
    pub fn trash(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.trashed_at.is_some())
    }

    pub fn get(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// The entries that match `query` (all of them when it is empty), without the trash.
    pub fn search(&self, query: &str) -> Vec<&Item> {
        self.items().filter(|item| item.matches(query)).collect()
    }

    /// Save `items` as the vault's entries; the ones in memory change only if that worked.
    fn commit(&mut self, mut items: Vec<Item>) -> Result<()> {
        sort(&mut items);
        self.save(&self.header, &items)?;
        self.items = items;
        Ok(())
    }

    /// Add `item`, or replace the one with its id. A changed password keeps the old one in the
    /// entry's history. Returns the id.
    pub fn put(&mut self, mut item: Item, now: u64) -> Result<String> {
        let mut items = self.items.clone();

        item.updated = now;

        match items.iter_mut().find(|old| old.id == item.id) {
            Some(old) if !item.id.is_empty() => {
                item.created = old.created;
                item.old_passwords = old.old_passwords.clone();

                if old.password != item.password && !old.password.is_empty() {
                    item.old_passwords.insert(
                        0,
                        OldPassword {
                            password: old.password.clone(),
                            until: now,
                        },
                    );
                    item.old_passwords.truncate(OLD_PASSWORDS);
                }

                let id = item.id.clone();

                *old = item;
                self.commit(items)?;
                Ok(id)
            }
            _ => {
                item.id = new_id()?;
                item.created = now;

                let id = item.id.clone();

                items.push(item);
                self.commit(items)?;
                Ok(id)
            }
        }
    }

    /// Put an entry in the trash (`Some(now)`) or take it out.
    pub fn set_trashed(&mut self, id: &str, at: Option<u64>) -> Result<()> {
        let mut items = self.items.clone();

        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            item.trashed_at = at;
            item.favorite &= at.is_none();
        }

        self.commit(items)
    }

    /// Delete what has been in the trash for [`TRASH_DAYS`], or all of it, for good.
    pub fn empty_trash(&mut self, older_than: Option<u64>) -> Result<()> {
        let gone = |item: &Item| match (item.trashed_at, older_than) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(at), Some(now)) => now.saturating_sub(at) >= TRASH_DAYS * DAY,
        };

        if !self.items.iter().any(gone) {
            return Ok(());
        }

        let mut items = self.items.clone();

        items.retain(|item| !gone(item));
        self.commit(items)?;

        let _ = fs::remove_file(disk::backup_path(&self.path));
        Ok(())
    }

    /// Delete an entry for good.
    pub fn remove(&mut self, id: &str) -> Result<()> {
        let mut items = self.items.clone();

        items.retain(|item| item.id != id);
        self.commit(items)?;

        // The version before the last save still holds it.
        let _ = fs::remove_file(disk::backup_path(&self.path));
        Ok(())
    }

    /// Add imported entries, leaving out those already here (same title, address, username and
    /// password). Returns how many were added and how many left out.
    pub fn import(&mut self, new: Vec<Item>, now: u64) -> Result<(usize, usize)> {
        let mut items = self.items.clone();
        let (mut added, mut skipped) = (0, 0);

        for mut item in new {
            let known = items.iter().any(|old| {
                old.title == item.title
                    && old.url == item.url
                    && old.username == item.username
                    && old.password == item.password
            });

            if known {
                skipped += 1;
                continue;
            }

            item.id = new_id()?;
            item.created = now;
            item.updated = now;
            items.push(item);
            added += 1;
        }

        if added > 0 {
            self.commit(items)?;
        }

        Ok((added, skipped))
    }

    /// Whether `password` is the master password. As slow as unlocking.
    pub fn is_password(&self, password: &str) -> bool {
        self.header.unwrap_with_password(password).is_ok()
    }

    /// Set a new master password. The recovery key stays valid.
    pub fn change_password(&mut self, new: &str) -> Result<()> {
        check_password(new)?;

        let mut header = self.header.clone();

        header.set_password(new, &self.key)?;
        self.save(&header, &self.items)?;
        self.header = header;

        // The version before still opens with the old password.
        let _ = fs::remove_file(disk::backup_path(&self.path));
        Ok(())
    }
}

/// Favorites first, then by title.
fn sort(items: &mut [Item]) {
    items.sort_by_key(|item| (!item.favorite, item.title.to_lowercase()));
}

/// The entries in the encrypted part of a file.
fn contents(header: &Header, key: &Key, body: &[u8]) -> Result<Contents> {
    let plain = open(key, &header.to_bytes(), body).ok_or(VaultError::Damaged)?;
    let mut rest = plain.as_slice();
    let length = take::<4>(&mut rest)
        .and_then(|length| usize::try_from(u32::from_le_bytes(length)).ok())
        .ok_or(VaultError::Damaged)?;
    let json = rest.get(..length).ok_or(VaultError::Damaged)?;

    serde_json::from_slice(json).map_err(|_| VaultError::Damaged)
}

/// The whole file, encrypted.
fn to_file(header: &Header, key: &Key, items: &[Item]) -> Result<Vec<u8>> {
    #[derive(Serialize)]
    struct Borrowed<'a> {
        items: &'a [Item],
    }

    let json = serde_json::to_vec(&Borrowed { items })
        .map(Zeroizing::new)
        .map_err(|_| VaultError::Crypto)?;
    let length = u32::try_from(json.len()).map_err(|_| VaultError::Crypto)?;
    // Room for everything at once: growing would leave copies of it in memory.
    let padded = (4 + json.len()).div_ceil(PAD) * PAD;
    let mut plain = Zeroizing::new(Vec::with_capacity(padded));

    plain.extend_from_slice(&length.to_le_bytes());
    plain.extend_from_slice(&json);
    plain.resize(padded, 0);

    let mut file = header.to_bytes();
    let body = seal(key, &file, &plain)?;

    file.extend_from_slice(&body);
    Ok(file)
}

pub(crate) fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(VaultError::ShortPassword);
    }

    Ok(())
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];

    getrandom::fill(&mut bytes).map_err(|_| VaultError::Crypto)?;
    Ok(bytes)
}

/// The first `N` bytes of `rest`, which then starts after them.
pub(crate) fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (first, after) = rest.split_first_chunk::<N>()?;

    *rest = after;
    Some(*first)
}

pub(crate) fn to_key(bytes: &[u8]) -> Option<Key> {
    bytes.try_into().ok().map(Zeroizing::new)
}

/// Encrypt: a new nonce, then the text with its tag. `context` is authenticated with it.
pub(crate) fn seal(key: &Key, context: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    seal_with(random()?, key, context, plain)
}

/// [`seal`] with a nonce that is never used for another text.
pub(crate) fn seal_with(
    nonce: [u8; NONCE],
    key: &Key,
    context: &[u8],
    plain: &[u8],
) -> Result<Vec<u8>> {
    let sealed = XChaCha20Poly1305::new(&(**key).into())
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plain,
                aad: context,
            },
        )
        .map_err(|_| VaultError::Crypto)?;

    Ok([nonce.as_slice(), &sealed].concat())
}

pub(crate) fn open(key: &Key, context: &[u8], mut sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let nonce: [u8; NONCE] = take(&mut sealed)?;

    XChaCha20Poly1305::new(&(**key).into())
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: sealed,
                aad: context,
            },
        )
        .ok()
        .map(Zeroizing::new)
}

pub(crate) fn wrap(key: &Key, context: &[u8], data_key: &Key) -> Result<[u8; WRAP]> {
    seal(key, context, data_key.as_slice())?
        .try_into()
        .map_err(|_| VaultError::Crypto)
}

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// `ABCD-EFGH-...`: 52 characters in 13 groups.
fn encode_recovery(key: &Key) -> Secret {
    encode(key.as_slice())
}

/// Base32 in groups of four.
pub(crate) fn encode(bytes: &[u8]) -> Secret {
    let mut text = Zeroizing::new(String::with_capacity(bytes.len() * 2 + 8));
    let (mut buffer, mut bits, mut written) = (0u32, 0u32, 0usize);
    let mut push = |value: u32| {
        if written > 0 && written % 4 == 0 {
            text.push('-');
        }

        text.push(char::from(BASE32[(value & 31) as usize]));
        written += 1;
    };

    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;

        while bits >= 5 {
            bits -= 5;
            push(buffer >> bits);
        }
    }

    if bits > 0 {
        push(buffer << (5 - bits));
    }

    Secret::new(text.as_str())
}

/// Case, spaces and dashes do not matter.
fn decode_recovery(text: &str) -> Option<Key> {
    crate::totp::base32(text).and_then(|bytes| to_key(&bytes))
}

// region:    --- Tests

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;

// endregion: --- Tests
