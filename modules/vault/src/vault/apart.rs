//! Two copies of a vault, changed apart on two computers, as one. Like [`crate::notes`]' merge,
//! both computers get the same, and what cannot be put together is kept as an entry of its own.

use super::{
    Contents, Header, Item, Key, OLD_PASSWORDS, OldPassword, Result, Vault, WRAP, to_file,
};
use crate::Secret;
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// What opens an unlocked vault again, for work on another thread. Wiped when dropped.
#[derive(Clone)]
pub struct VaultKey(Key);

impl VaultKey {
    pub(crate) fn new(key: Key) -> Self {
        Self(key)
    }

    pub(crate) fn key(&self) -> &Key {
        &self.0
    }
}

impl std::fmt::Debug for VaultKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("VaultKey(***)")
    }
}

impl Vault {
    pub fn key(&self) -> VaultKey {
        VaultKey(self.key.clone())
    }

    /// Read the file again if something else changed it. Returns whether it did. An error when it
    /// is another vault now, or none: then it has to be unlocked again.
    pub fn refresh(&mut self) -> Result<bool> {
        if super::stamp(&self.path) == self.seen.get() {
            return Ok(false);
        }

        let (header, body) = Header::read(&self.path)?;

        *self = Self::read(&self.path, header, self.key.clone(), &body)?;
        Ok(true)
    }
}

/// The same for two copies of one vault, whatever its password is by now; `None` for a file that
/// is no vault.
pub(crate) fn identity(file: &[u8]) -> Option<[u8; WRAP]> {
    // The recovery key never changes.
    Header::parse(file)
        .ok()
        .map(|(header, _)| header.by_recovery)
}

pub(crate) enum Together {
    /// They say the same already.
    Same,
    File(Vec<u8>),
}

fn read(file: &[u8], key: &Key) -> Result<(Header, Vec<Item>)> {
    let (header, body) = Header::parse(file)?;
    let contents: Contents = super::contents(&header, key, &body)?;

    Ok((header, contents.items))
}

/// `a` and `b`, both made from `base` when that is known, as one file.
pub(crate) fn together(
    key: &VaultKey,
    base: Option<&[u8]>,
    a: &[u8],
    b: &[u8],
) -> Result<Together> {
    let base = base.and_then(|base| read(base, &key.0).ok());
    let ((head_a, a), (head_b, b)) = (read(a, &key.0)?, read(b, &key.0)?);
    let (bytes_a, bytes_b) = (head_a.to_bytes(), head_b.to_bytes());
    let by_id = |items: &[Item]| -> BTreeMap<String, Item> {
        items
            .iter()
            .map(|item| (item.id.clone(), item.clone()))
            .collect()
    };
    let (old, a, b) = (
        base.as_ref().map(|(_, items)| by_id(items)),
        by_id(&a),
        by_id(&b),
    );

    if bytes_a == bytes_b && a == b {
        return Ok(Together::Same);
    }

    // The master password that was changed; when both were, one of them.
    let header = match base.map(|(header, _)| header.to_bytes()) {
        Some(base) if base == bytes_a => head_b,
        Some(base) if base == bytes_b => head_a,
        _ if bytes_a > bytes_b => head_a,
        _ => head_b,
    };
    let mut out = BTreeMap::new();

    for id in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let before = old.as_ref().and_then(|old| old.get(id));

        match (a.get(id), b.get(id)) {
            (Some(a), Some(b)) => {
                let (item, other) = merge(before, a, b);

                out.insert(id.clone(), item);

                if let Some(other) = other {
                    out.entry(other.id.clone()).or_insert(other);
                }
            }
            // Deleted for good on one side: it stays only if the other side changed it.
            (Some(one), None) | (None, Some(one)) if before != Some(one) => {
                out.insert(id.clone(), one.clone());
            }
            _ => {}
        }
    }

    let mut items: Vec<Item> = out.into_values().collect();

    super::sort(&mut items);
    to_file(&header, &key.0, &items).map(Together::File)
}

/// The card and the address, to put in an order; empty without any.
fn wallet(item: &Item) -> Secret {
    if item.card.is_none() && item.address.is_none() {
        return Secret::default();
    }

    Secret::new(serde_json::to_string(&(&item.card, &item.address)).unwrap_or_default())
}

fn newer(a: &Item, b: &Item) -> Ordering {
    fn whole(item: &Item) -> (u64, [&str; 6], bool, Option<u64>) {
        (
            item.updated,
            [
                &item.title,
                &item.username,
                item.password.reveal(),
                &item.url,
                item.totp.reveal(),
                item.notes.reveal(),
            ],
            item.favorite,
            item.trashed_at,
        )
    }

    whole(a)
        .cmp(&whole(b))
        .then_with(|| a.labels.cmp(&b.labels))
        .then_with(|| wallet(a).reveal().cmp(wallet(b).reveal()))
}

/// One entry from two, and the version that could not be put into it.
fn merge(base: Option<&Item>, one: &Item, two: &Item) -> (Item, Option<Item>) {
    if one == two || base == Some(two) {
        return (one.clone(), None);
    }

    if base == Some(one) {
        return (two.clone(), None);
    }

    let (a, b) = if newer(one, two) == Ordering::Less {
        (two, one)
    } else {
        (one, two)
    };
    let mut lost = false;

    fn pick<T: Clone + PartialEq>(base: Option<&T>, a: &T, b: &T, lost: &mut bool) -> T {
        if base == Some(a) {
            return b.clone();
        }

        *lost |= a != b && base != Some(b);
        a.clone()
    }

    // Every field by name: a new one has to be thought of here.
    let Item {
        id,
        kind,
        title,
        username,
        password,
        url,
        totp,
        notes,
        favorite,
        created,
        updated,
        old_passwords,
        labels,
        trashed_at,
        card,
        address,
    } = a;
    let mut light = false;
    let mut item = Item {
        id: id.clone(),
        kind: *kind,
        title: pick(base.map(|base| &base.title), title, &b.title, &mut lost),
        username: pick(
            base.map(|base| &base.username),
            username,
            &b.username,
            &mut lost,
        ),
        password: pick(
            base.map(|base| &base.password),
            password,
            &b.password,
            &mut light,
        ),
        url: pick(base.map(|base| &base.url), url, &b.url, &mut lost),
        totp: pick(base.map(|base| &base.totp), totp, &b.totp, &mut lost),
        notes: pick(base.map(|base| &base.notes), notes, &b.notes, &mut lost),
        favorite: pick(
            base.map(|base| &base.favorite),
            favorite,
            &b.favorite,
            &mut light,
        ),
        labels: pick(base.map(|base| &base.labels), labels, &b.labels, &mut light),
        trashed_at: pick(
            base.map(|base| &base.trashed_at),
            trashed_at,
            &b.trashed_at,
            &mut light,
        ),
        created: (*created).min(b.created),
        updated: (*updated).max(b.updated),
        old_passwords: Vec::new(),
        card: pick(base.map(|base| &base.card), card, &b.card, &mut lost),
        address: pick(
            base.map(|base| &base.address),
            address,
            &b.address,
            &mut lost,
        ),
    };

    // One that was changed on the other computer is still wanted.
    let written = |new: &Item| base.is_some_and(|base| new.updated != base.updated);

    if item.trashed_at.is_some()
        && [a, b]
            .iter()
            .any(|side| side.trashed_at.is_none() && written(side))
    {
        item.trashed_at = None;
    }

    // Any password that either had can still be looked up.
    let mut olds: Vec<OldPassword> = old_passwords
        .iter()
        .chain(&b.old_passwords)
        .cloned()
        .collect();

    for side in [a, b] {
        olds.push(OldPassword {
            password: side.password.clone(),
            until: item.updated,
        });
    }

    olds.sort_by(|x, y| (y.until, y.password.reveal()).cmp(&(x.until, x.password.reveal())));

    let mut seen: Vec<Secret> = vec![item.password.clone(), Secret::default()];

    olds.retain(|old| {
        let new = !seen.contains(&old.password);

        if new {
            seen.push(old.password.clone());
        }

        new
    });
    olds.truncate(OLD_PASSWORDS);
    item.old_passwords = olds;

    let other = lost.then(|| beside(b));

    (item, other)
}

/// The version that lost, as an entry of its own, with the same id on every computer.
fn beside(item: &Item) -> Item {
    let mut hash = Sha256::new();

    for part in [
        item.id.as_str(),
        &item.title,
        &item.username,
        item.password.reveal(),
        &item.url,
        item.totp.reveal(),
        item.notes.reveal(),
    ] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }

    hash.update(wallet(item).reveal());

    Item {
        id: hash.finalize()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        title: format!("{} (other version)", item.title),
        favorite: false,
        ..item.clone()
    }
}

/// Another vault, with its own password, in the file `theirs`: put the entries of the open one
/// into it, and write that to `path`. It opens with `password` and its recovery key from then on.
/// Entries both have are not doubled.
pub(crate) fn adopt(path: &Path, own: &VaultKey, theirs: &[u8], password: &str) -> Result<Vault> {
    let (header, body) = Header::parse(theirs)?;
    let key = header.unwrap_with_password(password)?;
    let mut items = super::contents(&header, &key, &body)?.items;
    let (own_header, own_body) = Header::read(path)?;
    let own = super::contents(&own_header, &own.0, &own_body)?.items;

    for item in own {
        let known = items.iter().any(|other| {
            Item {
                id: other.id.clone(),
                created: other.created,
                updated: other.updated,
                favorite: other.favorite,
                ..item.clone()
            } == *other
        });

        if !known && !items.iter().any(|other| other.id == item.id) {
            items.push(item);
        }
    }

    super::sort(&mut items);

    let file = to_file(&header, &key, &items)?;

    crate::disk::replace(path, &file)?;

    let (header, body) = Header::read(path)?;

    Vault::read(path, header, key, &body)
}
