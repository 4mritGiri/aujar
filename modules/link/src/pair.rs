//! How a new device comes in, without anything to type.
//!
//! The two do not know each other, so somebody could stand between them and be the other one to
//! both. Then the connections differ, and so do the six digits that are made of them. A person
//! compares the digits on the two screens.
//!
//! Six digits are few: somebody in the middle must not be able to try until they fit. So the
//! computer that lets in ties itself to its random part first, sees the other's, and only then
//! shows its own. Whoever is in the middle has to choose before it knows, and has one try in a
//! million.
//!
//! ```text
//! new device                       computer
//!     |------- Noise NN ------------->|
//!     |<------ hash of its part ------|
//!     |------- who I am, my part ---->|
//!     |<------ who I am, its part ----|   both show 482 915
//!     |                               |   "the same" on both
//!     |<------ the list of devices ---|
//! ```
//!
//! A phone has a camera. The computer shows a code with a secret in it ([`Invite`]) that is used once,
//! and each side proves to the other that it knows it ([`Pairing::prove`]). Nobody in the middle can, so
//! there is nothing to compare; the computer still asks its user before it gives anything out.

use crate::{
    LinkError, PROTOCOL, Result,
    channel::Channel,
    hash, hex, keyed,
    keys::Identity,
    members::{Chain, Kind, Member},
    random, unhex,
};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::Ipv4Addr,
};

const SHORT: usize = 4096;
const LISTS: usize = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Card {
    speaks: (u32, u32),
    member: Member,
    part: [u8; 32],
}

/// How the code on the screen begins.
pub const CODE: &str = "AUJAR-LINK:1:";
const SECRET: usize = 20;
/// Addresses in a code: with more it is hard to read.
pub const ADDRESSES: usize = 3;

/// What the code on a computer's screen says: where it is, and a secret for one device.
#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub at: Vec<Ipv4Addr>,
    pub port: u16,
    pub(crate) secret: [u8; SECRET],
}

impl std::fmt::Debug for Invite {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Invite({:?}:{})", self.at, self.port)
    }
}

impl Invite {
    pub fn new(at: Vec<Ipv4Addr>, port: u16) -> Result<Self> {
        let mut at = at;

        at.truncate(ADDRESSES);
        Ok(Self {
            at,
            port,
            secret: random()?,
        })
    }

    /// Capital letters and digits: that makes a QR code with fewer dots.
    pub fn code(&self) -> zeroize::Zeroizing<String> {
        let mut bytes = zeroize::Zeroizing::new(self.port.to_be_bytes().to_vec());

        bytes.extend_from_slice(&self.secret);

        for address in &self.at {
            bytes.extend_from_slice(&address.octets());
        }

        zeroize::Zeroizing::new(format!("{CODE}{}", hex(&bytes).to_uppercase()))
    }

    pub fn read(code: &str) -> Option<Self> {
        let code = code.trim();

        code.get(..CODE.len())?
            .eq_ignore_ascii_case(CODE)
            .then_some(())?;

        let bytes = zeroize::Zeroizing::new(unhex(&code[CODE.len()..])?);
        let (port, rest) = bytes.split_first_chunk::<2>()?;
        let (secret, places) = rest.split_first_chunk::<SECRET>()?;
        let port = u16::from_be_bytes(*port);
        let at: Vec<Ipv4Addr> = places
            .chunks(4)
            .map(|place| Some(Ipv4Addr::from(<[u8; 4]>::try_from(place).ok()?)))
            .collect::<Option<_>>()?;
        let near = |at: &Ipv4Addr| at.is_private() || at.is_link_local() || at.is_loopback();

        (port > 0 && (1..=ADDRESSES).contains(&at.len()) && at.iter().all(near)).then_some(Self {
            at,
            port,
            secret: *secret,
        })
    }
}

/// The same time for every answer.
fn is_same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// Two devices that wait for the person to compare.
pub struct Pairing<S> {
    channel: Channel<S>,
    pub digits: String,
    pub other: Member,
}

fn tie(part: &[u8; 32]) -> [u8; 32] {
    hash(&[b"aujar link part", part])
}

/// Six digits of all that both sides have seen.
fn digits(mark: &[u8], computer: &[u8], new: &[u8]) -> String {
    let hash = hash(&[b"aujar link digits", mark, computer, new]);
    let (first, _) = hash.split_first_chunk::<8>().unwrap_or((&[0; 8], &[]));
    let number = u64::from_be_bytes(*first) % 1_000_000;

    format!("{:03} {:03}", number / 1000, number % 1000)
}

fn read_card(bytes: &[u8]) -> Result<Card> {
    let card: Card = serde_json::from_slice(bytes)?;
    let name = card.member.name.clone();

    if !card.member.is_sane() {
        Err(LinkError::Damaged)
    } else if card.speaks.0 > PROTOCOL {
        Err(LinkError::UpdateHere(name))
    } else if card.speaks.1 < PROTOCOL {
        Err(LinkError::UpdateThere(name))
    } else {
        Ok(card)
    }
}

fn card(me: Member, part: [u8; 32]) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&Card {
        speaks: (PROTOCOL, PROTOCOL),
        member: me,
        part,
    })?)
}

impl<S: Read + Write> Pairing<S> {
    /// On the computer that lets the other one in.
    pub fn host(mut channel: Channel<S>, me: Member) -> Result<Self> {
        let part = random()?;

        channel.send(&tie(&part))?;

        let theirs = channel.receive(SHORT)?;
        let other = read_card(&theirs)?;
        let ours = card(me, part)?;

        channel.send(&ours)?;
        Ok(Self {
            digits: digits(&channel.mark, &ours, &theirs),
            other: other.member,
            channel,
        })
    }

    /// On the new device.
    pub fn join(mut channel: Channel<S>, me: Member) -> Result<Self> {
        let tied = channel.receive(SHORT)?;
        let ours = card(me, random()?)?;

        channel.send(&ours)?;

        let theirs = channel.receive(SHORT)?;
        let other = read_card(&theirs)?;

        if tie(&other.part)[..] != tied[..] {
            return Err(LinkError::Damaged);
        }

        Ok(Self {
            digits: digits(&channel.mark, &theirs, &ours),
            other: other.member,
            channel,
        })
    }

    pub fn stream(&self) -> &S {
        self.channel.stream()
    }

    /// Both have read the same code: show it to the other side, and see that it is so there. What is
    /// shown is of this connection only and fits no other one. `new`: this is the new device,
    /// which goes first, so that a stranger learns nothing.
    pub fn prove(&mut self, invite: &Invite, new: bool) -> Result<()> {
        let mark = self.channel.mark.clone();
        let key = hash(&[b"aujar link code", &invite.secret]);
        let proof = |of: &[u8]| keyed(&key, &[of, &mark]);
        let check = |channel: &mut Channel<S>, of: &[u8]| {
            if is_same(&channel.receive(SHORT)?, &proof(of)) {
                Ok(())
            } else {
                Err(LinkError::WrongCode)
            }
        };

        if new {
            self.channel.send(&proof(b"new"))?;
            check(&mut self.channel, b"computer")
        } else {
            check(&mut self.channel, b"new")?;
            self.channel.send(&proof(b"computer"))
        }
    }

    /// The person said that the digits are the same: give the new device the list it is in.
    pub fn let_in(mut self, chain: &Chain) -> Result<()> {
        self.channel.send(&chain.to_bytes()?)?;
        // It has it.
        self.channel.receive(SHORT)?;
        Ok(())
    }

    /// The person said here too that they are the same: take the list. `keep` has to have it
    /// written down when it gives back.
    pub fn enter(mut self, me: &Identity, keep: impl FnOnce(Chain) -> Result<()>) -> Result<()> {
        let chain = Chain::read(&self.channel.receive(LISTS)?)?;

        // Of the device whose digits were compared, and with both in it.
        if chain.member(&self.other.id()) != Some(&self.other) || chain.member(&me.id()).is_none() {
            return Err(LinkError::Damaged);
        }

        chain.keys(me)?;
        keep(chain)?;
        // Not said, the computer shows a device that is not there; no harm.
        let _ = self.channel.send(b"");
        Ok(())
    }
}

/// How a device calls itself.
pub fn card_of(me: &Identity, name: &str, kind: Kind) -> Member {
    Member::new(me, name, kind)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::tests::wire;
    use std::net::TcpStream;

    fn ends() -> (Channel<TcpStream>, Channel<TcpStream>) {
        let (new, mut computer) = wire();
        let other = std::thread::spawn(move || {
            computer.read_exact(&mut [0; 4]).unwrap();
            Channel::meet(computer, None).unwrap()
        });

        (
            Channel::meet(new, Some(crate::channel::UNKNOWN_CALLS)).unwrap(),
            other.join().unwrap(),
        )
    }

    #[test]
    fn both_see_the_same_digits_and_the_new_one_gets_the_list() {
        let (host, guest) = (Identity::new().unwrap(), Identity::new().unwrap());
        let chain = Chain::found(&host, "Laptop", None).unwrap();
        let (new, computer) = ends();
        let new_card = card_of(&guest, "Desk", Kind::Computer);
        let host_card = chain.members()[0].clone();
        let lets = std::thread::spawn({
            let chain = chain.clone();

            move || {
                let pairing = Pairing::host(computer, host_card).unwrap();
                let digits = pairing.digits.clone();
                let chain = chain.add(&host, pairing.other.clone()).unwrap();

                pairing.let_in(&chain).unwrap();
                (digits, chain)
            }
        });
        let pairing = Pairing::join(new, new_card).unwrap();
        let digits = pairing.digits.clone();
        let mut got = None;

        assert_eq!(pairing.other.name, "Laptop");
        pairing
            .enter(&guest, |chain| {
                got = Some(chain);
                Ok(())
            })
            .unwrap();

        let (theirs, list) = lets.join().unwrap();

        assert_eq!(digits, theirs);
        assert_eq!(digits.len(), 7);
        assert_eq!(got.unwrap(), list);
    }

    #[test]
    fn somebody_in_the_middle_gives_two_different_numbers() {
        let ids: Vec<Identity> = (0..3).map(|_| Identity::new().unwrap()).collect();
        let card = |at: usize, name: &str| card_of(&ids[at], name, Kind::Computer);
        // The new device and the computer each talk to the one in the middle.
        let (new, middle_a) = ends();
        let (middle_b, computer) = ends();
        let (laptop, desk) = (card(0, "Laptop"), card(1, "Desk"));
        let (as_laptop, as_desk) = (card(2, "Laptop"), card(2, "Desk"));
        let threads = [
            std::thread::spawn(move || Pairing::join(new, desk).unwrap().digits),
            std::thread::spawn(move || Pairing::host(computer, laptop).unwrap().digits),
            std::thread::spawn(move || Pairing::host(middle_a, as_laptop).unwrap().digits),
            std::thread::spawn(move || Pairing::join(middle_b, as_desk).unwrap().digits),
        ];
        let [seen_new, seen_computer, a, b] = threads.map(|thread| thread.join().unwrap());

        assert_eq!((&seen_new, &seen_computer), (&a, &b));
        assert_ne!(seen_new, seen_computer);
    }

    #[test]
    fn a_code_is_read_again_and_nothing_else_is() {
        let at = vec![Ipv4Addr::new(192, 168, 1, 7), Ipv4Addr::new(10, 0, 0, 2)];
        let invite = Invite::new(at, 15121).unwrap();
        let code = invite.code();

        assert_eq!(Invite::read(&code), Some(invite.clone()));
        assert_eq!(
            Invite::read(&format!(" {}\n", code.to_lowercase())),
            Some(invite.clone())
        );
        assert!(!format!("{invite:?}").contains(&hex(&invite.secret)));

        for wrong in [
            "",
            "AUJAR-LINK:1:",
            "AUJAR-WIFI:1:00",
            "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
            &code[..code.len() - 2],
            &code[..code.len() - 16],
            &format!("{}08080808", &code[..code.len() - 8]),
            &format!(
                "{}0A000003",
                *Invite::new(vec![Ipv4Addr::LOCALHOST; 3], 1).unwrap().code()
            ),
        ] {
            assert_eq!(Invite::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_who_has_read_the_code_can_show_it() {
        let ids: Vec<Identity> = (0..2).map(|_| Identity::new().unwrap()).collect();
        let at = vec![Ipv4Addr::LOCALHOST];
        let shown = Invite::new(at.clone(), 1).unwrap();
        let guess = Invite::new(at, 1).unwrap();
        let try_with = |read: Invite| {
            let (new, computer) = ends();
            let shown = shown.clone();
            let host = card_of(&ids[0], "Laptop", Kind::Computer);
            let lets = std::thread::spawn(move || {
                Pairing::host(computer, host).unwrap().prove(&shown, false)
            });
            let phone = Pairing::join(new, card_of(&ids[1], "Pixel 8", Kind::Phone))
                .unwrap()
                .prove(&read, true);

            (lets.join().unwrap(), phone)
        };

        assert!(matches!(try_with(shown.clone()), (Ok(()), Ok(()))));

        let (host, phone) = try_with(guess);

        assert!(matches!(host, Err(LinkError::WrongCode)));
        assert!(phone.is_err());
    }

    #[test]
    fn a_code_cannot_be_shown_on_by_one_in_the_middle() {
        let ids: Vec<Identity> = (0..3).map(|_| Identity::new().unwrap()).collect();
        let invite = Invite::new(vec![Ipv4Addr::LOCALHOST], 1).unwrap();
        let (new, middle_a) = ends();
        let (middle_b, computer) = ends();
        let cards = [("Pixel", 1), ("Laptop", 0), ("Laptop", 2), ("Pixel", 2)]
            .map(|(name, at)| card_of(&ids[at], name, Kind::Phone));
        let [phone, laptop, as_laptop, as_phone] = cards;
        let real = invite.clone();
        let lets = std::thread::spawn(move || {
            Pairing::host(computer, laptop).unwrap().prove(&real, false)
        });
        let joins =
            std::thread::spawn(move || Pairing::join(new, phone).unwrap().prove(&invite, true));
        // It hands on what the phone shows, as it came.
        let mut a = Pairing::host(middle_a, as_laptop).unwrap();
        let mut b = Pairing::join(middle_b, as_phone).unwrap();
        let shown = a.channel.receive(SHORT).unwrap();

        b.channel.send(&shown).unwrap();
        assert!(matches!(lets.join().unwrap(), Err(LinkError::WrongCode)));
        assert!(b.channel.receive(SHORT).is_err());
        drop((a, b));
        assert!(joins.join().unwrap().is_err());
    }

    #[test]
    fn a_part_that_was_changed_after_the_other_was_seen_is_refused() {
        let ids: Vec<Identity> = (0..2).map(|_| Identity::new().unwrap()).collect();
        let (new, mut computer) = ends();
        let liar = card_of(&ids[0], "Laptop", Kind::Computer);
        let lies = std::thread::spawn(move || {
            computer.send(&tie(&[1; 32])).unwrap();
            computer.receive(SHORT).unwrap();
            computer.send(&card(liar, [2; 32]).unwrap()).unwrap();
        });

        assert!(matches!(
            Pairing::join(new, card_of(&ids[1], "Desk", Kind::Computer)),
            Err(LinkError::Damaged)
        ));
        lies.join().unwrap();
    }
}

// endregion: --- Tests
