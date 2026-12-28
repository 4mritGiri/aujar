//! Aujar Link: one connection between all devices of a person. The design, and why it is so, is in
//! `docs/adr/0003-aujar-link.md`.
//!
//! * [`keys`]: every device has two keys of its own, which never leave it.
//! * [`members`]: the signed list of the devices that belong together, and the keys of what they
//!   keep, wrapped for each of them.
//! * [`channel`]: an encrypted connection between two devices that know each other.
//! * [`exchange`]: what is said on it. Both have the same afterwards.
//! * [`pair`]: how a new device comes in. Both screens show the same six digits.
//! * [`book`]: what a device remembers of all this, in one file.
//! * [`net`]: finding each other and calling, on the same network.
//!
//! What is carried is not known here: see [`exchange::Files`].

pub mod book;
pub mod channel;
pub mod exchange;
pub mod keys;
pub mod members;
#[cfg(not(target_arch = "wasm32"))]
pub mod net;
pub mod pair;

use std::io;

/// Tried first, beside the one of the phones (15110).
pub const PORT: u16 = 15120;
/// What is said between two devices. Both tell which they know.
pub const PROTOCOL: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("The other device said something that cannot be read")]
    Damaged,
    #[error("The connection could not be encrypted")]
    Crypto,
    #[error("The other device does not know this one")]
    Stranger,
    #[error("This device was removed by another one")]
    Removed,
    #[error("The other device belongs to other devices")]
    OtherGroup,
    #[error("Two of your devices removed each other. Choose which one to keep")]
    Conflict,
    #[error("{0} has a newer Aujar. Update this device")]
    UpdateHere(String),
    #[error("{0} has an older Aujar. Update it")]
    UpdateThere(String),
    #[error("Only a computer that belongs to them can add or remove devices")]
    NotAllowed,
    #[error("There can be no more than {} devices", members::MOST)]
    TooMany,
    #[error("Link is not on")]
    Off,
    #[error("The numbers were not the same, or it was stopped")]
    Refused,
    #[error("This code is not the one on the computer\u{2019}s screen, or it is too old")]
    WrongCode,
    #[error("Your computer cannot be reached. Both have to be on the same Wi-Fi")]
    NotReached,
    /// In the words of [`net::PairState::Failed`].
    #[error("{0}")]
    Said(String),
}

pub type Result<T> = std::result::Result<T, LinkError>;

impl From<snow::Error> for LinkError {
    fn from(_: snow::Error) -> Self {
        Self::Crypto
    }
}

impl From<serde_json::Error> for LinkError {
    fn from(_: serde_json::Error) -> Self {
        Self::Damaged
    }
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];

    getrandom::fill(&mut bytes).map_err(|_| LinkError::Crypto)?;
    Ok(bytes)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }

    text.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// A hash of parts that cannot be taken for other parts.
pub(crate) fn hash(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};

    let mut hash = Sha256::new();

    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }

    hash.finalize().into()
}

pub(crate) fn keyed(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    use hmac::{Hmac, KeyInit, Mac};

    // A key of any length is fine for HMAC.
    let Ok(mut mac) = Hmac::<sha2::Sha256>::new_from_slice(key) else {
        unreachable!("HMAC takes any key")
    };

    for part in parts {
        mac.update(&(part.len() as u64).to_le_bytes());
        mac.update(part);
    }

    mac.finalize().into_bytes().into()
}

/// `name`, as it is shown in lists.
pub fn plain_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !is_turning(*c))
        .take(60)
        .collect();
    let name = name.trim();

    if name.is_empty() {
        "Device".to_owned()
    } else {
        name.to_owned()
    }
}

/// Turns the writing around, and so could make a name look like another one.
fn is_turning(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}
