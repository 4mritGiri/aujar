//! Passwords copied from Aujar's vault are not shared with other machines, nor kept in the
//! clipboard history.
//!
//! Wayland's clipboard gives Aujar no way to mark its own copy as secret, so the UI notes it in
//! a small file only this user can read, in the per-user runtime folder: for each of the last
//! copies a random salt and 24 bits of a salted SHA-256. That is enough to recognise the text
//! when it is read back, and too little to find a password with.

use crate::backend::{Clipboard, ClipboardContent};
use async_trait::async_trait;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// How many copies are remembered.
const KEPT: usize = 16;
/// For how long: a copy that could not be cleared is still recognised the same day.
const KEPT_SECS: u64 = 24 * 60 * 60;

fn file() -> PathBuf {
    aujar_config::platform::runtime_dir().join("aujar-secret-copies")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn mark(salt: &str, text: &str) -> String {
    let digest = Sha256::new()
        .chain_update(salt.as_bytes())
        // Read back, the text may have gained a line break.
        .chain_update(text.trim_end_matches(['\r', '\n']).as_bytes())
        .finalize();

    digest[..3]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Remember that `text`, about to be copied, is a secret.
pub fn remember(text: &str) -> std::io::Result<()> {
    remember_in(&file(), text, now())
}

/// Whether `text` was copied as a secret.
pub fn is_secret(text: &str) -> bool {
    is_secret_in(&file(), text, now())
}

fn remember_in(path: &Path, text: &str, now: u64) -> std::io::Result<()> {
    let mut salt = [0u8; 16];

    getrandom::fill(&mut salt).map_err(std::io::Error::other)?;

    let salt: String = salt.iter().map(|byte| format!("{byte:02x}")).collect();
    let old = fs::read_to_string(path).unwrap_or_default();
    let mut lines = vec![format!("{now} {salt} {}", mark(&salt, text))];

    lines.extend(old.lines().take(KEPT - 1).map(str::to_owned));

    // A new file each time: whatever is at that name is replaced, never written into.
    let part = path.with_extension("part");
    let _ = fs::remove_file(&part);
    let mut options = fs::OpenOptions::new();

    options.write(true).create_new(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    std::io::Write::write_all(&mut options.open(&part)?, lines.join("\n").as_bytes())?;
    fs::rename(&part, path)
}

fn is_secret_in(path: &Path, text: &str, now: u64) -> bool {
    let Ok(lines) = fs::read_to_string(path) else {
        return false;
    };

    lines.lines().any(|line| {
        let mut parts = line.split(' ');
        let (Some(at), Some(salt), Some(kept)) = (parts.next(), parts.next(), parts.next()) else {
            return false;
        };

        at.parse::<u64>()
            .is_ok_and(|at| now.saturating_sub(at) < KEPT_SECS)
            && mark(salt, text) == kept
    })
}

/// The clipboard as Mouse Borders may see it: a secret copy reads as nothing.
struct WithoutSecrets(Box<dyn Clipboard>);

pub(crate) fn without_secrets(clipboard: Box<dyn Clipboard>) -> Arc<dyn Clipboard> {
    Arc::new(WithoutSecrets(clipboard))
}

#[async_trait]
impl Clipboard for WithoutSecrets {
    fn change_token(&self) -> Option<u64> {
        self.0.change_token()
    }

    fn polls_in_background(&self) -> bool {
        self.0.polls_in_background()
    }

    async fn read(&self) -> crate::error::Result<Option<ClipboardContent>> {
        Ok(self
            .0
            .read()
            .await?
            .filter(|content| !matches!(content, ClipboardContent::Text(text) if is_secret(text))))
    }

    async fn write(&self, content: &ClipboardContent) -> crate::error::Result<()> {
        self.0.write(content).await
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aujar-{name}-{}", std::process::id()));

        fs::create_dir_all(&dir).unwrap();
        dir.join("copies")
    }

    #[test]
    fn a_copied_secret_is_recognised_for_a_day() {
        let path = temp("secret-copy");

        assert!(!is_secret_in(&path, "hunter2", 100));
        remember_in(&path, "hunter2", 100).unwrap();
        remember_in(&path, "other", 101).unwrap();

        assert!(is_secret_in(&path, "hunter2", 200));
        assert!(is_secret_in(&path, "hunter2\n", 200));
        assert!(!is_secret_in(&path, "hunter", 200));
        assert!(!is_secret_in(&path, "hunter2", 100 + KEPT_SECS));
        assert!(!fs::read_to_string(&path).unwrap().contains("hunter2"));

        for index in 0..KEPT {
            remember_in(&path, &format!("newer {index}"), 300).unwrap();
        }

        assert!(!is_secret_in(&path, "hunter2", 301));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}

// endregion: --- Tests
