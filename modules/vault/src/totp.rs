//! One-time codes (RFC 6238), as authenticator apps show them.

use hmac::{Hmac, KeyInit, Mac};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hash {
    Sha1,
    Sha256,
    Sha512,
}

/// What makes the codes.
pub struct Totp {
    key: Zeroizing<Vec<u8>>,
    hash: Hash,
    digits: u32,
    period: u64,
}

impl Totp {
    /// From what websites give: the secret in base32 (spaces and lower case are fine), or the
    /// `otpauth://totp/...` address inside their QR code.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let mut totp = Self {
            key: Zeroizing::new(Vec::new()),
            hash: Hash::Sha1,
            digits: 6,
            period: 30,
        };

        if text.to_ascii_lowercase().starts_with("otpauth://") {
            if !text.to_ascii_lowercase().starts_with("otpauth://totp/") {
                return None;
            }

            for pair in text.split_once('?')?.1.split('&') {
                let (name, value) = pair.split_once('=')?;

                match name.to_ascii_lowercase().as_str() {
                    "secret" => totp.key = base32(value)?,
                    "digits" => totp.digits = value.parse().ok()?,
                    "period" => totp.period = value.parse().ok()?,
                    "algorithm" => {
                        totp.hash = match value.to_ascii_uppercase().as_str() {
                            "SHA1" => Hash::Sha1,
                            "SHA256" => Hash::Sha256,
                            "SHA512" => Hash::Sha512,
                            _ => return None,
                        }
                    }
                    _ => {}
                }
            }
        } else {
            totp.key = base32(text)?;
        }

        (!totp.key.is_empty()
            && (6..=8).contains(&totp.digits)
            && (10..=300).contains(&totp.period))
        .then_some(totp)
    }

    /// The code at `now` (Unix seconds) and the seconds it stays valid.
    pub fn code(&self, now: u64) -> Option<(String, u64)> {
        let counter = (now / self.period).to_be_bytes();
        let digest = match self.hash {
            Hash::Sha1 => sign::<Hmac<sha1::Sha1>>(&self.key, &counter)?,
            Hash::Sha256 => sign::<Hmac<sha2::Sha256>>(&self.key, &counter)?,
            Hash::Sha512 => sign::<Hmac<sha2::Sha512>>(&self.key, &counter)?,
        };
        let at = usize::from(digest.last()? & 15);
        let word: [u8; 4] = digest.get(at..at + 4)?.try_into().ok()?;
        let number = (u32::from_be_bytes(word) & 0x7fff_ffff) % 10u32.pow(self.digits);

        Some((
            format!("{number:0width$}", width = self.digits as usize),
            self.period - now % self.period,
        ))
    }
}

/// What a set-up code says about itself: who made it and for which account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Label {
    pub issuer: String,
    pub account: String,
}

/// `Example:sita@example.com` and `issuer=Example` of an `otpauth://` address.
pub fn label(address: &str) -> Label {
    let Some((_, rest)) = address.split_once("://totp/") else {
        return Label::default();
    };
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = unescape(path);
    let (before, account) = path.split_once(':').unwrap_or(("", &path));
    let issuer = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("issuer="))
        .map(unescape)
        .unwrap_or_default();

    Label {
        issuer: clean(if issuer.trim().is_empty() {
            before
        } else {
            &issuer
        }),
        account: clean(account),
    }
}

/// A page can write anything here: one short line of it.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn unescape(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();

    while let [first, after @ ..] = rest {
        let escaped = (*first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());

        bytes.push(match (escaped, first) {
            (Some(byte), _) => byte,
            (None, b'+') => b' ',
            (None, byte) => *byte,
        });
        rest = if escaped.is_some() {
            &after[2..]
        } else {
            after
        };
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

fn sign<M: Mac + KeyInit>(key: &[u8], message: &[u8]) -> Option<Vec<u8>> {
    let mut mac = <M as KeyInit>::new_from_slice(key).ok()?;

    mac.update(message);
    Some(mac.finalize().into_bytes().to_vec())
}

/// Base32 (RFC 4648); spaces, dashes, padding and case do not matter.
pub(crate) fn base32(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(Vec::new());
    let (mut buffer, mut bits) = (0u32, 0u32);

    for c in text.chars() {
        let value = match c.to_ascii_uppercase() {
            letter @ 'A'..='Z' => u32::from(letter) - u32::from('A'),
            digit @ '2'..='7' => u32::from(digit) - u32::from('2') + 26,
            ' ' | '-' | '=' => continue,
            _ => return None,
        };

        buffer = (buffer << 5) | value;
        bits += 5;

        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
        }
    }

    Some(bytes)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6238, appendix B (8 digits).
    #[test]
    fn codes_match_the_standard() {
        // "12345678901234567890" in base32, and the longer keys of the other hashes.
        let sha1 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let sha256 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA";
        let code = |secret: &str, algorithm: &str, now: u64| {
            Totp::parse(&format!(
                "otpauth://totp/x?secret={secret}&digits=8&algorithm={algorithm}&issuer=x"
            ))
            .unwrap()
            .code(now)
            .unwrap()
            .0
        };

        assert_eq!(code(sha1, "SHA1", 59), "94287082");
        assert_eq!(code(sha1, "SHA1", 1_111_111_109), "07081804");
        assert_eq!(code(sha1, "SHA1", 20_000_000_000), "65353130");
        assert_eq!(code(sha256, "SHA256", 59), "46119246");
        assert_eq!(code(sha256, "SHA256", 1_234_567_890), "91819424");
    }

    #[test]
    fn plain_secrets_give_six_digits_and_the_time_left() {
        let totp = Totp::parse("gezd gnbv gy3t qojq gezd gnbv gy3t qojq").unwrap();

        assert_eq!(totp.code(59), Some(("287082".to_owned(), 1)));
        assert_eq!(totp.code(60).unwrap().1, 30);
    }

    #[test]
    fn nonsense_is_refused() {
        for text in [
            "",
            "not base32!",
            "otpauth://hotp/x?secret=GEZDGNBV&counter=1",
            "otpauth://totp/x?secret=GEZDGNBV&digits=40",
            "otpauth://totp/x?secret=GEZDGNBV&period=0",
            "otpauth://totp/x",
        ] {
            assert!(Totp::parse(text).is_none(), "{text}");
        }
    }
}

// endregion: --- Tests
