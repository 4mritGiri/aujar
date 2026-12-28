//! What a device remembers: its keys, the list of devices, and what each of them had last. One
//! file that only its owner can read; who reads it is this device. On a phone it is encrypted as well, with
//! a key that the phone keeps in its hardware.

use crate::{
    LinkError, Result,
    exchange::Cover,
    hash,
    keys::{Identity, Key},
    members::{Chain, Kind, Member},
    random,
};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce, aead::Aead};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
};

/// What is known of another device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Peer {
    /// Where it was, the last first.
    pub at: Vec<SocketAddr>,
    /// When both had the same.
    pub seen: u64,
    /// The list it has, by [`Chain::hash`].
    pub list: String,
}

/// In a file beside the notes.
#[derive(Serialize, Deserialize)]
struct Page {
    me: Identity,
    name: String,
    kind: Kind,
    lists: String,
    /// Of what each device has: see [`Cover`].
    #[serde(default)]
    covers: BTreeMap<String, Cover>,
    #[serde(default)]
    peers: BTreeMap<String, Peer>,
    /// Another list that this one cannot be put together with, until the user has chosen.
    #[serde(default)]
    conflict: Option<String>,
    /// Lists that were not chosen, by the first that is not ours.
    #[serde(default)]
    refused: Vec<String>,
    /// This device was taken off the list by another one.
    #[serde(default)]
    removed: Option<String>,
}

pub struct Book {
    path: PathBuf,
    /// What the file is encrypted with, on a phone.
    lock: Option<Key>,
    pub me: Identity,
    pub name: String,
    pub kind: Kind,
    pub chain: Chain,
    pub covers: BTreeMap<String, Cover>,
    pub peers: BTreeMap<String, Peer>,
    pub conflict: Option<Chain>,
    pub refused: Vec<String>,
    /// Who removed this device.
    pub removed: Option<String>,
    /// Of this run of the program: see [`Cover`].
    pub(crate) start: String,
}

impl Book {
    /// This device is the first one. `first` is the key of what it keeps already.
    pub fn found(path: &Path, name: &str, first: Option<Key>) -> Result<Self> {
        let me = Identity::new()?;
        let chain = Chain::found(&me, name, first)?;

        Self::joined(path, me, name, Kind::Computer, chain)
    }

    /// This device was let in with `chain`.
    pub fn joined(path: &Path, me: Identity, name: &str, kind: Kind, chain: Chain) -> Result<Self> {
        Self::joined_with(path, None, me, name, kind, chain)
    }

    /// As [`Book::joined`], in a file that is encrypted with `lock`.
    pub fn joined_with(
        path: &Path,
        lock: Option<Key>,
        me: Identity,
        name: &str,
        kind: Kind,
        chain: Chain,
    ) -> Result<Self> {
        let book = Self {
            path: path.to_owned(),
            lock,
            me,
            name: crate::plain_name(name),
            kind,
            chain,
            covers: BTreeMap::new(),
            peers: BTreeMap::new(),
            conflict: None,
            refused: Vec::new(),
            removed: None,
            start: crate::hex(&crate::random::<8>()?),
        };

        book.save()?;
        Ok(book)
    }

    /// `None` when Link is not on.
    pub fn open(path: &Path) -> Result<Option<Self>> {
        Self::open_with(path, None)
    }

    /// As [`Book::open`], of a file that is encrypted with `lock`.
    pub fn open_with(path: &Path, lock: Option<Key>) -> Result<Option<Self>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => zeroize::Zeroizing::new(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let bytes = match &lock {
            Some(lock) => unlock(lock, &bytes)?,
            None => bytes,
        };
        let page: Page = serde_json::from_slice(&bytes)?;

        Ok(Some(Self {
            path: path.to_owned(),
            lock,
            chain: Chain::read(page.lists.as_bytes())?,
            conflict: page
                .conflict
                .map(|lists| Chain::read(lists.as_bytes()))
                .transpose()?,
            me: page.me,
            name: page.name,
            kind: page.kind,
            covers: page.covers,
            peers: page.peers,
            refused: page.refused,
            removed: page.removed,
            start: crate::hex(&crate::random::<8>()?),
        }))
    }

    pub fn save(&self) -> Result<()> {
        let text =
            |chain: &Chain| String::from_utf8(chain.to_bytes()?).map_err(|_| LinkError::Damaged);
        let page = Page {
            me: self.me.clone(),
            name: self.name.clone(),
            kind: self.kind,
            lists: text(&self.chain)?,
            covers: self.covers.clone(),
            peers: self.peers.clone(),
            conflict: self.conflict.as_ref().map(text).transpose()?,
            refused: self.refused.clone(),
            removed: self.removed.clone(),
        };

        let bytes = zeroize::Zeroizing::new(serde_json::to_vec(&page)?);

        match &self.lock {
            Some(lock) => write_private(&self.path, &lock_up(lock, &bytes)?)?,
            None => write_private(&self.path, &bytes)?,
        }

        Ok(())
    }

    /// Link is off on this device, for good: its keys are gone.
    pub fn delete(path: &Path) -> Result<()> {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    pub fn id(&self) -> String {
        self.me.id()
    }

    pub fn keys(&self) -> Result<Vec<Key>> {
        self.chain.keys(&self.me)
    }

    /// The other devices.
    pub fn others(&self) -> impl Iterator<Item = &Member> {
        let me = self.id();

        self.chain
            .members()
            .iter()
            .filter(move |member| member.id() != me)
    }

    pub fn may_change(&self) -> bool {
        self.removed.is_none()
            && self
                .chain
                .member(&self.id())
                .is_some_and(Member::may_change)
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        if self.conflict.is_some() {
            return Err(LinkError::Conflict);
        }

        self.chain = self.chain.remove(&self.me, id)?;
        self.peers.remove(id);
        self.save()
    }

    pub fn add(&mut self, member: Member) -> Result<()> {
        if self.conflict.is_some() {
            return Err(LinkError::Conflict);
        }

        self.chain = self.chain.add(&self.me, member)?;
        self.save()
    }

    /// Two computers removed each other: go on with this list, or with the other one.
    pub fn settle(&mut self, theirs: bool) -> Result<()> {
        let Some(other) = self.conflict.take() else {
            return Ok(());
        };

        if theirs {
            // From where ours went on alone.
            self.refused.extend(other.parting(&self.chain));
            self.chain = other;
        } else {
            self.refused.extend(self.chain.parting(&other));
        }

        self.save()
    }

    /// Devices that may not know yet who belongs, because they were not here since.
    pub fn not_told(&self) -> Vec<String> {
        let now = self.chain.hash();

        self.others()
            .filter(|member| {
                self.peers
                    .get(&member.id())
                    .is_none_or(|peer| peer.list != now)
            })
            .map(|member| member.name.clone())
            .collect()
    }
}

const NONCE: usize = 24;

fn cipher(lock: &Key) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(&hash(&[b"aujar link book", &lock.0]).into())
}

fn lock_up(lock: &Key, plain: &[u8]) -> Result<Vec<u8>> {
    let nonce: [u8; NONCE] = random()?;
    let sealed = cipher(lock)
        .encrypt(&XNonce::from(nonce), plain)
        .map_err(|_| LinkError::Crypto)?;

    Ok([&nonce[..], &sealed].concat())
}

fn unlock(lock: &Key, sealed: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>> {
    let (nonce, sealed) = sealed
        .split_first_chunk::<NONCE>()
        .ok_or(LinkError::Damaged)?;

    cipher(lock)
        .decrypt(&XNonce::from(*nonce), sealed)
        .map(zeroize::Zeroizing::new)
        .map_err(|_| LinkError::Damaged)
}

/// In one step, and only for its owner.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");

    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }

    // A leftover with wider permissions would keep them.
    match fs::remove_file(&part) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }

    let mut options = fs::OpenOptions::new();

    options.write(true).create_new(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    let mut file = options.open(&part)?;

    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&part, path)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_of_a_phone_opens_only_with_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("link.json");
        let me = Identity::new().unwrap();
        let chain = Chain::found(&me, "Laptop", None).unwrap();
        let lock = Key([9; 32]);
        let mut book =
            Book::joined_with(&path, Some(lock.clone()), me, "Pixel", Kind::Phone, chain).unwrap();

        book.refused.push("one".to_owned());
        book.save().unwrap();

        let bytes = fs::read(&path).unwrap();

        assert!(
            !bytes
                .windows(5)
                .any(|part| part == b"Pixel" || part == b"\"me\":")
        );
        assert!(Book::open(&path).is_err());
        assert!(Book::open_with(&path, Some(Key([8; 32]))).is_err());

        let again = Book::open_with(&path, Some(lock.clone())).unwrap().unwrap();

        assert_eq!((again.id(), again.refused), (book.id(), book.refused));
        fs::write(&path, b"short").unwrap();
        assert!(Book::open_with(&path, Some(lock)).is_err());
    }

    #[test]
    fn a_book_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("link.json");

        assert!(Book::open(&path).unwrap().is_none());

        let mut book = Book::found(&path, "Laptop", Some(Key([7; 32]))).unwrap();
        let phone = Member::new(&Identity::new().unwrap(), "Pixel 8", Kind::Phone);

        book.add(phone.clone()).unwrap();
        assert_eq!(book.not_told(), ["Pixel 8"]);

        let again = Book::open(&path).unwrap().unwrap();

        assert_eq!(again.id(), book.id());
        assert_eq!(again.chain, book.chain);
        assert_eq!(again.keys().unwrap(), [Key([7; 32])]);
        assert_eq!(again.others().collect::<Vec<_>>(), [&phone]);
        assert!(again.may_change());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let mode = fs::metadata(&path).unwrap().permissions().mode();

            assert_eq!(mode & 0o777, 0o600);
        }

        Book::delete(&path).unwrap();
        Book::delete(&path).unwrap();
        assert!(Book::open(&path).unwrap().is_none());
    }
}

// endregion: --- Tests
