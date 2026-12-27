//! Notes to begin with, for what people use Aujar for: `assets/kits` has a file for each. They are offered
//! beside the user's own in the folder Templates, and are no notes until one is taken.

use super::{Note, demo};

/// What someone does, and what helps with that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kit {
    /// In settings files: it does not change.
    pub id: &'static str,
    pub name: &'static str,
    text: &'static str,
}

macro_rules! kit {
    ($id:literal, $name:literal) => {
        Kit {
            id: $id,
            name: $name,
            text: include_str!(concat!("../../assets/kits/", $id, ".md")),
        }
    };
}

pub const KITS: [Kit; 7] = [
    kit!("students", "Student"),
    kit!("teachers", "Teacher"),
    kit!("business", "Business"),
    kit!("stories", "Story writer"),
    kit!("scripts", "Script writer"),
    kit!("anime", "Anime & manga"),
    kit!("everyday", "Everyday notes"),
];

impl Kit {
    /// Its notes; `{{date}}` in them is still to be a day.
    pub fn notes(&self) -> Vec<Note> {
        demo::pages(self.text)
    }
}

/// Those with these ids, in the order of [`KITS`]; that for every day when there are none.
pub fn chosen(ids: &[String]) -> Vec<Kit> {
    let found: Vec<Kit> = KITS
        .into_iter()
        .filter(|kit| ids.iter().any(|id| id == kit.id))
        .collect();

    if found.is_empty() {
        KITS.into_iter()
            .filter(|kit| kit.id == "everyday")
            .collect()
    } else {
        found
    }
}

/// What a template is called in a menu: without the day it will have.
pub fn name_of(title: &str) -> String {
    title
        .replace("{{date}}", "")
        .trim()
        .trim_end_matches(" for")
        .to_owned()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::blocks;
    use std::collections::HashSet;

    #[test]
    fn every_kit_has_notes_that_are_read() {
        let mut names = HashSet::new();

        for kit in KITS {
            let notes = kit.notes();
            let written = kit
                .text
                .lines()
                .filter(|line| line.starts_with("=== "))
                .count();

            assert_eq!(notes.len(), written, "{}", kit.id);
            assert!(notes.len() > 3, "{}", kit.id);

            for note in notes {
                assert!(note.kind.check(&note.text).is_ok(), "{}", note.title);
                assert!(note.folder.is_empty());
                assert!(names.insert(name_of(&note.title)), "{} twice", note.title);

                // It is kept as it is written here.
                if note.kind == crate::notes::NoteKind::Document {
                    let once = blocks::write(&blocks::parse(&note.text));

                    assert_eq!(blocks::write(&blocks::parse(&once)), once, "{}", note.title);
                }
            }
        }
    }

    #[test]
    fn without_a_choice_there_are_those_for_every_day() {
        let ids = |list: &[&str]| -> Vec<&str> {
            let list: Vec<String> = list.iter().map(|id| (*id).to_owned()).collect();

            chosen(&list).iter().map(|kit| kit.id).collect()
        };

        assert_eq!(ids(&[]), ["everyday"]);
        assert_eq!(ids(&["scripts", "students", "?"]), ["students", "scripts"]);
        assert_eq!(name_of("Plan for {{date}}"), "Plan");
        assert_eq!(name_of("Meeting {{date}}"), "Meeting");
    }
}

// endregion: --- Tests
