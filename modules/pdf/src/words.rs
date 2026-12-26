//! The words of a page that was read: two readings of it, one for Latin letters and one for
//! Devanagari, become one, and that becomes a text one can change, with its headings, lists
//! and tables.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// A page that is less sure than this has no words: it is a picture, and what was read are its lines.
const LEAST: f32 = 0.5;
/// A gap this wide, in letter sizes, is between two cells and not between two words.
const CELL: f32 = 1.6;
/// Larger than the rest by this much: a heading, and the title.
const HEADING: f32 = 1.2;
const TITLE: f32 = 1.55;
/// A row of cells is read well when it is as sure as that, and a table has so many of its cells.
const CELLS_SURE: f32 = 0.72;
const CELLS_THERE: f32 = 0.6;
/// What the reading makes of the dot before a list item.
const DOTS: &str = "\u{2022}\u{25cf}\u{25aa}\u{25e6}\u{b7}*-\u{2013}\u{2014}\u{a2}\u{ae}\u{a9}\u{b0}\u{ab}\u{bb}+\u{2666}\u{bf}\u{a4}";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    /// From 0 to 1.
    pub sure: f32,
    /// Left, top, right, bottom, in dots.
    pub at: [f32; 4],
    /// It is the first of its line.
    #[serde(default)]
    pub start: bool,
}

impl Word {
    fn wide(&self) -> f32 {
        self.at[2] - self.at[0]
    }

    fn high(&self) -> f32 {
        self.at[3] - self.at[1]
    }

    fn is_at(&self, other: &Self) -> bool {
        let shared =
            |low: usize| self.at[low + 2].min(other.at[low + 2]) - self.at[low].max(other.at[low]);

        shared(0) > 0.3 * self.wide().min(other.wide())
            && shared(1) > 0.5 * self.high().min(other.high())
    }
}

/// Letters, not only digits and strokes.
fn is_devanagari(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{900}'..='\u{963}' | '\u{970}'..='\u{97f}'))
}

fn is_latin(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_alphabetic() && !is_devanagari(&c.to_string()))
}

fn sureness<'a>(words: impl Iterator<Item = &'a Word>) -> f32 {
    let (sum, all) = words.fold((0.0, 0.0), |(sum, all), word| {
        let long = word.text.chars().count() as f32;

        (sum + word.sure * long, all + long)
    });

    if all > 0.0 { sum / all } else { 0.0 }
}

// ---- One reading of two ------------------------------------------------------------------------

/// Words of both that are at one place.
struct Spot {
    latin: Vec<Word>,
    devanagari: Vec<Word>,
    start: bool,
}

impl Spot {
    /// Which of them is right, when that can be seen from the words alone.
    fn is_devanagari(&self) -> Option<bool> {
        if self.devanagari.is_empty() || self.latin.is_empty() {
            return Some(self.latin.is_empty());
        }

        let ours = sureness(self.devanagari.iter());
        let theirs = sureness(self.latin.iter());
        let any = |words: &[Word], is: fn(&str) -> bool| words.iter().any(|word| is(&word.text));

        if any(&self.devanagari, is_devanagari) {
            Some(ours > theirs + 0.03)
        } else if any(&self.latin, is_latin) && theirs > 0.5 {
            Some(false)
        } else {
            None
        }
    }
}

/// Strokes of a formula look like some letter of Devanagari too. A page that has such words has one
/// that is long and sure.
fn has_devanagari(words: &[Word]) -> bool {
    words.iter().any(|word| {
        word.sure >= 0.8
            && word
                .text
                .chars()
                .filter(|c| is_devanagari(&c.to_string()))
                .count()
                > 2
    })
}

/// Put both readings together, word by word. Either may be empty.
pub fn merge(mut latin: Vec<Word>, mut devanagari: Vec<Word>) -> Vec<Word> {
    // A picture or a line on the page is a word without letters.
    for words in [&mut latin, &mut devanagari] {
        words.retain(|word| !word.text.trim().is_empty());
    }

    if !has_devanagari(&devanagari) {
        return latin;
    }

    if latin.is_empty() {
        return devanagari;
    }

    // The surer one knows better where the lines are.
    let turned = sureness(devanagari.iter()) > sureness(latin.iter());
    let (base, other) = if turned {
        (devanagari, latin)
    } else {
        (latin, devanagari)
    };
    let mut spots: Vec<(Vec<Word>, Vec<Word>, bool)> = Vec::new();
    let mut left: Vec<Option<Word>> = other.into_iter().map(Some).collect();

    for word in base {
        // The one before reaches over this too.
        let joins = !word.start
            && spots
                .last()
                .is_some_and(|(_, others, _)| others.iter().any(|other| other.is_at(&word)));
        let mine: Vec<Word> = left
            .iter_mut()
            .filter_map(|other| other.take_if(|other| other.is_at(&word)))
            .collect();

        match spots.last_mut().filter(|_| joins) {
            Some((bases, others, _)) => {
                bases.push(word);
                others.extend(mine);
            }
            None => {
                let start = word.start;

                spots.push((vec![word], mine, start));
            }
        }
    }

    let spots: Vec<Spot> = spots
        .into_iter()
        .map(|(base, other, start)| {
            let (latin, devanagari) = if turned { (other, base) } else { (base, other) };

            Spot {
                latin,
                devanagari,
                start,
            }
        })
        .collect();
    let known: Vec<Option<bool>> = spots.iter().map(Spot::is_devanagari).collect();
    let line_of: Vec<usize> = spots
        .iter()
        .scan(0, |line, spot| {
            *line += usize::from(spot.start);
            Some(*line)
        })
        .collect();
    let mut out = Vec::new();

    for (at, spot) in spots.into_iter().enumerate() {
        let beside = |to: usize| {
            (line_of.get(to) == Some(&line_of[at]))
                .then(|| known[to])
                .flatten()
        };
        // A short word among Devanagari is that too, when both are nearly as sure.
        let mut near = [
            (0..at).rev().find_map(&beside),
            (at + 1..known.len()).find_map(&beside),
        ]
        .into_iter()
        .flatten()
        .peekable();
        let is_among = near.peek().is_some()
            && near.all(|is_devanagari| is_devanagari)
            && spot.latin.iter().all(|word| word.text.chars().count() < 4)
            && spot.devanagari.iter().any(|word| is_devanagari(&word.text))
            && sureness(spot.devanagari.iter()) > sureness(spot.latin.iter()) - 0.3;
        // Digits are as the words beside them.
        let is_devanagari = is_among
            || known[at].unwrap_or_else(|| {
                (1..known.len())
                    .find_map(|by| {
                        at.checked_sub(by)
                            .and_then(beside)
                            .or_else(|| beside(at + by))
                    })
                    .unwrap_or(false)
            });
        let words = if is_devanagari {
            spot.devanagari
        } else {
            spot.latin
        };

        for (index, mut word) in words.into_iter().enumerate() {
            word.start = spot.start && index == 0;
            out.push(word);
        }
    }

    out
}

// ---- A text of it ------------------------------------------------------------------------------

/// Words side by side: a line, or a cell of one.
#[derive(Debug, Clone)]
struct Piece {
    words: Vec<Word>,
    at: [f32; 4],
    /// How large its letters are.
    size: f32,
    line: usize,
}

impl Piece {
    fn new(words: Vec<Word>, line: usize) -> Self {
        let at = words.iter().fold(
            [f32::MAX, f32::MAX, 0.0, 0.0],
            |[left, top, right, bottom], Word { at, .. }| {
                [
                    left.min(at[0]),
                    top.min(at[1]),
                    right.max(at[2]),
                    bottom.max(at[3]),
                ]
            },
        );
        let sizes = words.iter().filter_map(size_of).collect();

        Self {
            size: median(sizes).unwrap_or((at[3] - at[1]).max(1.0)),
            words,
            at,
            line,
        }
    }

    fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|word| word.text.as_str()).collect();

        words.join(" ")
    }

    fn middle(&self) -> f32 {
        f32::midpoint(self.at[1], self.at[3])
    }

    /// How many letters and digits its longest word has.
    fn longest(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.text.chars().filter(|c| c.is_alphanumeric()).count())
            .max()
            .unwrap_or_default()
    }

    /// What is left of a formula or of a drawing: strokes, and letters that are not sure.
    fn is_scrap(&self) -> bool {
        let long = self.longest();

        long < 4 && sureness(self.words.iter()) < 0.65
            || long < 2
                && self
                    .words
                    .iter()
                    .any(|word| word.text.chars().any(|c| !c.is_alphanumeric()))
            || long == 0
    }
}

fn median(mut numbers: Vec<f32>) -> Option<f32> {
    numbers.sort_unstable_by(f32::total_cmp);
    numbers.get(numbers.len().saturating_sub(1) / 2).copied()
}

/// How large the letters are, from how high the word is and what letters it has.
fn size_of(word: &Word) -> Option<f32> {
    let has = |letters: &str| word.text.chars().any(|c| letters.contains(c));

    if word.text.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return None;
    }

    let part = if is_devanagari(&word.text) {
        let over = has(
            "\u{93f}\u{940}\u{947}\u{948}\u{94b}\u{94c}\u{901}\u{902}\u{907}\u{908}\u{910}\u{913}\u{914}",
        )
            // An r that is written over the next letter.
            || word.text.contains("\u{930}\u{94d}");
        let under = has("\u{941}\u{942}\u{943}");

        0.64 + if over { 0.23 } else { 0.0 } + if under { 0.2 } else { 0.0 }
    } else {
        let over = word
            .text
            .chars()
            .any(|c| c.is_uppercase() || c.is_numeric() || "bdfhijklt".contains(c));
        let under = has("gjpqy,;()Q");

        0.53 + if over { 0.21 } else { 0.0 } + if under { 0.21 } else { 0.0 }
    };

    Some(word.high() / part)
}

fn pieces_of(words: &[Word]) -> Vec<Piece> {
    let mut lines: Vec<Vec<Word>> = Vec::new();

    for word in words {
        match lines.last_mut().filter(|_| !word.start) {
            Some(line) => line.push(word.clone()),
            None => lines.push(vec![word.clone()]),
        }
    }

    let mut out = Vec::new();

    for (line, words) in lines.into_iter().enumerate() {
        let size = Piece::new(words.clone(), line).size;
        let mut part: Vec<Word> = Vec::new();

        for word in words {
            if part
                .last()
                .is_some_and(|last| word.at[0] - last.at[2] > CELL * size)
            {
                out.push(Piece::new(std::mem::take(&mut part), line));
            }

            part.push(word);
        }

        out.push(Piece::new(part, line));
    }

    joined(out)
}

/// The reading sometimes takes the two halves of a line for two columns.
fn joined(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();

    for piece in pieces {
        let before = out.iter().position(|left| {
            let gap = (piece.at[0] - left.at[2]) / left.size;

            (left.middle() - piece.middle()).abs() < 0.4 * left.size && (-0.2..0.9).contains(&gap)
        });

        match before {
            Some(at) => {
                let mut words = std::mem::take(&mut out[at].words);

                words.extend(piece.words);
                out[at] = Piece::new(words, out[at].line);
            }
            None => out.push(piece),
        }
    }

    out
}

/// Rows of cells that stand under each other. Each has the places of its pieces.
struct Table {
    rows: Vec<Vec<usize>>,
    /// Left and right of each column.
    columns: Vec<(f32, f32)>,
}

fn columns_of(rows: &[Vec<usize>], pieces: &[Piece]) -> Vec<(f32, f32)> {
    let mut sides: Vec<(f32, f32)> = rows
        .iter()
        .flatten()
        .map(|&at| (pieces[at].at[0], pieces[at].at[2]))
        .collect();
    let mut out: Vec<(f32, f32)> = Vec::new();

    sides.sort_unstable_by(|one, two| one.0.total_cmp(&two.0));

    for (left, right) in sides {
        match out.last_mut().filter(|last| left < last.1) {
            Some(last) => last.1 = last.1.max(right),
            None => out.push((left, right)),
        }
    }

    out
}

fn tables_of(pieces: &[Piece]) -> Vec<Table> {
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    let mut rows: Vec<Vec<usize>> = Vec::new();

    order.sort_unstable_by(|&one, &two| pieces[one].middle().total_cmp(&pieces[two].middle()));

    for at in order {
        let piece = &pieces[at];

        match rows.last_mut().filter(|row| {
            (pieces[row[0]].middle() - piece.middle()).abs()
                < 0.5 * piece.size.max(pieces[row[0]].size)
        }) {
            Some(row) => row.push(at),
            None => rows.push(vec![at]),
        }
    }

    let mut out = Vec::new();

    for run in rows.chunk_by(|one, two| {
        let (above, under) = (&pieces[one[0]], &pieces[two[0]]);

        one.len() > 1 && two.len() > 1 && under.middle() - above.middle() < 4.0 * above.size
    }) {
        let words: usize = run.iter().flatten().map(|&at| pieces[at].words.len()).sum();
        let cells: usize = run.iter().map(Vec::len).sum();
        let columns = columns_of(run, pieces);

        // Two columns of running text have more words beside each other, and the numbers of a formula
        // stand here and there.
        if run.len() > 1
            && columns.len() > 1
            && words <= cells * 4
            && cells as f32 >= CELLS_THERE * (run.len() * columns.len()) as f32
            && run
                .iter()
                .flatten()
                .all(|&at| !pieces[at].is_scrap() && !pieces[at].text().ends_with('='))
            && sureness(run.iter().flatten().flat_map(|&at| &pieces[at].words)) >= CELLS_SURE
            // Words or numbers, and not only the letters of a formula.
            && run.iter().flatten().filter(|&&at| pieces[at].longest() > 2).count() * 2 >= cells
        {
            let mut rows = run.to_vec();

            for row in &mut rows {
                row.sort_unstable_by(|&one, &two| pieces[one].at[0].total_cmp(&pieces[two].at[0]));
            }

            out.push(Table { rows, columns });
        }
    }

    out
}

impl Table {
    fn write(&self, pieces: &[Piece]) -> String {
        let mut out = String::new();

        for (index, row) in self.rows.iter().enumerate() {
            out.push('|');

            for (left, right) in &self.columns {
                let cell: Vec<String> = row
                    .iter()
                    .map(|&at| &pieces[at])
                    .filter(|piece| piece.at[0] < *right && piece.at[2] > *left)
                    .map(|piece| piece.text().replace('|', "\\|"))
                    .collect();
                let _ = write!(out, " {} |", cell.join(" "));
            }

            out.push('\n');

            if index == 0 {
                out.push('|');
                out.push_str(&" --- |".repeat(self.columns.len()));
                out.push('\n');
            }
        }

        out.trim_end().to_owned()
    }
}

/// The dot before a list item, whatever was read of it.
fn is_dot(text: &str) -> bool {
    text.chars().count() < 3 && text.chars().all(|c| DOTS.contains(c)) && !text.is_empty()
}

/// `- ` or `1. ` when a line begins as a list item does, and the rest of it.
fn item(text: &str) -> Option<(String, &str)> {
    let (first, rest) = text.split_once(' ')?;
    let rest = rest.trim_start();

    if is_dot(first) {
        return Some(("- ".to_owned(), rest));
    }

    let number: String = first
        .strip_suffix(['.', ')'])?
        .trim_start_matches('(')
        .chars()
        .map(|c| match c {
            '\u{966}'..='\u{96f}' => char::from(b'0' + (c as u32 - 0x966) as u8),
            _ => c,
        })
        .collect();

    (number.len() < 3 && number.parse::<u8>().is_ok()).then(|| (format!("{number}. "), rest))
}

/// A paragraph, a heading or a list item in the making.
struct Part {
    mark: String,
    text: String,
    lines: usize,
    size: f32,
    sure: f32,
}

impl Part {
    fn write(&self, body: f32) -> String {
        let words = self.text.split_whitespace().count();
        let is_heading = self.mark.is_empty()
            && self.lines <= 2
            && words <= 12
            && self.size >= HEADING * body
            && self.sure >= CELLS_SURE
            && !self.text.contains(['=', '|', '\\'])
            && !self.text.ends_with(['.', ',', '\u{964}'])
            && self
                .text
                .split_whitespace()
                .any(|word| word.chars().filter(|c| c.is_alphabetic()).count() > 2);

        if is_heading {
            let mark = if self.size >= TITLE * body { "#" } else { "##" };

            return format!("{mark} {}", self.text.replace('\n', " "));
        }

        // These would begin something else.
        if self.mark.is_empty() && self.text.starts_with(['#', '>', '|']) {
            return format!("\\{}", self.text);
        }

        format!("{}{}", self.mark, self.text)
    }
}

/// The page as Markdown, from its words and how wide it is. Empty when there are no words on it.
pub fn text_of(words: &[Word], wide: f32) -> String {
    let mut words = clear(words);

    // Two of these would make a formula or code of what is between them.
    for word in &mut words {
        word.text = word.text.replace('$', "\\$").replace('`', "\\`");
    }

    let mut pieces = pieces_of(&words);

    pieces.retain(|piece| {
        !piece.is_scrap()
            || piece.words.iter().any(|word| is_dot(&word.text)) && piece.words.len() > 1
    });

    let tables = tables_of(&pieces);
    let table_of = |at: usize| {
        tables
            .iter()
            .position(|table| table.rows.iter().any(|row| row.contains(&at)))
    };
    let body = median(
        pieces
            .iter()
            .flat_map(|piece| piece.words.iter().map(|_| piece.size))
            .collect(),
    )
    .unwrap_or(1.0);
    let right = pieces.iter().map(|piece| piece.at[2]).fold(0.0, f32::max);
    let left = pieces.iter().map(|piece| piece.at[0]).fold(right, f32::min);
    // As far as a line could go: there is as much room on the right as on the left.
    let right = right.max(wide - left);
    // The space between two lines of one paragraph.
    let space = median(
        pieces
            .windows(2)
            .map(|two| two[1].at[1] - two[0].at[3])
            .filter(|space| *space > -body)
            .collect(),
    )
    .unwrap_or_default()
    .min(body);
    let mut out: Vec<String> = Vec::new();
    let mut written = vec![false; tables.len()];
    let mut part: Option<Part> = None;
    let mut last: Option<&Piece> = None;

    for (at, piece) in pieces.iter().enumerate() {
        if let Some(table) = table_of(at) {
            out.extend(part.take().map(|part| part.write(body)));
            last = None;

            if !std::mem::replace(&mut written[table], true) {
                out.push(tables[table].write(&pieces));
            }

            continue;
        }

        let text = piece.text();

        // Farther to the right on the same line.
        if let (Some(part), Some(before)) = (&mut part, last)
            && before.line == piece.line
        {
            part.text.push(' ');
            part.text.push_str(&text);
            last = Some(piece);
            continue;
        }

        let begins = item(&text);
        let goes_on = last.is_some_and(|before| {
            let gap = piece.at[1] - before.at[3];
            let like = piece.size / before.size;

            begins.is_none()
                && gap > -body
                && gap < space + 0.45 * body
                && (0.8..1.25).contains(&like)
        });

        match (&mut part, last) {
            (Some(part), Some(before)) if goes_on => {
                // It ended before the paper did: an address, a poem, a form.
                let is_short = before.at[2] < right - 0.28 * (right - left);
                let is_cut = part.text.ends_with('-')
                    && part
                        .text
                        .chars()
                        .rev()
                        .nth(1)
                        .is_some_and(char::is_alphabetic)
                    && text.starts_with(char::is_lowercase);

                if is_cut {
                    part.text.pop();
                } else {
                    part.text.push(if is_short { '\n' } else { ' ' });
                }

                part.text.push_str(&text);
                part.lines += 1;
            }
            _ => {
                out.extend(part.take().map(|part| part.write(body)));

                let (mark, text) = begins.map_or_else(
                    || (String::new(), text.clone()),
                    |(mark, rest)| (mark, rest.to_owned()),
                );

                part = Some(Part {
                    mark,
                    text,
                    lines: 1,
                    size: piece.size,
                    sure: sureness(piece.words.iter()),
                });
            }
        }

        last = Some(piece);
    }

    out.extend(part.map(|part| part.write(body)));

    let mut text = String::new();
    let is_item = |text: &str| item(text).is_some();

    for (at, part) in out.iter().enumerate() {
        if at > 0 {
            text.push_str(if is_item(part) && is_item(&out[at - 1]) {
                "\n"
            } else {
                "\n\n"
            });
        }

        text.push_str(part);
    }

    text
}

/// Without what is no word: specks and lines. None at all when the page is a picture.
pub fn clear(words: &[Word]) -> Vec<Word> {
    if sureness(words.iter()) < LEAST {
        return Vec::new();
    }

    let mut out: Vec<Word> = Vec::new();
    let mut start = false;

    for word in words {
        start |= word.start;

        let is_word = word.text.chars().any(char::is_alphanumeric);
        // A dot before a list item is seldom sure.
        let is_dot = start && is_dot(&word.text);

        if word.text.trim().is_empty() || !is_dot && word.sure < if is_word { 0.2 } else { 0.4 } {
            continue;
        }

        out.push(Word {
            start,
            ..word.clone()
        });
        start = false;
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of words, as high as such letters are.
    fn line(text: &str, (left, base): (f32, f32), size: f32, sure: f32) -> Vec<Word> {
        let mut x = left;
        let mut out: Vec<Word> = Vec::new();

        for part in text.split(' ') {
            // More than one space: a gap.
            if part.is_empty() {
                x += 2.0 * size;
                continue;
            }

            let mut word = Word {
                text: part.to_owned(),
                sure,
                at: [x, 0.0, x + 0.55 * size * part.chars().count() as f32, 1.0],
                start: out.is_empty(),
            };
            let high = size_of(&word).map_or(0.7 * size, |by| size / by);
            let under = if part.contains(['g', 'j', 'p', 'q', 'y', ',']) {
                0.21 * size
            } else {
                0.0
            };

            word.at[3] = base + under;
            word.at[1] = word.at[3] - high;
            x = word.at[2] + 0.3 * size;
            out.push(word);
        }

        out
    }

    fn read(words: &[Word]) -> String {
        text_of(words, 1100.0)
    }

    fn page(lines: &[(&str, f32, f32, f32)]) -> Vec<Word> {
        lines
            .iter()
            .flat_map(|(text, left, base, size)| line(text, (*left, *base), *size, 0.95))
            .collect()
    }

    #[test]
    fn a_page_gets_its_headings_paragraphs_and_lists() {
        let text = read(&page(&[
            ("Rental Agreement", 100.0, 150.0, 50.0),
            (
                "This agreement is made between the owner of the house and the",
                100.0,
                240.0,
                28.0,
            ),
            (
                "tenant. The tenant pays the rent before the fifth day of every",
                100.0,
                282.0,
                28.0,
            ),
            ("month.", 100.0, 324.0, 28.0),
            (
                "Repairs are paid by the owner unless the tenant did the dam-",
                100.0,
                400.0,
                28.0,
            ),
            ("age.", 100.0, 442.0, 28.0),
            ("Conditions", 100.0, 530.0, 36.0),
            ("\u{a2} No smoking", 130.0, 590.0, 28.0),
            ("\u{a2}\u{ab} Pets are allowed", 130.0, 634.0, 28.0),
        ]));

        assert_eq!(
            text,
            "# Rental Agreement\n\nThis agreement is made between the owner of the house and the \
             tenant. The tenant pays the rent before the fifth day of every month.\n\nRepairs are \
             paid by the owner unless the tenant did the damage.\n\n## Conditions\n\n- No \
             smoking\n- Pets are allowed"
        );
    }

    #[test]
    fn cells_under_each_other_are_a_table() {
        let text = read(&page(&[
            (
                "The costs are listed here for the whole of the year and more",
                100.0,
                100.0,
                28.0,
            ),
            ("Item     Amount     Due", 100.0, 180.0, 28.0),
            ("Rent     25,000     Monthly", 100.0, 228.0, 28.0),
            ("Water    1,200     Once", 100.0, 276.0, 28.0),
        ]));

        assert!(text.ends_with(
            "| Item | Amount | Due |\n| --- | --- | --- |\n| Rent | 25,000 | Monthly |\n| Water \
             | 1,200 | Once |"
        ), "{text}");
    }

    #[test]
    fn short_lines_stay_lines() {
        let text = read(&page(&[
            ("Sita Rai", 100.0, 100.0, 28.0),
            ("Ward 5, Lalitpur", 100.0, 142.0, 28.0),
            (
                "A line that is as long as the paper is wide, or almost so it",
                100.0,
                260.0,
                28.0,
            ),
        ]));

        assert!(
            text.starts_with("Sita Rai\nWard 5, Lalitpur\n\nA line"),
            "{text}"
        );
    }

    #[test]
    fn a_formula_is_no_table_and_no_heading() {
        let mut words = page(&[
            (
                "The cofactor of the element is the number that is found here",
                100.0,
                100.0,
                28.0,
            ),
            ("A = minor of the element", 100.0, 190.0, 40.0),
        ]);

        // What is read of two determinants beside each other.
        for (base, text) in [
            (260.0, "a,   ay,   |   2"),
            (300.0, "a,   |   4"),
            (340.0, "::   i)"),
        ] {
            words.extend(line(text, (140.0, base), 28.0, 0.55));
        }

        let text = read(&words);

        assert!(!text.contains("---") && !text.contains('#'), "{text}");
        assert!(text.contains("A = minor of the element"), "{text}");
        assert!(!text.contains("::"), "{text}");
    }

    #[test]
    fn strokes_are_no_devanagari() {
        let latin = line("The minor of a, is", (100.0, 100.0), 28.0, 0.6);
        let mut other = line(
            "\u{928} \u{92a}\u{94d}\u{930} \u{917}\u{93e}",
            (100.0, 100.0),
            28.0,
            0.76,
        );

        assert_eq!(merge(latin.clone(), other.clone()), latin);

        // With a picture on the page, which is a word of nothing.
        other.push(Word {
            text: " ".into(),
            sure: 0.95,
            at: [0.0, 0.0, 900.0, 900.0],
            start: true,
        });
        assert_eq!(merge(latin.clone(), other), latin);
    }

    #[test]
    fn halves_of_a_line_are_one_line() {
        let mut words = line("Line 1: rice, tea", (100.0, 100.0), 28.0, 0.95);

        words.extend(line("Line 2: rice, tea", (100.0, 142.0), 28.0, 0.95));

        let next = words[3].at[2] + 10.0;

        words.extend(line("and sugar", (next, 100.0), 28.0, 0.95));
        words.extend(line("and salt", (next, 142.0), 28.0, 0.95));
        assert_eq!(
            read(&words),
            "Line 1: rice, tea and sugar\nLine 2: rice, tea and salt"
        );
    }

    #[test]
    fn each_word_is_taken_from_the_reading_that_knows_its_letters() {
        let mut latin = line("Rent agreement", (100.0, 100.0), 28.0, 0.96);
        let mut devanagari = line("1२61\u{902} 90166111611", (100.0, 100.0), 28.0, 0.3);

        latin.extend(line("UR UIST & 9841", (100.0, 150.0), 28.0, 0.4));
        devanagari.extend(line("घर भाडा ५ 9841", (100.0, 150.0), 28.0, 0.93));

        // At the same places, however long they are.
        for (one, two) in latin.iter().zip(&mut devanagari) {
            two.at = one.at;
        }

        let words = merge(latin, devanagari);
        let all: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();

        assert_eq!(all, ["Rent", "agreement", "घर", "भाडा", "५", "9841"]);
        assert_eq!(words.iter().filter(|word| word.start).count(), 2);
    }

    #[test]
    fn a_picture_has_no_words() {
        assert_eq!(read(&line("| ~ \u{ab} rT", (10.0, 50.0), 30.0, 0.2)), "");
        assert_eq!(read(&[]), "");
    }

    #[test]
    fn numbers_of_both_scripts_begin_items() {
        assert_eq!(item("1. Rice"), Some(("1. ".to_owned(), "Rice")));
        assert_eq!(item("२) चिया"), Some(("2. ".to_owned(), "चिया")));
        assert_eq!(item("2026. That year"), None);
        assert_eq!(item("Tea and sugar"), None);
    }
}

// endregion: --- Tests
