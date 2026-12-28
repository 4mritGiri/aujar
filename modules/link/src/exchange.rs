//! What two devices say to each other. First they agree on who belongs ([`crate::members`]), then
//! each asks the other for what it does not have.
//!
//! What is carried are *sheets* and *contents*, both encrypted already. A sheet says what one
//! device has, and only that device writes it; contents are named by what is in them and never
//! change. So nothing is put together here, and a device can pass on what a third one wrote.
//!
//! A sheet travels with a [`Cover`]: signed by its device and counted, so that no other device
//! can write in its name, and an old one never replaces a newer one.

use crate::{
    LinkError, PROTOCOL, Result,
    book::Book,
    channel::Channel,
    hash, hex,
    keys::{Identity, Key},
    members::{Chain, Meeting, Member},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    sync::{Mutex, MutexGuard, PoisonError},
};

const SIGNED: &str = "aujar link sheet";
/// Runs of the program that a cover remembers.
const STARTS: usize = 32;
/// The longest list of devices, or of what there is.
const LIST: usize = 4 * 1024 * 1024;
/// The longest a caller may say before it is known.
const SHORT: usize = 4096;
/// Contents asked for at once, ...
const NAMES: usize = 400;
/// ... and given at once, in bytes, or one that is larger.
const TOGETHER: usize = 4 * 1024 * 1024;

/// Where the sheets and contents are kept.
pub trait Files: Send + Sync {
    /// The keys of what is kept, the newest last.
    fn use_keys(&self, keys: &[Key]) -> io::Result<()>;
    /// The sheets this device answers for.
    fn own(&self) -> Vec<String>;
    fn sheet(&self, id: &str) -> Option<Vec<u8>>;
    /// Whether it is a sheet of this name that can be read here.
    fn is_sheet(&self, id: &str, bytes: &[u8]) -> bool;
    fn put_sheet(&self, id: &str, bytes: &[u8]) -> io::Result<()>;
    /// This device was put back from a backup: another one has this sheet of it, `id`, from
    /// afterwards. It is to go on under another name.
    fn was_put_back(&self, id: &str, bytes: &[u8]) -> io::Result<()>;
    /// Contents that the sheets here and these new ones name and that are not here.
    fn missing(&self, new: &[(String, Vec<u8>)]) -> Vec<String>;
    fn content(&self, name: &str) -> Option<Vec<u8>>;
    /// Gives `false`, and keeps nothing, when it is not what its name says.
    fn put_content(&self, name: &str, bytes: &[u8]) -> io::Result<bool>;
    /// The most one of them has, in bytes.
    fn largest(&self) -> usize;
}

/// What is known of a sheet without opening it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cover {
    /// The device it belongs to.
    by: String,
    /// One higher each time.
    revision: u64,
    hash: String,
    /// The last runs of the program that wrote it, each with its first revision. A device that was
    /// put back from a backup counts from an old number again; it is seen by a run that the
    /// later cover does not know.
    starts: Vec<(String, u64)>,
    signature: String,
}

impl Cover {
    fn text(&self, sheet: &str) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&(
            sheet,
            &self.by,
            self.revision,
            &self.hash,
            &self.starts,
        ))?)
    }

    fn new(
        me: &Identity,
        sheet: &str,
        bytes: &[u8],
        before: Option<&Self>,
        start: &str,
    ) -> Result<Self> {
        let revision = before.map_or(0, |before| before.revision) + 1;
        let mut starts = before.map_or_else(Vec::new, |before| before.starts.clone());

        if starts.last().is_none_or(|(last, _)| last != start) {
            starts.push((start.to_owned(), revision));
            starts.drain(..starts.len().saturating_sub(STARTS));
        }

        let mut cover = Self {
            by: me.id(),
            revision,
            hash: hash_of(bytes),
            starts,
            signature: String::new(),
        };

        cover.signature = me.sign(SIGNED, &cover.text(sheet)?);
        Ok(cover)
    }

    fn is_signed(&self, sheet: &str, by: &Member) -> bool {
        self.text(sheet)
            .is_ok_and(|text| by.public.has_signed(SIGNED, &text, &self.signature))
    }

    /// Whether this one was written after `old`, by a device that knew of it.
    fn follows(&self, old: &Self) -> bool {
        // So long ago that it is forgotten.
        if self.starts.len() == STARTS && old.revision < self.starts[0].1 {
            return true;
        }

        let Some(at) = old
            .starts
            .last()
            .and_then(|last| self.starts.iter().position(|start| start == last))
        else {
            return false;
        };

        // The run after it began later than `old`, and did not count its number again.
        self.starts
            .get(at + 1)
            .is_none_or(|(_, first)| old.revision < *first)
    }
}

fn hash_of(bytes: &[u8]) -> String {
    hex(&hash(&[b"aujar link sheet", bytes]))
}

/// What came of a conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Talked {
    /// The other device.
    pub id: String,
    /// Sheets or contents arrived.
    pub got: bool,
    /// Who belongs is not what it was.
    pub list: bool,
}

/// This device, as it talks to the others.
pub struct Device<F> {
    book: Mutex<Book>,
    pub files: F,
}

#[derive(Serialize, Deserialize)]
struct Hello {
    /// The oldest and newest protocol it speaks.
    speaks: (u32, u32),
    name: String,
    /// Whether the caller belongs, for all the other knows. Nothing else is said if not.
    knows: bool,
    list: String,
}

#[derive(Serialize, Deserialize)]
enum Ask {
    /// The covers of all sheets.
    Covers,
    Sheet(String),
    Contents(Vec<String>),
    /// Now you ask.
    Turn,
    Bye,
}

fn send<S: Read + Write>(channel: &mut Channel<S>, what: &impl Serialize) -> Result<()> {
    channel.send(&serde_json::to_vec(what)?)
}

fn receive<S: Read + Write, T: DeserializeOwned>(
    channel: &mut Channel<S>,
    most: usize,
) -> Result<T> {
    Ok(serde_json::from_slice(&channel.receive(most)?)?)
}

/// `None` as nothing, and something with a mark before it.
fn put(out: &mut Vec<u8>, file: Option<&[u8]>) {
    let bytes = file.unwrap_or_default();

    out.push(u8::from(file.is_some()));
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(0).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn take_files(mut rest: &[u8]) -> Option<Vec<Option<&[u8]>>> {
    let mut files = Vec::new();

    while let Some((there, after)) = rest.split_first() {
        let (length, after) = after.split_first_chunk::<4>()?;
        let (file, after) = after.split_at_checked(u32::from_be_bytes(*length) as usize)?;

        rest = after;
        files.push((*there == 1).then_some(file));
    }

    Some(files)
}

impl<F: Files> Device<F> {
    pub fn new(book: Book, files: F) -> Result<Self> {
        // The last time may have ended between the two.
        if let Ok(keys) = book.keys() {
            files.use_keys(&keys)?;
        }

        Ok(Self {
            book: Mutex::new(book),
            files,
        })
    }

    /// Not to be held while something is said.
    pub fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Change who belongs, and use the new key at once.
    pub fn change(&self, change: impl FnOnce(&mut Book) -> Result<()>) -> Result<()> {
        let mut book = self.book();

        change(&mut book)?;

        if let Ok(keys) = book.keys() {
            self.files.use_keys(&keys)?;
        }

        Ok(())
    }

    /// Sign what is new here. `true` when there was something.
    pub fn sign(&self) -> Result<bool> {
        let mut book = self.book();
        let me = book.id();
        let mut new = false;

        for id in self.files.own() {
            let Some(bytes) = self.files.sheet(&id) else {
                continue;
            };
            let before = book.covers.get(&id);

            if before.is_some_and(|cover| {
                (cover.by == me && cover.hash == hash_of(&bytes))
                    || (cover.by != me && book.chain.member(&cover.by).is_some())
            }) {
                continue;
            }

            let cover = Cover::new(&book.me, &id, &bytes, before, &book.start)?;

            book.covers.insert(id, cover);
            new = true;
        }

        if new {
            book.save()?;
        }

        Ok(new)
    }

    /// The covers of the sheets that are here as they say.
    fn covers(&self) -> BTreeMap<String, Cover> {
        let mut covers = self.book().covers.clone();

        covers.retain(|id, cover| {
            self.files
                .sheet(id)
                .is_some_and(|bytes| hash_of(&bytes) == cover.hash)
        });
        covers
    }

    /// Talk to a device that was called.
    pub fn call<S: Read + Write>(&self, channel: &mut Channel<S>) -> Result<Talked> {
        self.sign()?;

        let (hello, other) = {
            let book = self.book();
            let other = member_of(&book, &channel.other).ok_or(LinkError::Stranger)?;

            (hello(&book, true), other)
        };
        let mut talked = Talked {
            id: other.id(),
            ..Talked::default()
        };

        send(channel, &hello)?;

        let theirs: Hello = receive(channel, SHORT)?;

        fits(&theirs, &other.name)?;

        if !theirs.knows || theirs.list != hello.list {
            let lists = self.book().chain.to_bytes()?;

            channel.send(&lists)?;

            let lists = channel.receive(LIST)?;

            // It does not know us, and nothing shows that it should.
            if lists.is_empty() {
                return Err(LinkError::Stranger);
            }

            talked.list = self.take_list(&lists)?;
        }

        self.is_in(&talked.id)?;
        talked.got = self.ask(channel)?;
        send(channel, &Ask::Turn)?;
        self.tell(channel)?;
        self.met(&talked.id)?;
        Ok(talked)
    }

    /// Talk to a device that called.
    pub fn answer<S: Read + Write>(&self, channel: &mut Channel<S>) -> Result<Talked> {
        self.sign()?;

        let caller = member_of(&self.book(), &channel.other);
        let theirs: Hello = receive(channel, SHORT)?;
        let hello = hello(&self.book(), caller.is_some());

        send(channel, &hello)?;
        fits(&theirs, &theirs.name)?;

        let mut list = false;

        if caller.is_none() || theirs.list != hello.list {
            let lists = channel.receive(LIST)?;
            let taken = self.take_list(&lists);
            let answer = {
                let book = self.book();

                // Also one that was removed: the lists show it that this is so.
                if member_of(&book, &channel.other).is_some()
                    || is_removed(&book, &lists, &channel.other)
                {
                    book.chain.to_bytes()?
                } else {
                    Vec::new()
                }
            };

            channel.send(&answer)?;
            list = taken?;
        }

        let id = member_of(&self.book(), &channel.other)
            .ok_or(LinkError::Stranger)?
            .id();

        self.tell(channel)?;

        let got = self.ask(channel)?;

        send(channel, &Ask::Bye)?;
        self.met(&id)?;
        Ok(Talked { id, got, list })
    }

    /// `true` when the list here is another one now.
    fn take_list(&self, lists: &[u8]) -> Result<bool> {
        let theirs = Chain::read(lists)?;
        let mut book = self.book();

        if book.removed.is_some() {
            return Err(LinkError::Removed);
        }

        if book.refused.iter().any(|hash| theirs.has(hash)) {
            return Err(LinkError::OtherGroup);
        }

        let chain = match book.chain.meet(&theirs, &book.me)? {
            Meeting::Keep | Meeting::Apart => return Ok(false),
            // Until the user has chosen, no change is taken.
            _ if book.conflict.is_some() => return Err(LinkError::Conflict),
            Meeting::Conflict => {
                book.conflict = Some(theirs);
                book.save()?;
                return Err(LinkError::Conflict);
            }
            Meeting::Take(chain) | Meeting::Joined(chain) => chain,
        };
        let me = book.id();

        if chain.member(&me).is_none() {
            // The old list stays: with it the keys, for what is still encrypted here.
            book.removed = Some(chain.removed_by(&me).unwrap_or_default());
            book.save()?;
            return Err(LinkError::Removed);
        }

        let keys = chain.keys(&book.me)?;

        book.chain = chain;
        book.save()?;
        self.files.use_keys(&keys)?;
        Ok(true)
    }

    fn is_in(&self, id: &str) -> Result<()> {
        self.book()
            .chain
            .member(id)
            .map(|_| ())
            .ok_or(LinkError::Stranger)
    }

    /// Both have the same now.
    fn met(&self, id: &str) -> Result<()> {
        let mut book = self.book();
        let list = book.chain.hash();
        let peer = book.peers.entry(id.to_owned()).or_default();

        peer.seen = now();
        peer.list = list;
        book.save()
    }

    /// Give what is asked for, until it is the other's turn.
    fn tell<S: Read + Write>(&self, channel: &mut Channel<S>) -> Result<()> {
        loop {
            match receive(channel, LIST)? {
                Ask::Covers => send(channel, &self.covers())?,
                Ask::Sheet(id) => {
                    let known = self.book().covers.contains_key(&id);
                    let mut out = Vec::new();
                    let sheet = known.then(|| self.files.sheet(&id)).flatten();

                    put(&mut out, sheet.as_deref());
                    channel.send(&out)?;
                }
                Ask::Contents(names) => {
                    let mut out = Vec::new();

                    for name in names.iter().take(NAMES) {
                        let content = self.files.content(name);
                        let more = content.as_ref().map_or(0, Vec::len);

                        if !out.is_empty() && out.len() + more > TOGETHER {
                            break;
                        }

                        put(&mut out, content.as_deref());
                    }

                    channel.send(&out)?;
                }
                Ask::Turn | Ask::Bye => return Ok(()),
            }
        }
    }

    /// Whether the sheet of `theirs` is to be fetched. `here`: ours is as its cover says.
    fn wants(&self, book: &Book, id: &str, theirs: &Cover, here: bool) -> bool {
        let Some(by) = book.chain.member(&theirs.by) else {
            return false;
        };

        if !theirs.is_signed(id, by) {
            return false;
        }

        let Some(ours) = book.covers.get(id) else {
            return true;
        };

        if ours.by != theirs.by {
            // Its first device is gone.
            return book.chain.member(&ours.by).is_none();
        }

        if theirs.by == book.id() {
            // Written here, and not known here: this device was put back from a backup. Sheets
            // with a name it does not use any more are of no matter.
            return self.files.own().contains(&id.to_owned())
                && (!ours.follows(theirs)
                    || theirs.revision > ours.revision
                    || (theirs.revision == ours.revision && theirs.hash != ours.hash));
        }

        theirs.follows(ours)
            && (theirs.revision > ours.revision || (!here && theirs.revision == ours.revision))
    }

    /// Get what the other has and this device has not.
    fn ask<S: Read + Write>(&self, channel: &mut Channel<S>) -> Result<bool> {
        send(channel, &Ask::Covers)?;

        let theirs: BTreeMap<String, Cover> = receive(channel, LIST)?;
        let here = self.covers();
        let wanted: Vec<(String, Cover)> = {
            let book = self.book();

            theirs
                .into_iter()
                .filter(|(id, cover)| self.wants(&book, id, cover, here.contains_key(id)))
                .collect()
        };
        let most = self.files.largest() + SHORT;
        let mut covers = BTreeMap::new();
        let mut sheets = Vec::new();

        for (id, cover) in wanted {
            send(channel, &Ask::Sheet(id.clone()))?;

            let answer = channel.receive(most)?;
            let files = take_files(&answer).ok_or(LinkError::Damaged)?;

            // Written again in the meantime: the next time.
            if let [Some(sheet)] = files.as_slice()
                && hash_of(sheet) == cover.hash
                && self.files.is_sheet(&id, sheet)
            {
                sheets.push((id.clone(), sheet.to_vec()));
                covers.insert(id, cover);
            }
        }

        let mut missing = self.files.missing(&sheets);
        let mut got = !sheets.is_empty();

        while !missing.is_empty() {
            let names = &missing[..missing.len().min(NAMES)];

            send(channel, &Ask::Contents(names.to_vec()))?;

            let answer = channel.receive(most + TOGETHER)?;
            let files = take_files(&answer)
                .filter(|files| (1..=names.len()).contains(&files.len()))
                .ok_or(LinkError::Damaged)?;

            for (name, file) in names.iter().zip(&files) {
                if let Some(file) = file {
                    got |= self.files.put_content(name, file)?;
                }
            }

            missing.drain(..files.len());
        }

        // The sheets last: whoever reads one finds what it names.
        for (id, sheet) in sheets {
            let Some(cover) = covers.remove(&id) else {
                continue;
            };
            let mut book = self.book();

            // Another conversation may have brought a later one.
            if !self.wants(&book, &id, &cover, false) {
                continue;
            }

            if cover.by == book.id() && self.files.own().contains(&id) {
                self.files.was_put_back(&id, &sheet)?;
                continue;
            }

            // If it ends between the two, the sheet does not fit and is asked for again.
            book.covers.insert(id.clone(), cover);
            book.save()?;
            self.files.put_sheet(&id, &sheet)?;
        }

        Ok(got)
    }
}

fn hello(book: &Book, knows: bool) -> Hello {
    Hello {
        speaks: (PROTOCOL, PROTOCOL),
        name: if knows {
            book.name.clone()
        } else {
            String::new()
        },
        knows,
        list: if knows {
            book.chain.hash()
        } else {
            String::new()
        },
    }
}

fn fits(theirs: &Hello, name: &str) -> Result<()> {
    let name = crate::plain_name(name);

    if theirs.speaks.0 > PROTOCOL {
        Err(LinkError::UpdateHere(name))
    } else if theirs.speaks.1 < PROTOCOL {
        Err(LinkError::UpdateThere(name))
    } else {
        Ok(())
    }
}

fn member_of(book: &Book, call: &str) -> Option<Member> {
    book.chain
        .members()
        .iter()
        .find(|member| member.public.call == call)
        .cloned()
}

/// Whether the caller was one of us, by its own list, and is not any more.
fn is_removed(book: &Book, lists: &[u8], call: &str) -> bool {
    Chain::read(lists).is_ok_and(|theirs| {
        theirs
            .members()
            .iter()
            .any(|member| member.public.call == call && book.chain.is_removed(&member.id()))
    })
}

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_or(0, |age| age.as_secs())
}

// region:    --- Tests

#[cfg(test)]
#[path = "exchange_tests.rs"]
pub(crate) mod tests;

// endregion: --- Tests
