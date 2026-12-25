//! Which notes are shown on the desktop, and where. It is about this computer's screens, so it
//! is in a file of its own beside the notes and not in them.

use crate::disk;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Places remembered for notes that are not shown; the oldest go first.
const MAX: usize = 200;
const MAX_FILE: u64 = 1024 * 1024;

/// Where a note is on the desktop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sticky {
    pub note: String,
    /// Shown now, and again when Aujar starts.
    pub open: bool,
    /// Above other windows.
    pub top: bool,
    /// Its left upper corner; none where the desktop does not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(f32, f32)>,
    pub size: (f32, f32),
}

#[derive(Debug, Default)]
pub struct Stickies {
    path: PathBuf,
    /// The one changed last is the last.
    all: Vec<Sticky>,
}

impl Stickies {
    /// Read those at `path`: none when there is no file.
    pub fn open(path: &Path) -> io::Result<Self> {
        let all = match fs::metadata(path) {
            Ok(meta) if meta.len() > MAX_FILE => {
                return Err(io::Error::other(
                    "the file of the sticky notes is too large",
                ));
            }
            Ok(_) => serde_json::from_slice(&fs::read(path)?)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };

        Ok(Self {
            path: path.to_path_buf(),
            all,
        })
    }

    pub fn all(&self) -> &[Sticky] {
        &self.all
    }

    pub fn get(&self, note: &str) -> Option<&Sticky> {
        self.all.iter().find(|sticky| sticky.note == note)
    }

    /// Whether the last one was above other windows: a new one is too. At first it is.
    pub fn top(&self) -> bool {
        self.all.last().is_none_or(|sticky| sticky.top)
    }

    /// Remember `sticky`, in place of what was known of its note.
    pub fn put(&mut self, sticky: Sticky) -> io::Result<()> {
        if self.get(&sticky.note) == Some(&sticky) {
            return Ok(());
        }

        let mut all = self.all.clone();

        all.retain(|known| known.note != sticky.note);
        all.push(sticky);

        while all.len() > MAX
            && let Some(at) = all.iter().position(|sticky| !sticky.open)
        {
            all.remove(at);
        }

        self.save(all)
    }

    /// The note is not on the desktop any more. Its place is kept for the next time.
    pub fn close(&mut self, note: &str) -> io::Result<()> {
        let mut all = self.all.clone();

        for sticky in all.iter_mut().filter(|sticky| sticky.note == note) {
            sticky.open = false;
        }

        self.save(all)
    }

    /// Forget those whose note is not there any more.
    pub fn keep(&mut self, is_there: impl Fn(&str) -> bool) -> io::Result<()> {
        let mut all = self.all.clone();

        all.retain(|sticky| is_there(&sticky.note));
        self.save(all)
    }

    fn save(&mut self, all: Vec<Sticky>) -> io::Result<()> {
        if all != self.all {
            disk::replace_only(&self.path, &serde_json::to_vec_pretty(&all)?)?;
            self.all = all;
        }

        Ok(())
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn sticky(note: &str, open: bool) -> Sticky {
        Sticky {
            note: note.to_owned(),
            open,
            top: false,
            at: Some((10., 20.)),
            size: (300., 280.),
        }
    }

    #[test]
    fn a_closed_note_keeps_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stickies.json");
        let mut stickies = Stickies::open(&path).unwrap();

        assert!(stickies.top());
        stickies.put(sticky("a", true)).unwrap();
        stickies.put(sticky("b", true)).unwrap();
        stickies.close("a").unwrap();
        assert!(!stickies.top());

        let read = Stickies::open(&path).unwrap();

        assert_eq!(read.get("a"), Some(&sticky("a", false)));
        assert_eq!(read.get("b"), Some(&sticky("b", true)));
    }

    #[test]
    fn notes_that_are_gone_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let mut stickies = Stickies::open(&dir.path().join("stickies.json")).unwrap();

        stickies.put(sticky("a", true)).unwrap();
        stickies.put(sticky("b", false)).unwrap();
        stickies.keep(|note| note == "b").unwrap();
        assert_eq!(stickies.all(), [sticky("b", false)]);
    }

    #[test]
    fn only_closed_ones_make_room() {
        let dir = tempfile::tempdir().unwrap();
        let mut stickies = Stickies::open(&dir.path().join("stickies.json")).unwrap();

        stickies.all = (0..MAX)
            .map(|at| sticky(&at.to_string(), at != 5))
            .collect();
        stickies.put(sticky("new", true)).unwrap();
        assert_eq!(stickies.all().len(), MAX);
        assert!(stickies.get("5").is_none() && stickies.get("0").is_some());
    }
}

// endregion: --- Tests
