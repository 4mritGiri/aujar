//! An encrypted connection. With [`Channel::call`] and [`Channel::answer`] each side knows which
//! device the other one is (Noise `IK`). [`Channel::meet`] is for two that do not know each other
//! yet (Noise `NN`): then somebody could be between them, until [`crate::pair`] has shown that
//! nobody is.
//!
//! Every connection has keys of its own that are gone with it. What goes over it is counted:
//! nothing can be left out, put back or sent again.

use crate::{LinkError, Result, hex, keys::Identity};
use snow::{Builder, HandshakeState, TransportState};
use std::io::{self, Read, Write};

const KNOWN: &str = "Noise_IK_25519_ChaChaPoly_SHA256";
const UNKNOWN: &str = "Noise_NN_25519_ChaChaPoly_SHA256";
const ABOUT: &[u8] = b"aujar link 1";
/// The largest piece of Noise, and what is left of it for what is said.
const PIECE: usize = 65535;
const ROOM: usize = PIECE - 16;
/// The first four bytes a caller sends.
pub const KNOWN_CALLS: &[u8; 4] = b"AJL1";
pub const UNKNOWN_CALLS: &[u8; 4] = b"AJLP";
/// As the one above, by a device that has read the code on the screen.
pub const CODE_CALLS: &[u8; 4] = b"AJLQ";

pub struct Channel<S> {
    stream: S,
    noise: TransportState,
    /// The public key of the other device, as [`crate::keys::Public::call`].
    pub other: String,
    /// The same on both sides, and only on this connection.
    pub mark: Vec<u8>,
}

fn write_piece(stream: &mut impl Write, bytes: &[u8]) -> Result<()> {
    let length = u16::try_from(bytes.len()).map_err(|_| LinkError::Damaged)?;

    stream.write_all(&[&length.to_be_bytes(), bytes].concat())?;
    Ok(())
}

fn read_piece(stream: &mut impl Read) -> Result<Vec<u8>> {
    let mut length = [0; 2];

    stream.read_exact(&mut length)?;

    let mut bytes = vec![0; usize::from(u16::from_be_bytes(length))];

    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// The next part of the handshake; there is nothing to say in it.
fn say(noise: &mut HandshakeState, stream: &mut impl Write) -> Result<()> {
    let mut out = [0; 256];
    let length = noise.write_message(&[], &mut out)?;

    write_piece(stream, &out[..length])
}

fn hear(noise: &mut HandshakeState, stream: &mut impl Read) -> Result<()> {
    let mut nothing = [0; PIECE];

    noise.read_message(&read_piece(stream)?, &mut nothing)?;
    Ok(())
}

impl<S: Read + Write> Channel<S> {
    /// Call the device whose key is `other`. Nobody else can answer.
    pub fn call(mut stream: S, me: &Identity, other: &[u8; 32]) -> Result<Self> {
        let mut noise = Builder::new(KNOWN.parse()?)
            .prologue(ABOUT)?
            .local_private_key(me.call())?
            .remote_public_key(other)?
            .build_initiator()?;

        stream.write_all(KNOWN_CALLS)?;
        say(&mut noise, &mut stream)?;
        hear(&mut noise, &mut stream)?;
        Self::new(stream, noise)
    }

    /// Answer who calls, after [`KNOWN_CALLS`]. Who it is says [`Channel::other`].
    pub fn answer(mut stream: S, me: &Identity) -> Result<Self> {
        let mut noise = Builder::new(KNOWN.parse()?)
            .prologue(ABOUT)?
            .local_private_key(me.call())?
            .build_responder()?;

        hear(&mut noise, &mut stream)?;
        say(&mut noise, &mut stream)?;
        Self::new(stream, noise)
    }

    /// With somebody unknown. `calls`: this side began, and says so with this.
    pub fn meet(mut stream: S, calls: Option<&[u8; 4]>) -> Result<Self> {
        let builder = Builder::new(UNKNOWN.parse()?).prologue(ABOUT)?;
        let noise = if let Some(kind) = calls {
            let mut noise = builder.build_initiator()?;

            stream.write_all(kind)?;
            say(&mut noise, &mut stream)?;
            hear(&mut noise, &mut stream)?;
            noise
        } else {
            let mut noise = builder.build_responder()?;

            hear(&mut noise, &mut stream)?;
            say(&mut noise, &mut stream)?;
            noise
        };

        Self::new(stream, noise)
    }

    fn new(stream: S, noise: HandshakeState) -> Result<Self> {
        Ok(Self {
            stream,
            other: noise.get_remote_static().map_or_else(String::new, hex),
            mark: noise.get_handshake_hash().to_vec(),
            noise: noise.into_transport_mode()?,
        })
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let length = u32::try_from(bytes.len()).map_err(|_| LinkError::Damaged)?;
        let mut sealed = vec![0; PIECE];
        let (first, rest) = bytes.split_at(bytes.len().min(ROOM - 4));
        let first = [&length.to_be_bytes(), first].concat();

        for piece in std::iter::once(first.as_slice()).chain(rest.chunks(ROOM)) {
            let length = self.noise.write_message(piece, &mut sealed)?;

            write_piece(&mut self.stream, &sealed[..length])?;
        }

        self.stream.flush()?;
        Ok(())
    }

    /// What the other said; an error when it is longer than `most`.
    pub fn receive(&mut self, most: usize) -> Result<Vec<u8>> {
        let mut first = self.piece()?;
        let length = first
            .first_chunk::<4>()
            .map(|length| u32::from_be_bytes(*length) as usize)
            .filter(|length| *length <= most)
            .ok_or(LinkError::Damaged)?;

        first.drain(..4);

        // As it comes: a length alone takes no memory.
        while first.len() < length {
            let more = self.piece()?;

            if more.is_empty() {
                return Err(LinkError::Damaged);
            }

            first.extend_from_slice(&more);
        }

        if first.len() == length {
            Ok(first)
        } else {
            Err(LinkError::Damaged)
        }
    }

    fn piece(&mut self) -> Result<Vec<u8>> {
        let sealed = read_piece(&mut self.stream)?;
        let mut plain = vec![0; sealed.len()];
        let length = self.noise.read_message(&sealed, &mut plain)?;

        plain.truncate(length);
        Ok(plain)
    }

    pub fn stream(&self) -> &S {
        &self.stream
    }
}

/// A connection that ended, as opposed to one where something wrong was said.
pub fn is_over(error: &LinkError) -> bool {
    matches!(error, LinkError::Io(error) if matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::TimedOut
            | io::ErrorKind::WouldBlock
    ))
}

// region:    --- Tests

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::keys::to_32;
    use std::net::{TcpListener, TcpStream};

    /// Two ends of one connection.
    pub(crate) fn wire() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let one = TcpStream::connect(listener.local_addr().unwrap()).unwrap();

        (one, listener.accept().unwrap().0)
    }

    fn skip_four(stream: &mut TcpStream) {
        stream.read_exact(&mut [0; 4]).unwrap();
    }

    #[test]
    fn two_devices_know_each_other_and_talk() {
        let (a, b) = (Identity::new().unwrap(), Identity::new().unwrap());
        let (here, mut there) = wire();
        let (key, a_key) = (to_32(&b.public().call).unwrap(), a.public().call);
        let long: Vec<u8> = (0..300_000_u32).map(|i| i as u8).collect();
        let answers = std::thread::spawn({
            let long = long.clone();

            move || {
                skip_four(&mut there);

                let mut channel = Channel::answer(there, &b).unwrap();

                assert_eq!(channel.other, a_key);
                assert_eq!(channel.receive(400_000).unwrap(), long);
                assert_eq!(channel.receive(0).unwrap(), b"");
                channel.send(b"yes").unwrap();
                // Longer than it wants to hear.
                assert!(channel.receive(10).is_err());
            }
        });
        let mut channel = Channel::call(here, &a, &key).unwrap();

        channel.send(&long).unwrap();
        channel.send(b"").unwrap();
        assert_eq!(channel.receive(10).unwrap(), b"yes");
        channel.send(b"more than ten").unwrap();
        answers.join().unwrap();
    }

    #[test]
    fn another_device_cannot_answer() {
        let (a, b, c) = (
            Identity::new().unwrap(),
            Identity::new().unwrap(),
            Identity::new().unwrap(),
        );
        let (here, mut there) = wire();
        let answers = std::thread::spawn(move || {
            skip_four(&mut there);
            assert!(Channel::answer(there, &c).is_err());
        });

        assert!(Channel::call(here, &a, &to_32(&b.public().call).unwrap()).is_err());
        answers.join().unwrap();
    }
}

// endregion: --- Tests
