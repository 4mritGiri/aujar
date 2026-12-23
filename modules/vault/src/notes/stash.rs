//! The stash: scraps of text kept at hand beside the notes, newest first.

use crate::disk;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Scraps kept; the oldest go first.
const MAX: usize = 200;
const MAX_FILE: u64 = 8 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Stash {
    path: PathBuf,
    scraps: Vec<String>,
}

impl Stash {
    /// Open the stash at `path`: empty when there is no file.
    pub fn open(path: &Path) -> io::Result<Self> {
        let scraps = match fs::metadata(path) {
            Ok(meta) if meta.len() > MAX_FILE => {
                return Err(io::Error::other("the stash is too large"));
            }
            Ok(_) => serde_json::from_slice(&fs::read(path)?)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };

        Ok(Self {
            path: path.to_path_buf(),
            scraps,
        })
    }

    pub fn scraps(&self) -> &[String] {
        &self.scraps
    }

    fn save(&mut self, scraps: Vec<String>) -> io::Result<()> {
        disk::replace(&self.path, &serde_json::to_vec_pretty(&scraps)?)?;
        // What was removed is gone, not in the copy of the last save.
        let _ = fs::remove_file(disk::backup_path(&self.path));

        self.scraps = scraps;
        Ok(())
    }

    /// Put `text` first. Blank text is not kept.
    pub fn add(&mut self, text: &str) -> io::Result<()> {
        let text = text.trim();

        if text.is_empty() {
            return Ok(());
        }

        let mut scraps = self.scraps.clone();

        scraps.insert(0, text.to_owned());
        scraps.truncate(MAX);
        self.save(scraps)
    }

    /// Remove the scrap at `index` if it still is `text`.
    pub fn remove(&mut self, index: usize, text: &str) -> io::Result<()> {
        if self.scraps.get(index).is_none_or(|scrap| scrap != text) {
            return Ok(());
        }

        let mut scraps = self.scraps.clone();

        scraps.remove(index);
        self.save(scraps)
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scraps_are_kept_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stash.json");
        let mut stash = Stash::open(&path).unwrap();

        stash.add("one").unwrap();
        stash.add("  ").unwrap();
        stash.add(" two ").unwrap();
        stash.remove(0, "one").unwrap();
        assert_eq!(Stash::open(&path).unwrap().scraps(), ["two", "one"]);

        stash.remove(0, "two").unwrap();
        assert_eq!(Stash::open(&path).unwrap().scraps(), ["one"]);
        assert!(!disk::backup_path(&path).exists());
    }

    #[test]
    fn a_damaged_file_is_an_error_not_an_empty_stash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stash.json");

        fs::write(&path, "{").unwrap();
        assert!(Stash::open(&path).is_err());
    }
}

// endregion: --- Tests
