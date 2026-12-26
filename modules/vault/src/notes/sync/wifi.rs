//! A phone that reaches the sync folder over the same Wi-Fi, without anything that carries the
//! folder to it. The computer gives out and takes the folder's files ([`serve`]); the phone reads
//! and writes them as if the folder were its own ([`super::phone`]).
//!
//! * The computer shows a code ([`Invite`]) with where it is and a secret that works once.
//! * The phone calls and asks to be let in. It gets the key of the folder, and a secret of its own
//!   for the next times. Taken off the list, it is not let in any more.
//! * Both ends of a [`Link`] know the secret and add something new, so every call has keys of its
//!   own. What goes over the air is encrypted with them, and counted: nothing can be left out,
//!   put back or sent again. The files in it are encrypted once more, as in the folder.

#[cfg(not(target_arch = "wasm32"))]
pub mod serve;

use super::{Result, SyncError, is_plain, keyed};
use crate::{
    totp::base32,
    vault::{Key, encode, open, random, seal_with, take, to_key},
};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

/// What the code that connects a phone starts with.
pub const CODE: &str = "AUJAR-WIFI:1:";
/// Tried first. The one after that of Mouse Borders, with some room.
pub const PORT: u16 = 15110;
/// A call begins with this, the caller's id and its part of the keys.
const HELLO: &[u8; 4] = b"AJW1";
/// Asks a network for the computer that knows an id, and its answer.
const FIND: &[u8; 4] = b"AJW?";
const HERE: &[u8; 4] = b"AJW!";
const ID: usize = 8;
const PART: usize = 32;
const SECRET: usize = 20;
/// The answer to a caller that is not known.
const STRANGER: &[u8] = b"stranger";

/// What a phone needs to call a computer. Whoever has it can too.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    secret: Vec<u8>,
    pub port: u16,
    /// Where the computer was, the likeliest first.
    pub addresses: Vec<Ipv4Addr>,
}

impl std::fmt::Debug for Invite {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Invite({:?}:{})", self.addresses, self.port)
    }
}

impl Invite {
    pub fn new(port: u16, addresses: Vec<Ipv4Addr>) -> Result<Self> {
        Ok(Self {
            secret: random::<SECRET>()?.to_vec(),
            port,
            addresses,
        })
    }

    /// The text of the QR code.
    pub fn code(&self) -> crate::Secret {
        let addresses: Vec<String> = self.addresses.iter().map(Ipv4Addr::to_string).collect();

        crate::Secret::new(format!(
            "{CODE}{}:{}:{}",
            encode(&self.secret).reveal(),
            self.port,
            addresses.join("/")
        ))
    }

    pub fn read(code: &str) -> Option<Self> {
        let code = code.trim();

        code.get(..CODE.len())?
            .eq_ignore_ascii_case(CODE)
            .then_some(())?;

        let mut parts = code[CODE.len()..].split(':');
        let secret = base32(parts.next()?)?.to_vec();
        let port = parts.next()?.parse().ok().filter(|port| *port > 0)?;
        let addresses: Vec<Ipv4Addr> = parts
            .next()?
            .split('/')
            .map(|address| address.parse().ok().filter(|address| is_near(*address)))
            .collect::<Option<_>>()?;

        (secret.len() == SECRET && parts.next().is_none()).then_some(Self {
            secret,
            port,
            addresses,
        })
    }

    fn id(&self) -> [u8; ID] {
        id_of(&self.secret)
    }

    /// Call the computer. Send what this gives, and hand the answer to [`Call::answered`].
    pub fn call(&self) -> Result<Call> {
        let part = random::<PART>()?;

        Ok(Call {
            secret: self.secret.clone(),
            part,
            hello: [&HELLO[..], &self.id(), &part].concat(),
        })
    }

    /// To send to everybody on the network when the computer is not where it was.
    pub fn find(&self) -> Vec<u8> {
        [&FIND[..], &self.id()].concat()
    }

    /// The port in the computer's answer to [`Invite::find`].
    pub fn found(&self, answer: &[u8]) -> Option<u16> {
        let port = answer.strip_prefix(HERE)?.strip_prefix(&self.id())?;

        Some(u16::from_be_bytes(port.try_into().ok()?))
    }
}

/// An address of a network at home or at work, never one on the internet.
pub fn is_near(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local() || address.is_loopback()
}

/// Names a secret without telling it.
fn id_of(secret: &[u8]) -> [u8; ID] {
    let mut id = [0; ID];

    if let Some(key) = secret_key(secret) {
        id.copy_from_slice(&keyed(&key, &[b"aujar wifi id"])[..ID]);
    }

    id
}

fn secret_key(secret: &[u8]) -> Option<Key> {
    let mut key = [0; 32];

    key.get_mut(..secret.len())?.copy_from_slice(secret);
    to_key(&key)
}

/// A call that was not answered yet.
pub struct Call {
    secret: Vec<u8>,
    part: [u8; PART],
    pub hello: Vec<u8>,
}

impl Call {
    pub fn answered(self, answer: &[u8]) -> Result<Link> {
        if answer == STRANGER {
            return Err(SyncError::Stranger);
        }

        let part: [u8; PART] = answer.try_into().map_err(|_| SyncError::Damaged)?;

        Link::new(&self.secret, &self.part, &part, true).ok_or(SyncError::Damaged)
    }
}

/// One end of a call.
pub struct Link {
    out: Key,
    back: Key,
    sent: u64,
    got: u64,
}

impl Link {
    fn new(secret: &[u8], caller: &[u8], computer: &[u8], calls: bool) -> Option<Self> {
        let secret = secret_key(secret)?;
        let key = |way: &[u8]| Key::new(keyed(&secret, &[b"aujar wifi", way, caller, computer]));
        let (to, from) = (key(b"to the computer"), key(b"from the computer"));
        let (out, back) = if calls { (to, from) } else { (from, to) };

        Some(Self {
            out,
            back,
            sent: 0,
            got: 0,
        })
    }

    pub fn seal(&mut self, plain: &[u8]) -> Result<Vec<u8>> {
        let count = self.sent.to_le_bytes();
        let mut nonce = [0; crate::vault::NONCE];

        // Counted, and the key is of this call: never used twice.
        nonce[..count.len()].copy_from_slice(&count);
        self.sent += 1;
        seal_with(nonce, &self.out, &count, plain).map_err(|_| SyncError::Crypto)
    }

    /// `None` when it is not the next thing the other end said.
    pub fn open(&mut self, sealed: &[u8]) -> Option<Vec<u8>> {
        let plain = open(&self.back, &self.got.to_le_bytes(), sealed)?;

        self.got += 1;
        Some(plain.to_vec())
    }
}

// ---- What is said --------------------------------------------------------------------------

/// What a phone asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Let me in; what I am called.
    Join(String),
    /// What is in `devices` or `objects`.
    List(String),
    Read(Vec<String>),
    Write(String, Vec<u8>),
    /// Take me off the list.
    Leave,
}

/// What a phone that was let in gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// The computer's name.
    pub name: String,
    /// The file `key` of the folder, and the code that opens it.
    pub lock: Vec<u8>,
    pub code: crate::Secret,
    /// For the next times, in place of the one in the code.
    secret: Vec<u8>,
}

impl Welcome {
    /// How to call from now on.
    pub fn next(&self, invite: &Invite) -> Invite {
        Invite {
            secret: self.secret.clone(),
            ..invite.clone()
        }
    }
}

impl Ask {
    pub fn to_bytes(&self) -> Vec<u8> {
        let (kind, rest) = match self {
            Self::Join(name) => (b'J', name.as_bytes().to_vec()),
            Self::List(folder) => (b'L', folder.as_bytes().to_vec()),
            Self::Read(paths) => (b'R', paths.join("\n").into_bytes()),
            Self::Write(path, bytes) => (b'W', [path.as_bytes(), b"\n", bytes].concat()),
            Self::Leave => (b'X', Vec::new()),
        };

        [&[kind], rest.as_slice()].concat()
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (kind, rest) = bytes.split_first()?;
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).ok();

        Some(match kind {
            b'J' => Self::Join(text(rest)?),
            b'L' => Self::List(text(rest).filter(|name| name == "devices" || name == "objects")?),
            b'R' => {
                let paths: Vec<String> = text(rest)?.lines().map(str::to_owned).collect();

                paths
                    .iter()
                    .all(|path| path == "key" || is_file(path))
                    .then_some(Self::Read(paths))?
            }
            b'W' => {
                let end = rest.iter().position(|byte| *byte == b'\n')?;
                let path = text(&rest[..end]).filter(|path| is_file(path))?;

                Self::Write(path, rest[end + 1..].to_vec())
            }
            b'X' => Self::Leave,
            _ => return None,
        })
    }
}

/// `devices/<id>` or `objects/<name>`, and nothing that leads elsewhere.
fn is_file(path: &str) -> bool {
    path.split_once('/')
        .is_some_and(|(folder, name)| matches!(folder, "devices" | "objects") && is_plain(name))
}

/// An answer: what was asked for, or why not.
pub fn answer(answer: std::result::Result<Vec<u8>, String>) -> Vec<u8> {
    let (kind, rest) = match answer {
        Ok(bytes) => (0, bytes),
        Err(error) => (1, error.into_bytes()),
    };

    [&[kind], rest.as_slice()].concat()
}

pub fn read_answer(bytes: &[u8]) -> std::result::Result<&[u8], String> {
    match bytes.split_first() {
        Some((0, rest)) => Ok(rest),
        Some((_, error)) => Err(String::from_utf8_lossy(error).into_owned()),
        None => Err("The answer is empty".to_owned()),
    }
}

/// The files for [`Ask::Read`], in the order asked for; `None` for one that is not there. They
/// may be fewer: ask for the rest again.
pub fn read_files(mut rest: &[u8]) -> Option<Vec<Option<Vec<u8>>>> {
    let mut files = Vec::new();

    while !rest.is_empty() {
        let [there] = take::<1>(&mut rest)?;
        let length = usize::try_from(u32::from_be_bytes(take(&mut rest)?)).ok()?;
        let (file, after) = rest.split_at_checked(length)?;

        rest = after;
        files.push((there == 1).then(|| file.to_vec()));
    }

    Some(files)
}

#[cfg(not(target_arch = "wasm32"))]
fn put_file(out: &mut Vec<u8>, file: Option<&[u8]>) {
    let bytes = file.unwrap_or_default();

    out.push(u8::from(file.is_some()));
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(0).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// `name`, as it is shown in lists.
#[cfg(not(target_arch = "wasm32"))]
fn plain_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(60)
        .collect::<String>()
        .trim()
        .to_owned();

    if name.is_empty() {
        "Phone".to_owned()
    } else {
        name
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn invite() -> Invite {
        Invite::new(PORT, vec![[192, 168, 1, 7].into(), [10, 0, 0, 3].into()]).unwrap()
    }

    fn pair(invite: &Invite) -> (Link, Link) {
        let call = invite.call().unwrap();
        let part = [7; PART];
        let computer = Link::new(&invite.secret, &call.part, &part, false).unwrap();

        (call.answered(&part).unwrap(), computer)
    }

    #[test]
    fn a_code_is_read_again() {
        let invite = invite();
        let code = invite.code();

        assert_eq!(Invite::read(code.reveal()), Some(invite.clone()));
        assert_eq!(Invite::read(&code.reveal().to_lowercase()), Some(invite));

        for bad in [
            "",
            "AUJAR-WIFI:1:",
            "AUJAR-SYNC:1:ABCD",
            "AUJAR-WIFI:1:ABCD:15110:192.168.1.7",
            &code.reveal().replace("192.168.1.7", "8.8.8.8"),
            &code.reveal().replace("15110", "0"),
            &format!("{}:more", code.reveal()),
        ] {
            assert_eq!(Invite::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_link_takes_only_what_comes_next() {
        let (mut phone, mut computer) = pair(&invite());
        let first = phone.seal(b"one").unwrap();
        let second = phone.seal(b"two").unwrap();

        assert_eq!(computer.open(&second), None);
        assert_eq!(computer.open(&first).unwrap(), b"one");
        assert_eq!(computer.open(&first), None);

        let mut changed = second.clone();

        changed[30] ^= 1;
        assert_eq!(computer.open(&changed), None);
        assert_eq!(computer.open(&second).unwrap(), b"two");

        // Not its own words, sent back.
        let own = phone.seal(b"three").unwrap();

        assert_eq!(phone.open(&own), None);

        let back = computer.seal(b"four").unwrap();

        assert_eq!(phone.open(&back).unwrap(), b"four");
    }

    #[test]
    fn another_secret_or_call_opens_nothing() {
        let one = invite();
        let (mut phone, _) = pair(&one);
        let (_, mut other) = pair(&invite());
        let (_, mut later) = pair(&one);
        let said = phone.seal(b"hello").unwrap();

        assert_eq!(other.open(&said), None);
        assert_eq!(later.open(&said), None);
        assert!(matches!(
            one.call().unwrap().answered(STRANGER),
            Err(SyncError::Stranger)
        ));
        assert!(one.call().unwrap().answered(b"short").is_err());
    }

    #[test]
    fn questions_are_read_again_and_lead_nowhere_else() {
        let name = "0123456789abcdef";

        for ask in [
            Ask::Join("Sita\u{2019}s phone".into()),
            Ask::List("devices".into()),
            Ask::Read(vec!["key".into(), format!("objects/{name}")]),
            Ask::Read(Vec::new()),
            Ask::Write(format!("devices/{name}"), b"a\nb".to_vec()),
            Ask::Leave,
        ] {
            assert_eq!(Ask::read(&ask.to_bytes()), Some(ask));
        }

        for bad in [
            Ask::List("..".into()),
            Ask::Read(vec!["../notes.json".into()]),
            Ask::Read(vec![format!("objects/{name}"), "/etc/passwd".into()]),
            Ask::Write("key".into(), Vec::new()),
            Ask::Write(format!("objects/../{name}"), Vec::new()),
            Ask::Write("objects/a.part".into(), Vec::new()),
        ] {
            assert_eq!(Ask::read(&bad.to_bytes()), None, "{bad:?}");
        }

        assert_eq!(Ask::read(b""), None);
        assert_eq!(Ask::read(b"Wno end"), None);
    }

    #[test]
    fn files_and_answers_are_read_again() {
        let mut out = Vec::new();

        put_file(&mut out, Some(b"one"));
        put_file(&mut out, None);
        put_file(&mut out, Some(b""));
        assert_eq!(
            read_files(&out).unwrap(),
            [Some(b"one".to_vec()), None, Some(Vec::new())]
        );
        assert_eq!(read_files(&out[..out.len() - 1]), None);
        assert_eq!(read_answer(&answer(Ok(b"x".to_vec()))), Ok(&b"x"[..]));
        assert_eq!(read_answer(&answer(Err("no".into()))), Err("no".into()));
        assert!(read_answer(b"").is_err());
    }

    #[test]
    fn a_name_is_fit_for_a_list() {
        assert_eq!(plain_name(" Lenovo\n TB "), "Lenovo TB");
        assert_eq!(plain_name("\u{7}"), "Phone");
        assert_eq!(plain_name(&"x".repeat(99)).len(), 60);
    }
}

// endregion: --- Tests
