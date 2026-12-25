//! The guide of this version, as documents in a folder of their own: `assets/guide`.

use super::{Notebook, Page};
use crate::support::time::now_secs;
use aujar_vault::notes::{Note, NoteKind, library};
use gpui::{Context, Window};

const NAME: &str = "Getting Started";

macro_rules! pages {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../assets/guide/", $name, ".md")))),*]
    };
}

const PAGES: [(&str, &str); 5] = pages![
    "Start Here",
    "Writing",
    "Tables and Sums",
    "Boards and Databases",
    "Passwords and Sync",
];

fn page(name: &str, text: &str) -> Note {
    Note {
        kind: NoteKind::Document,
        ..library::parse(name, text)
    }
}

/// `name`, or with a number behind it when a folder has it already.
fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }

    (2..)
        .map(|number| format!("{name} {number}"))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

impl Notebook {
    /// Put the guide into a new folder, and open its first page.
    pub(super) fn add_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_leave(window, cx) {
            return;
        }

        let folders = self.notes.folders();
        let folder = free(NAME, |name| {
            folders
                .iter()
                .any(|folder| folder.eq_ignore_ascii_case(name))
        });
        let now = now_secs();
        let mut first = None;
        let mut kept = Ok(());

        // The first page is the newest, so that it stands first.
        for (index, (name, text)) in PAGES.iter().enumerate().rev() {
            let note = Note {
                folder: folder.clone(),
                ..page(name, text)
            };

            kept = kept.and_then(|()| {
                self.notes
                    .add(note, now.saturating_sub(index as u64 * 60))
                    .map(|id| first = Some(id))
            });
        }

        if self.report(kept.map_err(|error| error.to_string())) {
            self.put_away();
            self.go(Page::Folder(folder), window, cx);

            if let Some(id) = first {
                self.open_note(&id, window, cx);
            }
        }

        cx.notify();
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_link_to_each_other() {
        let mut links = 0;

        for (name, text) in PAGES {
            let note = page(name, text);

            assert_eq!(note.title, name);
            assert!(!note.text.is_empty());

            for link in note.text.split("[[").skip(1) {
                let to = link.split("]]").next().unwrap_or_default();

                assert!(PAGES.iter().any(|(name, _)| *name == to), "{name}: {to}");
                links += 1;
            }
        }

        assert!(links >= PAGES.len());
    }

    #[test]
    fn a_folder_that_is_there_is_left_alone() {
        assert_eq!(free("A", |_| false), "A");
        assert_eq!(free("A", |name| ["A", "A 2"].contains(&name)), "A 3");
    }
}

// endregion: --- Tests
