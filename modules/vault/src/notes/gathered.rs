//! What was gathered for a note: words, links, pictures and files on a shelf beside its text, each
//! with where it is from.

use super::files;
use crate::new_id;
use serde::{Deserialize, Serialize};
use std::io;

/// The longest text kept in one.
pub const LONGEST: usize = 100_000;

/// One thing on the shelf.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    /// Tells it from the others, also on another computer.
    pub id: String,
    /// The words, or one address. Of a file, nothing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// `files/<name>`; empty for words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// What the file was called.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A web address, a folder or an application; empty when it is not known.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
    pub at: u64,
}

/// What a [`Clip`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Link,
    Picture,
    File,
}

impl Clip {
    /// `None` when there is nothing in `text`.
    pub fn text(text: &str, from: &str, at: u64) -> io::Result<Option<Self>> {
        let text = text.trim();

        if text.is_empty() {
            return Ok(None);
        }

        if text.len() > LONGEST {
            return Err(io::Error::other("the text is too long; keep it as a note"));
        }

        Ok(Some(Self {
            id: new_id()?,
            text: text.to_owned(),
            from: from.to_owned(),
            at,
            ..Self::default()
        }))
    }

    /// A file that is kept already, as `files/<name>`.
    pub fn file(file: &str, name: &str, from: &str, at: u64) -> io::Result<Self> {
        Ok(Self {
            id: new_id()?,
            file: file.to_owned(),
            name: name.to_owned(),
            from: from.to_owned(),
            at,
            ..Self::default()
        })
    }

    pub fn kind(&self) -> ClipKind {
        if !self.file.is_empty() {
            let picture = files::ending(&self.file).is_some_and(|ending| {
                matches!(
                    ending.as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
                )
            });

            return if picture {
                ClipKind::Picture
            } else {
                ClipKind::File
            };
        }

        if is_web(&self.text) && !self.text.contains(char::is_whitespace) {
            ClipKind::Link
        } else {
            ClipKind::Text
        }
    }

    /// Whether it is from a page that can be opened.
    pub fn is_from_web(&self) -> bool {
        is_web(&self.from)
    }
}

fn is_web(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

/// The shelves of both as one. What was taken off one stays only if the other changed it.
pub(super) fn merge(base: &[Clip], a: &[Clip], b: &[Clip]) -> Vec<Clip> {
    let find = |list: &[Clip], id: &str| list.iter().find(|clip| clip.id == id).cloned();
    let mut ids: Vec<(u64, &str)> = Vec::new();

    for clip in a.iter().chain(b) {
        if !ids.iter().any(|(_, id)| *id == clip.id) {
            ids.push((clip.at, &clip.id));
        }
    }

    // The same order whichever side they are from: as they were gathered.
    ids.sort_unstable();
    ids.iter()
        .filter_map(|(_, id)| {
            let old = find(base, id);

            match (find(a, id), find(b, id)) {
                (Some(x), Some(y)) => Some(if old.as_ref() == Some(&x) { y } else { x }),
                (Some(one), None) | (None, Some(one)) => {
                    (old.as_ref() != Some(&one)).then_some(one)
                }
                (None, None) => None,
            }
        })
        .collect()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(id: &str, at: u64) -> Clip {
        Clip {
            id: id.to_owned(),
            text: id.to_owned(),
            at,
            ..Clip::default()
        }
    }

    #[test]
    fn what_a_clip_is() {
        let kind = |text: &str| Clip::text(text, "", 1).unwrap().unwrap().kind();

        assert_eq!(kind(" https://example.com/a?b=c "), ClipKind::Link);
        assert_eq!(kind("see https://example.com"), ClipKind::Text);
        assert_eq!(kind("https://example.com and more"), ClipKind::Text);
        assert_eq!(kind("javascript:alert(1)"), ClipKind::Text);

        let file = |file: &str| Clip::file(file, "", "", 1).unwrap().kind();

        assert_eq!(file("files/a.png"), ClipKind::Picture);
        assert_eq!(file("files/a.pdf"), ClipKind::File);
        assert_eq!(file("files/a"), ClipKind::File);

        assert!(Clip::text(" \n ", "", 1).unwrap().is_none());
        assert!(Clip::text(&"a".repeat(LONGEST + 1), "", 1).is_err());
    }

    #[test]
    fn shelves_of_two_computers_become_one() {
        let base = [clip("a", 1), clip("b", 2), clip("c", 3)];
        // One took `a` off and added `d`; the other took `b` off, added `e` and changed `c`.
        let one = [clip("b", 2), clip("c", 3), clip("d", 5)];
        let mut changed = clip("c", 3);

        changed.from = "https://example.com".to_owned();

        let two = [clip("a", 1), changed.clone(), clip("e", 4)];
        let merged = merge(&base, &one, &two);

        assert_eq!(merged, [changed, clip("e", 4), clip("d", 5)]);
        assert_eq!(merge(&base, &two, &one), merged);
        // Without a common version nothing is lost.
        assert_eq!(merge(&[], &one, &[clip("a", 1)]).len(), 4);
    }
}

// endregion: --- Tests
