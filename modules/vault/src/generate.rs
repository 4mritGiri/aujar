//! New passwords, and a rough measure of how good one is.

use crate::Secret;
use zeroize::Zeroizing;

/// Shortest and longest generated password.
pub const LENGTHS: std::ops::RangeInclusive<usize> = 8..=64;

// Characters that are easily mistaken for each other (`l`, `1`, `I`, `O`, `0`) are left out.
const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS: &[u8] = b"23456789";
const SYMBOLS: &[u8] = b"!@#$%^&*-_=+?.";

/// A random password of `length` characters with lower and upper case letters and digits
/// (and symbols), at least one of each.
pub fn password(length: usize, symbols: bool) -> std::io::Result<Secret> {
    let length = length.clamp(*LENGTHS.start(), *LENGTHS.end());
    let mut classes = vec![LOWER, UPPER, DIGITS];

    if symbols {
        classes.push(SYMBOLS);
    }

    let alphabet: Vec<u8> = classes.concat();

    // Drawn again until every class is there: unlike placing one of each, this keeps all
    // passwords that qualify equally likely.
    loop {
        let mut text = Zeroizing::new(String::with_capacity(length));

        for _ in 0..length {
            text.push(char::from(alphabet[below(alphabet.len())?]));
        }

        if classes
            .iter()
            .all(|class| text.bytes().any(|byte| class.contains(&byte)))
        {
            return Ok(Secret::new(text.as_str()));
        }
    }
}

/// A random number below `limit` (at most 256), every one equally likely.
fn below(limit: usize) -> std::io::Result<usize> {
    let fair = 256 - 256 % limit;

    loop {
        let mut byte = [0u8; 1];

        getrandom::fill(&mut byte).map_err(std::io::Error::other)?;

        if usize::from(byte[0]) < fair {
            return Ok(usize::from(byte[0]) % limit);
        }
    }
}

/// How hard a password is to guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    Weak,
    Fair,
    Strong,
}

impl Strength {
    pub fn label(self) -> &'static str {
        match self {
            Self::Weak => "Weak",
            Self::Fair => "Fair",
            Self::Strong => "Strong",
        }
    }
}

/// A rough guess from length, variety and a few very common patterns. It can call a bad
/// password fair (it knows no dictionary), so it is a hint and never a gate.
pub fn strength(password: &str) -> Strength {
    const COMMON: [&str; 10] = [
        "password", "qwerty", "123456", "admin", "welcome", "letmein", "iloveyou", "nepal",
        "abc123", "111111",
    ];

    let lower = password.to_lowercase();
    let mut pool = 0.0_f64;

    for (present, size) in [
        (password.chars().any(|c| c.is_lowercase()), 26.0),
        (password.chars().any(|c| c.is_uppercase()), 26.0),
        (password.chars().any(|c| c.is_ascii_digit()), 10.0),
        (password.chars().any(|c| !c.is_alphanumeric()), 20.0),
    ] {
        if present {
            pool += size;
        }
    }

    // `aaaaaaaa` and `abcdefgh` count as little more than one character.
    let codes: Vec<i64> = lower.chars().map(|c| i64::from(u32::from(c))).collect();
    let steps = codes
        .windows(2)
        .filter(|pair| (pair[1] - pair[0]).abs() > 1)
        .count();
    let mut length = (steps + 1).min(codes.len()) as f64;

    for word in COMMON {
        if lower.contains(word) {
            length -= word.len() as f64 - 1.0;
        }
    }

    match length.max(0.0) * pool.max(1.0).log2() {
        bits if bits < 45.0 => Strength::Weak,
        bits if bits < 70.0 => Strength::Fair,
        _ => Strength::Strong,
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_passwords_have_every_class_and_the_length() {
        for symbols in [false, true] {
            for length in [8, 20, 64] {
                let password = password(length, symbols).unwrap();
                let text = password.reveal();

                assert_eq!(text.len(), length);
                assert!(text.bytes().any(|b| LOWER.contains(&b)));
                assert!(text.bytes().any(|b| UPPER.contains(&b)));
                assert!(text.bytes().any(|b| DIGITS.contains(&b)));
                assert_eq!(text.bytes().any(|b| SYMBOLS.contains(&b)), symbols);
            }
        }

        assert_eq!(password(1, true).unwrap().reveal().len(), 8);
        assert_ne!(password(20, true).unwrap(), password(20, true).unwrap());
    }

    #[test]
    fn strength_is_not_fooled_by_the_obvious() {
        assert_eq!(strength(""), Strength::Weak);
        assert_eq!(strength("aaaaaaaaaaaaaaaa"), Strength::Weak);
        assert_eq!(strength("abcdefghijklmnop"), Strength::Weak);
        assert_eq!(strength("Password123"), Strength::Weak);
        assert_eq!(
            strength(password(20, true).unwrap().reveal()),
            Strength::Strong
        );
    }
}

// endregion: --- Tests
