//! Folders to look around in: `assets/demo` has a file for each, with notes of every kind. They
//! go under one folder, so that deleting that takes all of them away again.

use super::{Notebook, Page};
use crate::support::time::now_secs;
use aujar_vault::notes::{
    Color, Note, NoteKind, Place,
    board::{Board, Element},
    database::Database,
    files,
};
use gpui::{Context, Window};
use std::collections::HashMap;

/// The folder around them.
const NAME: &str = "Demo";

macro_rules! demo {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../assets/demo/", $name)))),*]
    };
}

/// What `Index` has is directly in the folder.
const FOLDERS: [(&str, &str); 16] = demo![
    "Index.md",
    "Blue.md",
    "Signals & Clocks.md",
    "Old Medicine.md",
    "Manuscripts & Murals.md",
    "Maps & Cities.md",
    "Seeing.md",
    "Natural History.md",
    "Journal.md",
    "Collecting & Printing.md",
    "Field Notes.md",
    "Heart.md",
    "Immunity & Smallpox.md",
    "Kidney & Blood.md",
    "Surgery & Theatres.md",
    "Thesis \u{2014} Seeing Inside.md",
];
const PICTURES: [(&str, &str); 6] = demo![
    "giornate.svg",
    "immune.svg",
    "lens.svg",
    "pressure.svg",
    "pump.svg",
    "scattering.svg",
];

/// `words` in lines of at most `most` letters, where they can be broken.
fn wrapped(words: &str, most: usize) -> String {
    let mut lines: Vec<String> = Vec::new();

    for word in words.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + word.chars().count() < most => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }

    lines.join("\n")
}

/// Where a box is: left, top, width and height.
type Area = (f64, f64, f64, f64);

/// A board from lines: `box a 0 0 200 80 #ffc9c9 | words` and `arrow a b`.
fn board(text: &str) -> Board {
    let mut board = Board::default();
    let mut boxes: HashMap<&str, (String, Area)> = HashMap::new();

    for line in text.lines() {
        let (shape, words) = line.split_once(" | ").unwrap_or((line, ""));
        let parts: Vec<&str> = shape.split_whitespace().collect();

        match parts.as_slice() {
            ["box", name, x, y, wide, high, color] => {
                let number = |text: &str| text.parse::<f64>().unwrap_or(0.);
                let place = (number(x), number(y), number(wide), number(high));
                let id = board.add(Element {
                    kind: "rectangle".to_owned(),
                    x: place.0,
                    y: place.1,
                    width: place.2,
                    height: place.3,
                    background_color: (*color).to_owned(),
                    roundness: Some(serde_json::json!({ "type": 3 })),
                    ..Element::default()
                });

                let words = wrapped(words, 22);
                let tall = words.lines().count() as f64 * 20.;

                board.add(Element {
                    kind: "text".to_owned(),
                    x: place.0 + 10.,
                    y: place.1 + (place.3 - tall) / 2.,
                    width: place.2 - 20.,
                    height: tall,
                    text: words,
                    font_size: 16.,
                    container_id: Some(id.clone()),
                    ..Element::default()
                });
                boxes.insert(name, (id, place));
            }
            ["arrow", from, to] => {
                let (Some((from, a)), Some((to, b))) = (boxes.get(from), boxes.get(to)) else {
                    continue;
                };
                let middle =
                    |(x, y, wide, high): (f64, f64, f64, f64)| (x + wide / 2., y + high / 2.);
                let (start, end) = (middle(*a), middle(*b));
                let tied = |id: &String| {
                    Some(aujar_vault::notes::board::Binding {
                        element_id: id.clone(),
                        ..Default::default()
                    })
                };
                let mut arrow = Element {
                    kind: "arrow".to_owned(),
                    end_arrowhead: Some("arrow".to_owned()),
                    start_binding: tied(from),
                    end_binding: tied(to),
                    ..Element::default()
                };

                arrow.set_path(&[start, end]);
                board.add(arrow);
            }
            _ => {}
        }
    }

    // The arrows end at the edges, not in the middles.
    board.tie();
    board
}

fn color(words: &str) -> Color {
    match words {
        _ if words.contains("blue") => Color::Blue,
        _ if words.contains("yellow") => Color::Yellow,
        _ if words.contains("green") => Color::Green,
        _ if words.contains("pink") => Color::Pink,
        _ => Color::Default,
    }
}

/// The notes in one of the files: each starts with `=== kind | Title | pinned blue`.
fn read(name: &str, text: &str) -> Vec<Note> {
    let name = name.trim_end_matches(".md");
    let folder = match name {
        "Index" => NAME.to_owned(),
        name => format!("{NAME}/{name}"),
    };

    format!("\n{}", text.replace("\r\n", "\n"))
        .split("\n=== ")
        .skip(1)
        .filter_map(|part| {
            let (head, body) = part.split_once('\n')?;
            let mut head = head.split('|').map(str::trim);
            let (kind, title) = (head.next()?, head.next()?);
            let marks = head.next().unwrap_or_default();
            let body = body.trim();
            let (kind, text) = match kind {
                "page" => (NoteKind::Document, body.to_owned()),
                "note" => (NoteKind::Markdown, body.to_owned()),
                "table" => (NoteKind::Database, Database::from_csv(body)?.to_text()),
                "board" => (NoteKind::Board, board(body).to_text()),
                _ => return None,
            };

            Some(Note {
                kind,
                title: title.to_owned(),
                text,
                folder: folder.clone(),
                color: color(marks),
                pinned: marks.contains("pinned"),
                ..Note::default()
            })
        })
        .collect()
}

fn notes() -> Vec<Note> {
    FOLDERS
        .into_iter()
        .flat_map(|(name, text)| read(name, text))
        .collect()
}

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
    fn every_demo_folder_has_notes_that_are_read() {
        let notes = notes();
        let written: usize = FOLDERS
            .iter()
            .map(|(_, text)| text.lines().filter(|line| line.starts_with("=== ")).count())
            .sum();
        let titles: HashSet<&str> = notes.iter().map(|note| note.title.as_str()).collect();

        assert_eq!(notes.len(), written);
        assert_eq!(titles.len(), written, "a title is there twice");

        for (name, text) in FOLDERS {
            assert!(read(name, text).len() >= 2, "{name}");
        }

        for note in &notes {
            assert!(note.kind.check(&note.text).is_ok(), "{}", note.title);

            for link in note.links() {
                assert!(titles.contains(link.as_str()), "{} -> {link}", note.title);
            }
        }
    }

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

    #[test]
    fn the_board_has_its_boxes_and_arrows() {
        let made =
            board("box a 0 0 100 50 #ffffff | One\nbox b 300 0 100 50 #ffffff | Two\narrow a b");
        let arrow = made
            .elements
            .iter()
            .find(|element| element.is_line())
            .unwrap();
        let path = arrow.path();

        assert_eq!(made.words().matches("One").count(), 1);
        assert!(path[0].0 >= 100. && path[path.len() - 1].0 <= 300.);
    }
}

// endregion: --- Tests
