//! A Word document (`.docx`) as Markdown: its headings, lists, tables, links and how words
//! look. Pictures, comments, footnotes and page layout are left out.
//!
//! The file is a ZIP archive with XML in it. Only what is needed of both is read here, and
//! nothing in the file is trusted: every place is checked and sizes have limits.

use std::{collections::HashMap, io::Read as _};

/// The largest part that is unpacked.
const MAX_PART: usize = 32 * 1024 * 1024;
/// Letters of Markdown at most.
const MAX_TEXT: usize = 8 * 1024 * 1024;

/// The document as Markdown, or what is wrong with it.
pub fn to_markdown(file: &[u8]) -> Result<String, String> {
    let document = part(file, "word/document.xml")?.ok_or("it is not a Word document")?;
    let links = part(file, "word/_rels/document.xml.rels")?
        .map(|text| read_links(&text))
        .unwrap_or_default();
    let numbered = part(file, "word/numbering.xml")?
        .map(|text| read_numbering(&text))
        .unwrap_or_default();

    read_document(&document, &links, &numbered)
}

// region:    --- ZIP

fn number(file: &[u8], at: usize, bytes: usize) -> Option<usize> {
    let part = file.get(at..at.checked_add(bytes)?)?;

    Some(
        part.iter()
            .rev()
            .fold(0, |sum, byte| (sum << 8) | usize::from(*byte)),
    )
}

/// The file `name` in the archive, as text.
fn part(file: &[u8], name: &str) -> Result<Option<String>, String> {
    let broken = || "it is damaged, or not a Word document".to_owned();
    // The list of the files is at the end, before a remark of at most 64 KB.
    let from = file.len().saturating_sub(22 + 0xffff);
    let end = file[from..]
        .windows(4)
        .rposition(|four| four == b"PK\x05\x06")
        .map(|at| from + at)
        .ok_or_else(broken)?;
    let count = number(file, end + 10, 2).ok_or_else(broken)?;
    let mut at = number(file, end + 16, 4).ok_or_else(broken)?;

    for _ in 0..count {
        let get = |offset: usize, bytes: usize| number(file, at + offset, bytes);
        let entry = (|| {
            if file.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }

            let (name, extra, remark) = (get(28, 2)?, get(30, 2)?, get(32, 2)?);

            Some((
                file.get(at + 46..at + 46 + name)?,
                (get(8, 2)?, get(10, 2)?, get(20, 4)?, get(42, 4)?),
                46 + name + extra + remark,
            ))
        })();
        let (found, (flags, method, packed, start), long) = entry.ok_or_else(broken)?;

        at += long;

        if found != name.as_bytes() {
            continue;
        }

        if flags & 1 != 0 {
            return Err("it is encrypted".to_owned());
        }

        // The entry's own head can have other lengths than the list.
        let data = (|| {
            let skip = 30 + number(file, start + 26, 2)? + number(file, start + 28, 2)?;

            file.get(start + skip..(start + skip).checked_add(packed)?)
        })()
        .ok_or_else(broken)?;
        let mut bytes = Vec::new();
        let read = match method {
            0 => data.take(MAX_PART as u64 + 1).read_to_end(&mut bytes),
            8 => flate2::read::DeflateDecoder::new(data)
                .take(MAX_PART as u64 + 1)
                .read_to_end(&mut bytes),
            _ => return Err(broken()),
        };

        read.map_err(|_| broken())?;

        if bytes.len() > MAX_PART {
            return Err("it is too large".to_owned());
        }

        return String::from_utf8(bytes).map(Some).map_err(|_| broken());
    }

    Ok(None)
}

// endregion: --- ZIP

// region:    --- XML

enum Token<'a> {
    /// Its name without the prefix, and all its attributes.
    Open(&'a str, &'a str),
    Close(&'a str),
    Text(&'a str),
}

fn bare(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The tags and texts of `xml`. `<a/>` is an [`Token::Open`] and a [`Token::Close`].
fn tokens(xml: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = xml;
    let mut close: Option<&str> = None;

    std::iter::from_fn(move || {
        loop {
            if let Some(name) = close.take() {
                return Some(Token::Close(name));
            }

            if rest.is_empty() {
                return None;
            }

            let Some(tag) = rest.strip_prefix('<') else {
                let end = rest.find('<').unwrap_or(rest.len());
                let (text, after) = rest.split_at(end);

                rest = after;
                return Some(Token::Text(text));
            };

            if let Some(comment) = tag.strip_prefix("!--") {
                rest = comment.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }

            let Some((inside, after)) = tag.split_once('>') else {
                rest = "";
                return None;
            };

            rest = after;

            if inside.starts_with(['?', '!']) {
                continue;
            }

            if let Some(name) = inside.strip_prefix('/') {
                return Some(Token::Close(bare(name.trim())));
            }

            let (inside, alone) = match inside.strip_suffix('/') {
                Some(inside) => (inside, true),
                None => (inside, false),
            };
            let (name, attributes) = inside
                .split_once(char::is_whitespace)
                .unwrap_or((inside, ""));

            close = alone.then_some(bare(name));
            return Some(Token::Open(bare(name), attributes));
        }
    })
}

/// The value of the attribute `name`, whatever its prefix.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;

    while let Some((key, after)) = rest.split_once('=') {
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, next) = after[1..].split_once(quote)?;

        if bare(key.trim()) == name {
            return Some(plain(value));
        }

        rest = next;
    }

    None
}

/// `text` with `&amp;` and the like as the letters they stand for.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);

        let letter = after.split_once(';').and_then(|(name, next)| {
            let letter = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = name.strip_prefix('#')?;
                    let code = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };

                    char::from_u32(code)?
                }
            };

            Some((letter, next))
        });

        match letter {
            Some((letter, next)) => {
                out.push(letter);
                rest = next;
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }

    out.push_str(rest);
    out
}

// endregion: --- XML

/// Where the links with an id lead to.
fn read_links(xml: &str) -> HashMap<String, String> {
    tokens(xml)
        .filter_map(|token| match token {
            Token::Open("Relationship", attributes) => {
                let to = attribute(attributes, "Target")?;

                (to.starts_with("http://")
                    || to.starts_with("https://")
                    || to.starts_with("mailto:"))
                .then_some((attribute(attributes, "Id")?, to))
            }
            _ => None,
        })
        .collect()
}

/// Whether the lists with an id have numbers, by how far in the item is.
fn read_numbering(xml: &str) -> HashMap<(String, usize), bool> {
    let mut kinds: HashMap<(String, usize), bool> = HashMap::new();
    let mut lists: Vec<(String, String)> = Vec::new();
    let (mut kind, mut level, mut list) = (String::new(), 0, String::new());

    for token in tokens(xml) {
        let Token::Open(name, attributes) = token else {
            continue;
        };
        let value = |name: &str| attribute(attributes, name).unwrap_or_default();

        match name {
            "abstractNum" => kind = value("abstractNumId"),
            "lvl" => level = value("ilvl").parse().unwrap_or(0),
            "numFmt" => {
                let numbered = !matches!(value("val").as_str(), "bullet" | "none");

                kinds.insert((kind.clone(), level), numbered);
            }
            "num" => list = value("numId"),
            "abstractNumId" => lists.push((list.clone(), value("val"))),
            _ => {}
        }
    }

    let mut all = HashMap::new();

    for (list, kind) in lists {
        for ((of, level), numbered) in &kinds {
            if *of == kind {
                all.insert((list.clone(), *level), *numbered);
            }
        }
    }

    all
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Face {
    bold: bool,
    italic: bool,
    strike: bool,
    under: bool,
    link: Option<String>,
}

#[derive(Default)]
struct Paragraph {
    style: String,
    /// The list it is in, and how far in.
    list: Option<String>,
    level: usize,
    runs: Vec<(Face, String)>,
}

impl Paragraph {
    fn push(&mut self, face: &Face, text: &str) {
        match self.runs.last_mut() {
            Some((last, words)) if last == face => words.push_str(text),
            _ => self.runs.push((face.clone(), text.to_owned())),
        }
    }

    fn heading(&self) -> Option<usize> {
        let style = self.style.to_lowercase().replace([' ', '-'], "");

        match style.as_str() {
            "title" => Some(1),
            "subtitle" => Some(2),
            _ => style
                .strip_prefix("heading")?
                .parse()
                .ok()
                .filter(|level| (1..=9).contains(level))
                .map(|level: usize| level.min(6)),
        }
    }

    /// Its words with Markdown's marks.
    fn words(&self, heading: bool) -> String {
        let mut out = String::new();

        for (face, text) in &self.runs {
            let inside = text.trim();

            if inside.is_empty() {
                out.push_str(text);
                continue;
            }

            // Marks have to touch the words.
            let start = text.len() - text.trim_start().len();
            let mut marks: Vec<(&str, &str)> = Vec::new();

            if face.bold && !heading {
                marks.push(("**", "**"));
            }

            if face.italic {
                marks.push(("*", "*"));
            }

            if face.strike {
                marks.push(("~~", "~~"));
            }

            if face.under && face.link.is_none() {
                marks.push(("<u>", "</u>"));
            }

            out.push_str(&text[..start]);
            out.extend(marks.iter().map(|(open, _)| *open));

            match &face.link {
                Some(to) => out.push_str(&format!("[{inside}]({to})")),
                None => out.push_str(inside),
            }

            out.extend(marks.iter().rev().map(|(_, close)| *close));
            out.push_str(&text[start + inside.len()..]);
        }

        out
    }
}

/// A table being read: its rows, and the paragraphs of the cell.
#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    cell: Vec<String>,
}

impl Table {
    fn text(&self) -> String {
        let wide = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut out = String::new();

        if wide == 0 {
            return out;
        }

        for (index, row) in self.rows.iter().enumerate() {
            out.push('|');

            for column in 0..wide {
                let cell = row.get(column).map_or("", String::as_str);

                out.push_str(&format!(" {} |", cell.replace('|', "\\|")));
            }

            out.push('\n');

            if index == 0 {
                out.push('|');
                out.push_str(&" --- |".repeat(wide));
                out.push('\n');
            }
        }

        out.truncate(out.trim_end().len());
        out
    }
}

fn read_document(
    xml: &str,
    links: &HashMap<String, String>,
    numbered: &HashMap<(String, usize), bool>,
) -> Result<String, String> {
    let mut blocks: Vec<(bool, String)> = Vec::new();
    let mut tables: Vec<Table> = Vec::new();
    let mut paragraph = Paragraph::default();
    let mut face = Face::default();
    let (mut in_text, mut in_run, mut skipped) = (false, false, 0_usize);
    let mut long = 0;

    for token in tokens(xml) {
        // What was deleted while changes were tracked, and pictures with their words twice.
        match token {
            Token::Open("del" | "drawing" | "pict" | "object" | "txbxContent", _) => {
                skipped += 1;
                continue;
            }
            Token::Close("del" | "drawing" | "pict" | "object" | "txbxContent") => {
                skipped = skipped.saturating_sub(1);
                continue;
            }
            _ if skipped > 0 => continue,
            _ => {}
        }

        match token {
            Token::Open(name, attributes) => {
                let value = || attribute(attributes, "val");
                let on = || !matches!(value().as_deref(), Some("0" | "false" | "none" | "off"));

                match name {
                    "p" => paragraph = Paragraph::default(),
                    "pStyle" => paragraph.style = value().unwrap_or_default(),
                    "numId" => paragraph.list = value().filter(|id| id != "0"),
                    "ilvl" => {
                        paragraph.level = value()
                            .and_then(|level| level.parse().ok())
                            .unwrap_or(0)
                            .min(8);
                    }
                    "hyperlink" => {
                        face.link =
                            attribute(attributes, "id").and_then(|id| links.get(&id).cloned());
                    }
                    "r" => {
                        in_run = true;
                        face = Face {
                            link: face.link.take(),
                            ..Face::default()
                        };
                    }
                    "b" if in_run => face.bold = on(),
                    "i" if in_run => face.italic = on(),
                    "strike" if in_run => face.strike = on(),
                    "u" if in_run => face.under = on(),
                    "t" => in_text = true,
                    "tab" if in_run => paragraph.push(&face, " "),
                    "br" | "cr" if in_run => paragraph.push(&face, "\n"),
                    "tbl" => tables.push(Table::default()),
                    "tr" => {
                        if let Some(table) = tables.last_mut() {
                            table.rows.push(Vec::new());
                        }
                    }
                    _ => {}
                }
            }
            Token::Text(text) if in_text => {
                let text = plain(text);

                long += text.len();

                if long > MAX_TEXT {
                    return Err("it is too large".to_owned());
                }

                paragraph.push(&face, &text);
            }
            Token::Text(_) => {}
            Token::Close(name) => match name {
                "t" => in_text = false,
                "r" => in_run = false,
                "hyperlink" => face.link = None,
                "p" => {
                    let done = std::mem::take(&mut paragraph);
                    let heading = done.heading();
                    let words = done.words(heading.is_some());
                    let words = words.trim();

                    if words.is_empty() {
                        continue;
                    }

                    if let Some(table) = tables.last_mut() {
                        table.cell.push(words.replace('\n', " "));
                        continue;
                    }

                    let one_line = || words.replace('\n', " ");
                    let block = match (heading, &done.list) {
                        (Some(level), _) => {
                            (false, format!("{} {}", "#".repeat(level), one_line()))
                        }
                        (None, Some(list)) => {
                            let mark = if numbered
                                .get(&(list.clone(), done.level))
                                .copied()
                                .unwrap_or(false)
                            {
                                "1."
                            } else {
                                "-"
                            };

                            (
                                true,
                                format!("{}{mark} {}", "    ".repeat(done.level), one_line()),
                            )
                        }
                        (None, None) if done.style.to_lowercase().contains("quote") => {
                            (false, format!("> {}", words.replace('\n', "\n> ")))
                        }
                        (None, None) => (false, words.to_owned()),
                    };

                    blocks.push(block);
                }
                "tc" => {
                    if let Some(table) = tables.last_mut() {
                        let cell = std::mem::take(&mut table.cell).join(" ");

                        if let Some(row) = table.rows.last_mut() {
                            row.push(cell);
                        }
                    }
                }
                "tbl" => {
                    if let Some(table) = tables.pop() {
                        // One in a cell of another is only its words there.
                        match tables.last_mut() {
                            Some(around) => around.cell.push(table.rows.concat().join(" ")),
                            None if table.rows.iter().any(|row| !row.is_empty()) => {
                                blocks.push((false, table.text()));
                            }
                            None => {}
                        }
                    }
                }
                _ => {}
            },
        }
    }

    let mut out = String::new();
    let mut before = None;

    for (item, text) in blocks {
        match before {
            None => {}
            Some(true) if item => out.push('\n'),
            Some(_) => out.push_str("\n\n"),
        }

        out.push_str(&text);
        before = Some(item);
    }

    Ok(out)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    /// An archive with these files, packed when `packed`.
    fn zip(files: &[(&str, &str)], packed: bool) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());

        for (name, text) in files {
            let data = if packed {
                let mut coder =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());

                coder.write_all(text.as_bytes()).unwrap();
                coder.finish().unwrap()
            } else {
                text.as_bytes().to_vec()
            };
            let start = out.len() as u32;
            let method: u16 = if packed { 8 } else { 0 };
            let mut head = Vec::new();

            head.extend(20_u16.to_le_bytes());
            head.extend(0_u16.to_le_bytes());
            head.extend(method.to_le_bytes());
            head.extend([0; 8]);
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((text.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend(0_u16.to_le_bytes());
            out.extend(b"PK\x03\x04");
            out.extend(&head);
            out.extend(name.as_bytes());
            out.extend(&data);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&head);
            list.extend([0; 10]);
            list.extend(start.to_le_bytes());
            list.extend(name.as_bytes());
        }

        let start = out.len() as u32;

        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend(0_u16.to_le_bytes());
        out
    }

    const DOCUMENT: &str = r#"<?xml version="1.0"?><w:document><w:body>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Trip &amp; plan</w:t></w:r></w:p>
        <w:p><w:r><w:t xml:space="preserve">Go to </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Pokhara </w:t></w:r><w:r><w:rPr><w:b w:val="0"/><w:i/></w:rPr><w:t>soon</w:t></w:r><w:del><w:r><w:t>never</w:t></w:r></w:del><w:hyperlink r:id="rId4"><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>map</w:t></w:r></w:hyperlink><w:r><w:t>.</w:t></w:r></w:p>
        <w:p/>
        <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>Tent</w:t></w:r></w:p>
        <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>Pegs</w:t></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Item</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>a|b</w:t></w:r></w:p></w:tc></w:tr>
        <w:tr><w:tc><w:p><w:r><w:t>Bus</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>
        </w:body></w:document>"#;
    const LINKS: &str = r#"<Relationships><Relationship Id="rId4" Target="https://example.com/a?b=1&amp;c=2"/><Relationship Id="rId5" Target="javascript:x"/></Relationships>"#;
    const LISTS: &str = r#"<w:numbering><w:abstractNum w:abstractNumId="7"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="3"><w:abstractNumId w:val="7"/></w:num></w:numbering>"#;

    #[test]
    fn a_word_document_becomes_markdown() {
        for packed in [true, false] {
            let file = zip(
                &[
                    ("word/document.xml", DOCUMENT),
                    ("word/_rels/document.xml.rels", LINKS),
                    ("word/numbering.xml", LISTS),
                ],
                packed,
            );

            assert_eq!(
                to_markdown(&file).unwrap(),
                "# Trip & plan\n\nGo to **Pokhara** *soon*[map](https://example.com/a?b=1&c=2).\n\n\
                 1. Tent\n    - Pegs\n\n| Item | a\\|b |\n| --- | --- |\n| Bus |  |"
            );
        }
    }

    #[test]
    fn what_is_not_one_is_told() {
        assert!(to_markdown(b"").is_err());
        assert!(to_markdown(b"PK\x05\x06").is_err());
        assert!(to_markdown(&zip(&[("mimetype", "x")], true)).is_err());

        // Cut short or with a wrong byte anywhere, it is an error or a text: never a crash.
        let file = zip(&[("word/document.xml", DOCUMENT)], true);

        for at in 0..file.len() {
            let mut wrong = file.clone();

            wrong[at] ^= 0xff;
            let _ = to_markdown(&wrong);
            let _ = to_markdown(&file[..at]);
        }
    }
}

// endregion: --- Tests
