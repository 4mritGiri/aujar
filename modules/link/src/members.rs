//! Which devices belong together.
//!
//! Every change makes a new list. It names the one before it and is signed by a device that the
//! one before allowed to change it. All of them are kept ([`Chain`]), so a device that was away
//! can see for itself that each follows from the last one it knew.
//!
//! Two computers may change the list at the same time. [`Chain::meet`] puts that together:
//!
//! * Devices that were added on either side stay, and a removal on either side counts.
//! * What a device did that the other side removed does not count: it may be a stolen one that
//!   lets somebody in. A device it really added has to be connected again.
//! * When each side removed one that made the other's list, nobody but the user can say who is
//!   right.

use crate::{
    LinkError, Result, hash, hex,
    keys::{Identity, Key, Public},
    plain_name, random,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Devices in one list.
pub const MOST: usize = 32;
/// Changes of a list, all told. More is not read: it is no person who does that.
const LONGEST: usize = 2000;
const FORMAT: u32 = 1;
const SIGNED: &str = "aujar link list";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Computer,
    Phone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    #[serde(flatten)]
    pub public: Public,
    pub name: String,
    pub kind: Kind,
}

impl Member {
    pub fn new(me: &Identity, name: &str, kind: Kind) -> Self {
        Self {
            public: me.public(),
            name: plain_name(name),
            kind,
        }
    }

    pub fn id(&self) -> String {
        self.public.id()
    }

    /// May add and remove devices. A stolen phone cannot throw out the others.
    pub fn may_change(&self) -> bool {
        self.kind == Kind::Computer
    }

    pub(crate) fn is_sane(&self) -> bool {
        self.public.is_sane() && plain_name(&self.name) == self.name
    }
}

/// One list, as it is signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct List {
    format: u32,
    /// Random; the same in all lists of these devices.
    group: String,
    number: u64,
    /// The hash of the one before; empty in the first.
    before: String,
    members: Vec<Member>,
    /// Devices that were here, by id, and their names. They never come back under this id.
    removed: BTreeMap<String, String>,
    /// All keys so far, wrapped for each member. New things are encrypted with the last one.
    keys: BTreeMap<String, String>,
}

/// As it is kept and sent: the very text that was signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Signed {
    list: String,
    by: String,
    signature: String,
}

impl Signed {
    fn hash(&self) -> String {
        hex(&hash(&[
            SIGNED.as_bytes(),
            self.by.as_bytes(),
            self.list.as_bytes(),
        ]))
    }
}

impl List {
    fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.id() == id)
    }

    fn ids(&self) -> BTreeSet<String> {
        self.members.iter().map(Member::id).collect()
    }

    fn sign(self, me: &Identity) -> Result<(Signed, Self)> {
        let list = serde_json::to_string(&self)?;
        let signed = Signed {
            signature: me.sign(SIGNED, list.as_bytes()),
            by: me.id(),
            list,
        };

        Ok((signed, self))
    }

    fn wrap(&mut self, keys: &[Key]) -> Result<()> {
        let all = zeroize::Zeroizing::new(keys.iter().flat_map(|key| key.0).collect::<Vec<u8>>());

        self.keys = self
            .members
            .iter()
            .map(|member| {
                Ok((
                    member.id(),
                    member.public.wrap(self.group.as_bytes(), &all)?,
                ))
            })
            .collect::<Result<_>>()?;
        Ok(())
    }

    /// Whether it can stand by itself, whatever was before.
    fn is_sane(&self) -> bool {
        let ids = self.ids();

        self.format == FORMAT
            && ids.len() == self.members.len()
            && (1..=MOST).contains(&ids.len())
            && self.members.iter().all(Member::is_sane)
            && self.removed.values().all(|name| plain_name(name) == *name)
            && ids.iter().all(|id| !self.removed.contains_key(id))
            && self.keys.keys().eq(ids.iter())
    }
}

/// All lists from the first one on. Only made of what was checked.
#[derive(Clone, PartialEq, Eq)]
pub struct Chain(Vec<(Signed, List)>);

impl std::fmt::Debug for Chain {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.members().iter().map(|m| m.name.as_str()).collect();

        write!(formatter, "Chain({}, {names:?})", self.number())
    }
}

/// What comes of the lists of two devices that meet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meeting {
    /// Ours holds.
    Keep,
    /// Theirs holds.
    Take(Chain),
    /// Both were changed, and this is what follows from both.
    Joined(Chain),
    /// Both were changed, and this device may not put them together.
    Apart,
    /// They removed each other.
    Conflict,
}

impl Chain {
    /// A new list with only this device in it. `first` is the key of what it has already.
    pub fn found(me: &Identity, name: &str, first: Option<Key>) -> Result<Self> {
        let mut list = List {
            format: FORMAT,
            group: hex(&random::<16>()?),
            number: 0,
            before: String::new(),
            members: vec![Member::new(me, name, Kind::Computer)],
            removed: BTreeMap::new(),
            keys: BTreeMap::new(),
        };
        let first = match first {
            Some(first) => first,
            None => Key::new()?,
        };

        list.wrap(&[first])?;
        Ok(Self(vec![list.sign(me)?]))
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let lists: Vec<&Signed> = self.0.iter().map(|(signed, _)| signed).collect();

        Ok(serde_json::to_vec(&lists)?)
    }

    /// Read and check all of them.
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let lists: Vec<Signed> = serde_json::from_slice(bytes)?;
        let mut chain = Self(Vec::new());

        if lists.is_empty() || lists.len() > LONGEST {
            return Err(LinkError::Damaged);
        }

        for signed in lists {
            let list: List = serde_json::from_str(&signed.list)?;

            if !chain.takes(&signed, &list) {
                return Err(LinkError::Damaged);
            }

            chain.0.push((signed, list));
        }

        Ok(chain)
    }

    /// Whether `list` follows from the last one.
    fn takes(&self, signed: &Signed, list: &List) -> bool {
        let last = self.0.last();
        // The first one is signed by the device that is alone in it.
        let from = last.map_or(list, |(_, last)| last);
        let by_right = from.member(&signed.by).is_some_and(|by| {
            by.may_change()
                && by
                    .public
                    .has_signed(SIGNED, signed.list.as_bytes(), &signed.signature)
        });

        by_right
            && list.is_sane()
            && match last {
                None => list.number == 0 && list.before.is_empty() && list.members.len() == 1,
                Some((before, last)) => {
                    list.group == last.group
                        && list.number == last.number + 1
                        && list.before == before.hash()
                        && last.removed.keys().all(|id| list.removed.contains_key(id))
                        && last.members.iter().all(|member| {
                            list.members.contains(member) || list.removed.contains_key(&member.id())
                        })
                }
            }
    }

    fn tip(&self) -> &(Signed, List) {
        // Never empty: see `found` and `read`.
        &self.0[self.0.len() - 1]
    }

    fn list(&self) -> &List {
        &self.tip().1
    }

    /// Names the state of the list.
    pub fn hash(&self) -> String {
        self.tip().0.hash()
    }

    pub fn number(&self) -> u64 {
        self.list().number
    }

    pub fn group(&self) -> &str {
        &self.list().group
    }

    pub fn members(&self) -> &[Member] {
        &self.list().members
    }

    pub fn member(&self, id: &str) -> Option<&Member> {
        self.list().member(id)
    }

    pub fn is_removed(&self, id: &str) -> bool {
        self.list().removed.contains_key(id)
    }

    /// Whether the list with this [`Chain::hash`] is one of these.
    pub fn has(&self, hash: &str) -> bool {
        self.0.iter().any(|(signed, _)| signed.hash() == hash)
    }

    /// Who removed the device `id`.
    pub fn removed_by(&self, id: &str) -> Option<String> {
        let at = self
            .0
            .iter()
            .position(|(_, list)| list.removed.contains_key(id))?;
        let before = &self.0[at.checked_sub(1)?].1;

        before
            .member(&self.0[at].0.by)
            .map(|member| member.name.clone())
    }

    /// The keys of what the devices keep, the newest last.
    pub fn keys(&self, me: &Identity) -> Result<Vec<Key>> {
        let wrapped = self.list().keys.get(&me.id()).ok_or(LinkError::Stranger)?;
        let all = zeroize::Zeroizing::new(
            me.unwrap_for_me(self.group().as_bytes(), wrapped)
                .ok_or(LinkError::Damaged)?,
        );

        if all.is_empty() {
            return Err(LinkError::Damaged);
        }

        all.chunks(32)
            .map(|key| key.try_into().map(Key).map_err(|_| LinkError::Damaged))
            .collect()
    }

    fn next(&self, me: &Identity, change: impl FnOnce(&mut List), keys: &[Key]) -> Result<Self> {
        let (signed, last) = self.tip();
        let mut list = last.clone();

        if !last.member(&me.id()).is_some_and(Member::may_change) || self.0.len() >= LONGEST {
            return Err(LinkError::NotAllowed);
        }

        list.number += 1;
        list.before = signed.hash();
        change(&mut list);
        list.wrap(keys)?;

        let mut next = self.clone();

        next.0.push(list.sign(me)?);
        Ok(next)
    }

    /// Let a device in.
    pub fn add(&self, me: &Identity, member: Member) -> Result<Self> {
        if !member.is_sane() || self.is_removed(&member.id()) {
            return Err(LinkError::Damaged);
        }

        if self.member(&member.id()).is_some() {
            return Ok(self.clone());
        }

        if self.members().len() >= MOST {
            return Err(LinkError::TooMany);
        }

        self.next(me, |list| list.members.push(member), &self.keys(me)?)
    }

    /// Take a device off the list. What is written from now on has a key it does not get. A
    /// computer that takes itself off knows that key: it goes by its own will.
    pub fn remove(&self, me: &Identity, id: &str) -> Result<Self> {
        let Some(gone) = self.member(id) else {
            return Ok(self.clone());
        };

        // Then there would be no list.
        if self.members().len() == 1 {
            return Err(LinkError::NotAllowed);
        }

        let name = gone.name.clone();
        let mut keys = self.keys(me)?;

        keys.push(Key::new()?);
        self.next(
            me,
            |list| {
                list.members.retain(|member| member.id() != id);
                list.removed.insert(id.to_owned(), name);
            },
            &keys,
        )
    }

    /// What holds for this device after it met one with `theirs`.
    pub fn meet(&self, theirs: &Self, me: &Identity) -> Result<Meeting> {
        let same = self
            .0
            .iter()
            .zip(&theirs.0)
            .take_while(|((ours, _), (theirs, _))| ours.hash() == theirs.hash())
            .count();
        let base = &self.0.get(..same).and_then(<[_]>::last);
        let Some((_, base)) = base else {
            return Err(LinkError::OtherGroup);
        };

        if same == theirs.0.len() {
            return Ok(Meeting::Keep);
        }

        if same == self.0.len() {
            return Ok(Meeting::Take(theirs.clone()));
        }

        let sides = [self, theirs].map(|chain| Side::new(base, &chain.0[same..]));
        // What the other side removed did not count here.
        let void = [
            sides[0].by.iter().any(|by| sides[1].gone.contains_key(by)),
            sides[1].by.iter().any(|by| sides[0].gone.contains_key(by)),
        ];

        if void == [true, true] {
            return Ok(Meeting::Conflict);
        }

        let (members, removed) = both(base, &sides);
        let ids: BTreeSet<String> = members.iter().map(Member::id).collect();
        let my_keys = self.keys(me)?;
        let their_keys = theirs.keys(me).unwrap_or_default();
        let holds = |chain: &Self, void: bool, keys: &[Key], others: &[Key]| {
            !void
                && chain.list().ids() == ids
                && removed.keys().all(|id| chain.is_removed(id))
                && others.iter().all(|key| keys.contains(key))
        };
        let ours_holds = holds(self, void[0], &my_keys, &their_keys);
        let theirs_holds = holds(theirs, void[1], &their_keys, &my_keys);

        match (ours_holds, theirs_holds) {
            (true, false) => return Ok(Meeting::Keep),
            (false, true) => return Ok(Meeting::Take(theirs.clone())),
            // The same on both: every device takes the same one.
            (true, true) if self.hash() < theirs.hash() => return Ok(Meeting::Keep),
            (true, true) => return Ok(Meeting::Take(theirs.clone())),
            (false, false) => {}
        }

        // Let in by a device that was removed at that time.
        if !ids.contains(&me.id()) {
            return Ok(Meeting::Take(theirs.clone()));
        }

        // Go on from the one where everything counted, else from the same one on every device.
        let may = |chain: &Self| chain.member(&me.id()).is_some_and(Member::may_change);
        let mut from = [(self, void[0]), (theirs, void[1])];

        from.sort_by_key(|(chain, void)| (*void, chain.hash()));

        let Some((from, false)) = from.into_iter().find(|(chain, _)| may(chain)) else {
            return Ok(Meeting::Apart);
        };
        let mut keys = my_keys;

        for key in their_keys {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }

        keys.push(Key::new()?);

        if members.len() > MOST {
            return Err(LinkError::TooMany);
        }

        from.next(
            me,
            |list| {
                list.members = members;
                list.removed.extend(removed);
            },
            &keys,
        )
        .map(Meeting::Joined)
    }

    /// The first list of `theirs` that is not one of these.
    pub fn parting(&self, theirs: &Self) -> Option<String> {
        theirs
            .0
            .iter()
            .map(|(signed, _)| signed.hash())
            .find(|hash| !self.has(hash))
    }
}

/// What one side did since both had the same list.
struct Side {
    by: BTreeSet<String>,
    gone: BTreeMap<String, String>,
    /// Who did it, whom it added, whom it removed.
    steps: Vec<(String, Vec<Member>, BTreeMap<String, String>)>,
}

impl Side {
    fn new(base: &List, lists: &[(Signed, List)]) -> Self {
        let mut before = base;
        let mut side = Self {
            by: BTreeSet::new(),
            gone: BTreeMap::new(),
            steps: Vec::new(),
        };

        for (signed, list) in lists {
            let added = list
                .members
                .iter()
                .filter(|member| !before.members.contains(member))
                .cloned()
                .collect();
            let gone: BTreeMap<String, String> = list
                .removed
                .iter()
                .filter(|(id, _)| !before.removed.contains_key(*id))
                .map(|(id, name)| (id.clone(), name.clone()))
                .collect();

            side.by.insert(signed.by.clone());
            side.gone.extend(gone.clone());
            side.steps.push((signed.by.clone(), added, gone));
            before = list;
        }

        side
    }
}

fn both(base: &List, sides: &[Side; 2]) -> (Vec<Member>, BTreeMap<String, String>) {
    let mut members = base.members.clone();
    let mut removed = base.removed.clone();

    for (side, other) in [(&sides[0], &sides[1]), (&sides[1], &sides[0])] {
        // Those it let in do not count either.
        let mut void: BTreeSet<String> = other.gone.keys().cloned().collect();

        for (by, added, gone) in &side.steps {
            if void.contains(by) {
                void.extend(added.iter().map(Member::id));
                continue;
            }

            for member in added {
                if !members.contains(member) {
                    members.push(member.clone());
                }
            }

            removed.extend(gone.clone());
        }
    }

    members.retain(|member| !removed.contains_key(&member.id()));
    (members, removed)
}

// region:    --- Tests

#[cfg(test)]
#[path = "members_tests.rs"]
mod tests;

// endregion: --- Tests
