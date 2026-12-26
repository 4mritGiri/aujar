//! Notes and the vault.
//!
//! * [`notes`]: quick notes and checklists (colors, labels, pins, archive, trash, reminders),
//!   in a file only you can read. Not encrypted, so they are there without a password.
//! * [`vault`]: passwords, one-time codes and private notes in one file, encrypted with a key
//!   made from the master password. Nothing in it is readable without that password, and there
//!   is no way to recover it.
//! * [`wallet`]: payment cards and addresses, kept in the vault.
//! * [`pin`]: a short PIN in place of the master password while Aujar runs.
//! * [`leaks`]: whether a password is in a known leak.
//! * [`import`]: passwords from a browser's or another manager's CSV export.

pub mod browser;
pub mod disk;
pub mod generate;
pub mod import;
pub mod leaks;
pub mod notes;
pub mod pin;
pub mod secret;
pub mod site;
pub mod totp;
pub mod vault;
pub mod wallet;

pub use secret::Secret;
pub use vault::{Item, Kind, Vault, VaultError, apart::VaultKey};
pub use wallet::{Address, Card};

/// Where the notes and the vault are kept, each in a folder of its own:
/// `$XDG_DATA_HOME/aujar` (`~/.local/share/aujar`), `%APPDATA%\aujar` on Windows.
pub fn data_dir() -> std::path::PathBuf {
    use std::path::PathBuf;

    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    };

    base.unwrap_or_else(std::env::temp_dir).join("aujar")
}

/// The notes file.
pub fn notes_path() -> std::path::PathBuf {
    data_dir().join("notes").join("notes.json")
}

/// The stash's file, beside the notes.
pub fn stash_path() -> std::path::PathBuf {
    data_dir().join("notes").join("stash.json")
}

/// Where the sticky notes are on the desktop.
pub fn stickies_path() -> std::path::PathBuf {
    data_dir().join("notes").join("stickies.json")
}

/// Where the notes window was, and how large.
pub fn window_path() -> std::path::PathBuf {
    data_dir().join("notes").join("window.json")
}

/// Where one was in the books that were read.
pub fn reading_path() -> std::path::PathBuf {
    data_dir().join("notes").join("reading.json")
}

/// The browsers that may fill in passwords.
pub fn browsers_path() -> std::path::PathBuf {
    data_dir().join("vault").join("browsers.json")
}

/// The vault file.
pub fn vault_path() -> std::path::PathBuf {
    data_dir().join("vault").join("vault")
}

/// A new random id: 16 hex digits (it is part of result ids, never a path).
pub fn new_id() -> std::io::Result<String> {
    let mut bytes = [0u8; 8];

    getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;

    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
