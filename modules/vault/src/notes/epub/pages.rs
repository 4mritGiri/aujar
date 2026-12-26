//! A chapter as the blocks of a note: the computer shows it as it shows notes, and can keep it as
//! one.

use super::{Book, INSIDE, is_web};
use crate::notes::{
    blocks::{Block, Kind},
    docx::{Face, Paragraph},
    packed::{Token, attribute, plain, tokens},
};

/// Deeper lists are drawn as deep as this.
const DEEPEST: u8 = 8;

/// A block of a chapter, and the places in it that links lead to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub block: Block,
    pub places: Vec<String>,
}

impl Book {
    /// The chapter `at` as blocks. Its pictures are called as [`Book::picture`] takes them, links
    /// inside the book start with [`INSIDE`].
    pub fn parts(&self, at: usize) -> Result<Vec<Part>, String> {
        Ok(parts_of(&self.chapter(at)?))
    }
}

struct List {
    /// The number of the next item, in one with numbers.
    next: Option<u32>,
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    /// Tables in its cells: only their words count.
    inner: usize,
    pictures: Vec<String>,
}

#[derive(Default)]
struct Reading {
    parts: Vec<Part>,
    words: Paragraph,
    face: Face,
    places: Vec<String>,
    lists: Vec<List>,
    /// The next words are the first of an item, not more of it.
    item: bool,
    quotes: usize,
    heading: Option<u8>,
    /// Text whose spaces and lines count.
    code: Option<String>,
    table: Option<Table>,
    /// The words of a picture are read.
    caption: bool,
    /// The last letter was a space, or there is none yet.
    spaced: bool,
}

/// `html` is what [`Book::chapter`] gives.
fn parts_of(html: &str) -> Vec<Part> {
    let mut reading = Reading {
        spaced: true,
        ..Reading::default()
    };

    for token in tokens(html) {
        match token {
            Token::Text(text) => reading.text(&plain(text)),
            Token::Open(name, about) => reading.open(name, about),
            Token::Close(name) => reading.close(name),
        }
    }

    reading.end();
    reading.parts
}

/// `text` where a `)` ends the address.
fn address(text: &str) -> String {
    text.replace('(', "%28")
        .replace(')', "%29")
        .replace(' ', "%20")
}

impl Reading {
    fn text(&mut self, text: &str) {
        if let Some(code) = &mut self.code {
            code.push_str(text);
            return;
        }

        let mut out = String::with_capacity(text.len());

        for letter in text.chars() {
            // One that does not break the line stays.
            if letter.is_whitespace() && letter != '\u{a0}' {
                if !self.spaced {
                    out.push(' ');
                }

                self.spaced = true;
            } else if letter != '\u{ad}' {
                out.push(letter);
                self.spaced = false;
            }
        }

        if !out.is_empty() {
            self.words.push(&self.face, &out);
        }
    }

    fn put(&mut self, block: Block) {
        self.parts.push(Part {
            block,
            places: std::mem::take(&mut self.places),
        });
    }

    /// What was read until here is a block.
    fn end(&mut self) {
        let words = std::mem::take(&mut self.words);
        let words = words.words(self.heading.is_some());
        let words = words.trim();

        self.spaced = true;

        if words.is_empty() {
            return;
        }

        if let Some(cell) = self
            .table
            .as_mut()
            .and_then(|table| table.rows.last_mut())
            .and_then(|row| row.last_mut())
        {
            if !cell.is_empty() {
                cell.push(' ');
            }

            cell.push_str(&words.replace('\n', " "));
            return;
        }

        if self.caption
            && let Some(Part { block, .. }) = self.parts.last_mut()
            && matches!(block.kind, Kind::File { .. })
            && block.text.is_empty()
        {
            block.text = words.replace('\n', " ");
            return;
        }

        let deep = u8::try_from(self.lists.len()).unwrap_or(DEEPEST);
        let mut block = Block::new(Kind::Text, words);

        if let Some(level) = self.heading {
            block = Block::new(Kind::Heading(level), words.replace('\n', " "));
        } else if let Some(list) = self.lists.last_mut() {
            if std::mem::take(&mut self.item) {
                block.kind = match &mut list.next {
                    Some(next) => {
                        *next += 1;
                        Kind::Number(*next - 1)
                    }
                    None => Kind::Bullet,
                };
                block.indent = (deep - 1).min(DEEPEST);
            } else {
                block.indent = deep.min(DEEPEST);
            }
        } else if self.quotes > 0 {
            block.kind = Kind::Quote;
        }

        self.put(block);
    }

    fn open(&mut self, name: &str, about: &str) {
        let place = attribute(about, "data-id");

        match name {
            "em" | "i" => self.face.italic = true,
            "strong" | "b" => self.face.bold = true,
            "u" => self.face.under = true,
            "s" | "del" => self.face.strike = true,
            "code" if self.code.is_none() => self.face.code = true,
            "a" => {
                self.face.link = match attribute(about, "data-chapter") {
                    Some(chapter) => {
                        let place = attribute(about, "data-place").unwrap_or_default();

                        Some(address(&format!("{INSIDE}{chapter}#{place}")))
                    }
                    None => attribute(about, "href")
                        .filter(|link| is_web(link))
                        .map(|link| address(&link)),
                };
            }
            "br" => {
                self.words.push(&self.face, "\n");
                self.spaced = true;
            }
            "code" | "sub" | "sup" | "small" | "mark" => {}
            _ => {
                self.end();
                self.open_block(name, about);
            }
        }

        // After the block before it was ended.
        self.places.extend(place);
    }

    fn open_block(&mut self, name: &str, about: &str) {
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.heading = name[1..].parse().ok();
            }
            "ul" => self.lists.push(List { next: None }),
            "ol" => self.lists.push(List { next: Some(1) }),
            "li" => {
                // One without a list around it.
                if self.lists.is_empty() {
                    self.lists.push(List { next: None });
                }

                self.item = true;
            }
            "dt" => self.face.bold = true,
            "blockquote" | "dd" => self.quotes += 1,
            "pre" => self.code = Some(String::new()),
            "figcaption" | "caption" => self.caption = true,
            "hr" => self.put(Block::new(Kind::Rule, "")),
            "table" => match &mut self.table {
                Some(table) => table.inner += 1,
                None => self.table = Some(Table::default()),
            },
            "tr" => {
                if let Some(table) = self.table.as_mut().filter(|table| table.inner == 0) {
                    table.rows.push(Vec::new());
                }
            }
            "td" | "th" => {
                if let Some(row) = self
                    .table
                    .as_mut()
                    .filter(|table| table.inner == 0)
                    .and_then(|table| table.rows.last_mut())
                {
                    row.push(String::new());
                }
            }
            "img" => {
                if let Some(path) = attribute(about, "data-in-book") {
                    match &mut self.table {
                        Some(table) => table.pictures.push(path),
                        None => self.picture(path),
                    }
                }
            }
            _ => {}
        }
    }

    fn picture(&mut self, path: String) {
        self.put(Block::new(
            Kind::File {
                picture: true,
                path,
            },
            "",
        ));
    }

    fn close(&mut self, name: &str) {
        match name {
            "em" | "i" => self.face.italic = false,
            "strong" | "b" => self.face.bold = false,
            "u" => self.face.under = false,
            "s" | "del" => self.face.strike = false,
            "code" => self.face.code = false,
            "a" => self.face.link = None,
            "br" | "img" | "hr" | "sub" | "sup" | "small" | "mark" => {}
            _ => {
                if name == "pre"
                    && let Some(code) = self.code.take()
                    && !code.trim().is_empty()
                {
                    self.put(Block::new(
                        Kind::Code(String::new()),
                        code.trim_matches('\n').trim_end(),
                    ));
                }

                self.end();

                match name {
                    "ul" | "ol" => {
                        self.lists.pop();
                        self.item = false;
                    }
                    "li" => self.item = false,
                    "dt" => self.face.bold = false,
                    "blockquote" | "dd" => self.quotes = self.quotes.saturating_sub(1),
                    "figcaption" | "caption" => self.caption = false,
                    "table" => self.end_table(),
                    _ if name.starts_with('h') => self.heading = None,
                    _ => {}
                }
            }
        }
    }

    fn end_table(&mut self) {
        if let Some(table) = self.table.as_mut().filter(|table| table.inner > 0) {
            table.inner -= 1;
            return;
        }

        let Some(mut table) = self.table.take() else {
            return;
        };

        table.rows.retain(|row| !row.iter().all(String::is_empty));

        let wide = table.rows.iter().map(Vec::len).max().unwrap_or(0);

        if wide == 1 {
            // Only there for its looks.
            for words in table.rows.drain(..).flatten() {
                self.put(Block::new(Kind::Text, words));
            }
        } else if wide > 1 {
            for row in &mut table.rows {
                row.resize(wide, String::new());
            }

            self.put(Block {
                kind: Kind::Table,
                rows: table.rows,
                ..Block::default()
            });
        }

        for path in table.pictures {
            self.picture(path);
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::blocks;

    fn text(html: &str) -> String {
        let parts: Vec<Block> = parts_of(html).into_iter().map(|part| part.block).collect();

        blocks::write(&parts)
    }

    #[test]
    fn words_become_blocks() {
        assert_eq!(
            text("<h2>One\n  &amp; two</h2><p>A <b>big</b>\n <i>word</i>.<br>Next</p>loose"),
            "## One & two\n\nA **big** *word*.\nNext\n\nloose"
        );
        assert_eq!(
            text("<div><div><p>a</p></div>b</div><blockquote><p>c</p></blockquote><hr>"),
            "a\n\nb\n\n> c\n\n---"
        );
        assert_eq!(
            text("<pre><code>if a &lt; b {\n    x\n}\n</code></pre>"),
            "```\nif a < b {\n    x\n}\n```"
        );
    }

    #[test]
    fn lists_keep_how_deep_they_are() {
        let parts = parts_of(
            "<ol><li>a<ul><li><p>b</p><p>more</p></li></ul></li><li>c</li></ol><p>after</p>",
        );
        let kinds: Vec<(Kind, u8, &str)> = parts
            .iter()
            .map(|part| {
                (
                    part.block.kind.clone(),
                    part.block.indent,
                    part.block.text.as_str(),
                )
            })
            .collect();

        assert_eq!(
            kinds,
            [
                (Kind::Number(1), 0, "a"),
                (Kind::Bullet, 1, "b"),
                (Kind::Text, 2, "more"),
                (Kind::Number(2), 0, "c"),
                (Kind::Text, 0, "after"),
            ]
        );
    }

    #[test]
    fn tables_have_rows_of_one_length() {
        let parts = parts_of(
            "<table><tr><th>a</th><th>b</th></tr><tr><td><p>1</p><p>2</p></td></tr></table>",
        );

        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].block.rows, [["a", "b"], ["1 2", ""]]);
        assert_eq!(text("<table><tr><td>alone</td></tr></table>"), "alone");
    }

    #[test]
    fn links_and_places_are_found_again() {
        let parts = parts_of(
            "<p>See <a href=\"#\" data-chapter=\"2\" data-place=\"n(1)\">there</a></p>\
             <p data-id=\"x\"><a data-id=\"y\">Here</a></p>\
             <figure><img data-in-book=\"pic/a.png\" alt=\"\"><figcaption>A cat</figcaption></figure>",
        );

        assert_eq!(parts[0].block.text, "See [there](book:2#n%281%29)");
        assert_eq!(parts[1].places, ["x", "y"]);
        assert_eq!(parts[2].block.text, "A cat");
        assert!(matches!(&parts[2].block.kind, Kind::File { path, .. } if path == "pic/a.png"));
    }
}

// endregion: --- Tests
