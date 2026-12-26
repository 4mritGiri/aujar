//! The demo folders of [`aujar_vault::notes::demo`], put among the notes.

use super::{Notebook, Page};
use crate::support::time::now_secs;
use aujar_vault::notes::{
    Place,
    demo::{NAME, PICTURES, notes},
    files,
};
use gpui::{Context, Window};

impl Notebook {
    /// Put the demo folders in, or bring back what is missing of them, and open them.
    pub(super) fn add_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_leave(window, cx) {
            return;
        }

        let made = self.make_demo();

        if self.report(made) {
            self.put_away();
            self.gallery = true;
            self.go(Page::Folder(NAME.to_owned()), window, cx);
            self.say("The demo is one folder: delete it when you are done");
        }

        cx.notify();
    }

    fn make_demo(&mut self) -> Result<(), String> {
        let text = |error: std::io::Error| error.to_string();

        if self.notes.is_locked_folder(NAME) {
            return Err("The folder Demo is locked. Unlock it first".to_owned());
        }

        let mut new = notes();

        new.retain(|note| {
            !self
                .notes
                .all()
                .iter()
                .any(|old| old.place != Place::Trash && old.title == note.title && old.is_in(NAME))
        });

        for (name, svg) in PICTURES {
            let link = format!("]({name})");
            let users = new.iter().filter(|note| note.text.contains(&link)).count();

            if users == 0 {
                continue;
            }

            // As pictures, which can be turned and drawn on; as they are when that fails.
            let kept = match crate::thumbs::svg_to_png(svg, 2.) {
                Some(png) => files::keep(self.notes.path(), "a.png", &png),
                None => files::keep(self.notes.path(), "a.svg", svg.as_bytes()),
            }
            .map_err(text)?;

            for note in &mut new {
                note.text = note.text.replace(&link, &format!("]({kept})"));
            }
        }

        let now = now_secs();

        // One minute apart, so that they stand in the order written here.
        for (index, note) in new.iter_mut().enumerate() {
            note.created = now.saturating_sub((index as u64) * 60);
            note.updated = note.created;
        }

        self.notes.import(new).map(drop).map_err(text)
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use aujar_vault::notes::blocks::{self, Kind};
    use std::collections::HashSet;

    #[test]
    fn every_picture_and_formula_of_the_demo_can_be_shown() {
        let mut used = HashSet::new();

        for note in notes() {
            for block in blocks::parse(&note.text) {
                if block.kind == Kind::Math {
                    assert!(
                        crate::formula::room(&block.text, true, 20.).is_some(),
                        "{}: {}",
                        note.title,
                        block.text
                    );
                }

                if let Kind::File { path, .. } = &block.kind {
                    assert!(PICTURES.iter().any(|(name, _)| name == path), "{path}");
                    used.insert(path.clone());
                }

                for (at, _) in block.text.match_indices('$') {
                    if let Some(length) = crate::formula::inline(&block.text[at..]) {
                        let inner = &block.text[at + 1..at + length - 1];

                        if !inner.contains(' ') || inner.contains('\\') {
                            assert!(
                                crate::formula::room(inner, false, 15.).is_some(),
                                "{}: {inner}",
                                note.title
                            );
                        }
                    }
                }
            }
        }

        assert_eq!(used.len(), PICTURES.len());

        for (name, svg) in PICTURES {
            assert!(crate::thumbs::svg_to_png(svg, 1.).is_some(), "{name}");
        }
    }
}

// endregion: --- Tests
