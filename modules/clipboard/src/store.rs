//! The history on disk.
//!
//! With "Remember after logout" the folder holds `history.json` and `images/`; both are readable
//! by you alone (files 0600, folders 0700 on Unix). Without it, only the `images/` folder is
//! used, for this session's pictures, and it is emptied when the UI starts.

use crate::history::{Entry, History, Picture};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
};

/// The largest picture kept.
pub const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;

/// A history folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

/// The file name of a picture: named after its content, so the same picture copied twice is
/// one file.
pub fn image_name(bytes: &[u8], extension: &str) -> String {
    let mut hasher = DefaultHasher::new();

    bytes.hash(&mut hasher);

    format!("{:016x}.{extension}", hasher.finish())
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn history_file(&self) -> PathBuf {
        self.dir.join("history.json")
    }

    pub fn images_dir(&self) -> PathBuf {
        self.dir.join("images")
    }

    /// The saved history. A missing or damaged file is an empty history; entries whose picture
    /// is gone, or lies outside this folder, are dropped.
    pub fn load(&self) -> History {
        let Some(mut history) = fs::read(self.history_file())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<History>(&bytes).ok())
        else {
            return History::default();
        };

        let images = self.images_dir();

        history.entries.retain(|entry| match &entry.image {
            Some(picture) => picture.file.starts_with(&images) && picture.file.is_file(),
            None => true,
        });

        history
    }

    /// Write the history (a new file, then renamed over the old one, owner-only).
    pub fn save(&self, history: &History) -> std::io::Result<()> {
        make_private_dir(&self.dir)?;

        let bytes = serde_json::to_vec(history).map_err(std::io::Error::other)?;
        let file = self.history_file();
        let part = file.with_extension("json.part");

        write_private(&part, &bytes)?;
        fs::rename(&part, &file)
    }

    /// Save a picture's bytes into `images/`. `None` when it is too large or cannot be written.
    pub fn save_image(&self, bytes: &[u8], extension: &str) -> Option<Picture> {
        if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
            return None;
        }

        let dir = self.images_dir();
        let file = dir.join(image_name(bytes, extension));

        if !file.is_file() {
            make_private_dir(&self.dir).ok()?;
            make_private_dir(&dir).ok()?;

            let part = file.with_extension("part");

            if write_private(&part, bytes).is_err() || fs::rename(&part, &file).is_err() {
                let _ = fs::remove_file(&part);

                return None;
            }
        }

        Some(Picture {
            file,
            extension: extension.to_owned(),
            size: bytes.len() as u64,
        })
    }

    /// Delete the pictures of entries that went (only files inside this folder).
    pub fn forget(&self, gone: &[Entry]) {
        let images = self.images_dir();

        for picture in gone.iter().filter_map(|entry| entry.image.as_ref()) {
            if picture.file.starts_with(&images) {
                let _ = fs::remove_file(&picture.file);
            }
        }
    }

    /// Delete pictures no entry uses (left by an earlier run).
    pub fn forget_unused(&self, history: &History) {
        let Ok(files) = fs::read_dir(self.images_dir()) else {
            return;
        };

        for file in files.filter_map(Result::ok).map(|entry| entry.path()) {
            let used = history.entries.iter().any(|entry| {
                entry
                    .image
                    .as_ref()
                    .is_some_and(|picture| picture.file == file)
            });

            if !used {
                let _ = fs::remove_file(file);
            }
        }
    }

    /// Delete everything: the history file and every picture.
    pub fn wipe(&self) {
        let _ = fs::remove_file(self.history_file());
        let _ = fs::remove_dir_all(self.images_dir());
    }
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }

    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();

    options.write(true).create(true).truncate(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }

    let mut file = options.open(path)?;

    file.write_all(bytes)?;
    file.sync_all()
}

// region:    --- Tests

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

// endregion: --- Tests
