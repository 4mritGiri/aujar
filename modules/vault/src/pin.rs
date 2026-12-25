//! A short PIN in place of the master password, once that was typed since Aujar started.
//!
//! A PIN is quickly guessed by a program, so it is worth nothing on its own: what it opens is
//! only in the memory of the running Aujar ([`PinLock`]), never in a file, and is gone after a
//! few wrong ones. The PIN itself is kept beside the vault, encrypted with the vault's key, so
//! that it works again after the master password was typed the next time.

use crate::{
    Secret, Vault, VaultError, VaultKey, disk,
    vault::{Kdf, SALT, open, random, to_key, wrap},
};
use std::path::{Path, PathBuf};

/// Shorter than any master password, so that one field does for both.
pub const LENGTH: std::ops::RangeInclusive<usize> = 4..=7;
/// So many wrong ones, then the master password is asked for.
pub const TRIES: u8 = 5;

/// Whether `text` is a PIN, and not a master password.
pub fn is_pin(text: &str) -> bool {
    LENGTH.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Why `pin` should not be one.
pub fn check(pin: &str) -> Result<(), &'static str> {
    if !is_pin(pin) {
        return Err("A PIN has 4 to 7 digits");
    }

    let steps: Vec<i16> = pin
        .as_bytes()
        .windows(2)
        .map(|pair| i16::from(pair[1]) - i16::from(pair[0]))
        .collect();

    if [-1, 0, 1]
        .iter()
        .any(|step| steps.iter().all(|other| other == step))
    {
        return Err("That PIN is guessed first: choose digits that do not follow each other");
    }

    Ok(())
}

fn path(vault: &Path) -> PathBuf {
    vault.with_file_name("pin")
}

/// The PIN that is set on this computer, for whoever has the key.
pub fn read(vault: &Path, key: &VaultKey) -> Option<Secret> {
    let plain = open(key.key(), b"pin", &std::fs::read(path(vault)).ok()?)?;
    let pin = Secret::new(std::str::from_utf8(&plain).ok()?.trim_end());

    is_pin(pin.reveal()).then_some(pin)
}

/// Whether one is set, as far as can be told while the vault is locked.
pub fn is_set(vault: &Path) -> bool {
    path(vault).is_file()
}

/// Set the PIN, or none.
pub fn set(vault: &Path, key: &VaultKey, pin: Option<&str>) -> Result<(), VaultError> {
    let Some(pin) = pin else {
        return match std::fs::remove_file(path(vault)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        };
    };
    // The file does not tell how long it is.
    let sealed = crate::vault::seal(key.key(), b"pin", format!("{pin:<16}").as_bytes())?;

    disk::replace_only(&path(vault), &sealed)?;
    Ok(())
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PinError {
    #[error("Wrong PIN. {0} more tries, then the master password is needed")]
    Wrong(u8),
    #[error("Too many wrong PINs. Type the master password")]
    TooMany,
}

/// The vault's key, wrapped with the PIN. Only in memory.
pub struct PinLock {
    salt: [u8; SALT],
    kdf: Kdf,
    sealed: Vec<u8>,
    left: u8,
}

impl PinLock {
    /// Slow on purpose, like unlocking.
    pub fn new(pin: &str, key: &VaultKey) -> Result<Self, VaultError> {
        Self::with(pin, key, Kdf::STANDARD)
    }

    fn with(pin: &str, key: &VaultKey, kdf: Kdf) -> Result<Self, VaultError> {
        let salt = random()?;

        Ok(Self {
            salt,
            kdf,
            sealed: wrap(&kdf.key(pin, &salt)?, b"by pin", key.key())?.to_vec(),
            left: TRIES,
        })
    }

    /// The vault's key. After [`PinError::TooMany`] it never opens again.
    pub fn open(&mut self, pin: &str) -> Result<VaultKey, PinError> {
        if self.left == 0 {
            return Err(PinError::TooMany);
        }

        // Counted before it is tried.
        self.left -= 1;

        let key = self
            .kdf
            .key(pin, &self.salt)
            .ok()
            .and_then(|key| open(&key, b"by pin", &self.sealed))
            .and_then(|key| to_key(&key));

        match key {
            Some(key) => {
                self.left = TRIES;
                Ok(VaultKey::new(key))
            }
            None if self.left == 0 => {
                self.sealed.clear();
                Err(PinError::TooMany)
            }
            None => Err(PinError::Wrong(self.left)),
        }
    }
}

impl Vault {
    /// Open it with a key from [`Vault::key`].
    pub fn open_with_key(path: &Path, key: &VaultKey) -> Result<Self, VaultError> {
        Self::open_with(path, key.key().clone())
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    const QUICK: Kdf = Kdf {
        memory_kib: 8,
        passes: 1,
        lanes: 1,
    };

    fn vault() -> (tempfile::TempDir, PathBuf, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault");
        let (vault, _) = Vault::create_with(&path, "a long password", QUICK).unwrap();

        (dir, path, vault)
    }

    #[test]
    fn digits_that_are_guessed_first_are_refused() {
        for pin in ["", "123", "12345678", "12a4", "1111", "1234", "9876"] {
            assert!(check(pin).is_err(), "{pin}");
        }

        for pin in ["2580", "1357", "1123", "7294051"] {
            assert!(check(pin).is_ok(), "{pin}");
        }
    }

    #[test]
    fn it_opens_the_vault() {
        let (_dir, path, vault) = vault();
        let mut lock = PinLock::with("2580", &vault.key(), QUICK).unwrap();

        drop(vault);

        let key = lock.open("2580").unwrap();

        assert!(Vault::open_with_key(&path, &key).is_ok());
    }

    #[test]
    fn a_few_wrong_ones_end_it() {
        let (_dir, _, vault) = vault();
        let mut lock = PinLock::with("2580", &vault.key(), QUICK).unwrap();

        assert_eq!(lock.open("1470").err(), Some(PinError::Wrong(TRIES - 1)));
        // A right one starts the count again.
        assert!(lock.open("2580").is_ok());

        for left in (1..TRIES).rev() {
            assert_eq!(lock.open("1470").err(), Some(PinError::Wrong(left)));
        }

        assert_eq!(lock.open("1470").err(), Some(PinError::TooMany));
        assert_eq!(lock.open("2580").err(), Some(PinError::TooMany));
    }

    #[test]
    fn it_is_kept_encrypted_and_only_for_this_vault() {
        let (dir, path, vault) = vault();
        let (other, _) =
            Vault::create_with(&dir.path().join("other"), "another password", QUICK).unwrap();

        assert_eq!(read(&path, &vault.key()), None);
        set(&path, &vault.key(), Some("2580")).unwrap();

        let file = std::fs::read(dir.path().join("pin")).unwrap();

        assert!(!file.windows(4).any(|part| part == b"2580"));
        assert_eq!(read(&path, &vault.key()), Some(Secret::new("2580")));
        assert_eq!(read(&path, &other.key()), None);

        set(&path, &vault.key(), None).unwrap();
        assert!(!is_set(&path));
    }
}

// endregion: --- Tests
