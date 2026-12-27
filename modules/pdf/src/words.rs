//! The words of a page that was read: two readings of it, one for Latin letters and one for
//! Devanagari, become one, and that becomes a text one can change, with its headings, lists
//! and tables.

use crate::{
    amounts::{Style, is_amount},
    tables,
};
use serde::{Deserialize, Serialize};

/// A page that is less sure than this has no words: it is a picture, and what was read are its lines.
const LEAST: f32 = 0.5;
/// A gap this wide, in letter sizes, is between two cells and not between two words.
const CELL: f32 = 1.6;
/// Larger than the rest by this much: a heading, and the title.
const HEADING: f32 = 1.2;
const TITLE: f32 = 1.55;
/// A word that is less sure than any that is shown.
const NOT_SHOWN: f32 = 0.1;
/// So sure is the reading of Latin letters where there are some.
const CERTAIN: f32 = 0.96;
/// Letters of Devanagari look like Latin ones to that reading: on such a page it has to be so sure.
const AMONG: f32 = 0.85;
/// A word that only one of two readings has is there when it is as sure as that.
const ALONE: f32 = 0.6;
/// A heading, and a row of cells, is read well when it is as sure as that.
pub(crate) const CELLS_SURE: f32 = 0.72;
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

    pub(crate) fn is_at(&self, other: &Self) -> bool {
        let shared =
            |low: usize| self.at[low + 2].min(other.at[low + 2]) - self.at[low].max(other.at[low]);

        shared(0) > 0.3 * self.wide().min(other.wide())
            && shared(1) > 0.5 * self.high().min(other.high())
    }
}

fn has_its_digits(text: &str) -> bool {
    text.contains(|c| matches!(c, '\u{966}'..='\u{96f}'))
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

pub(crate) fn sureness<'a>(words: impl Iterator<Item = &'a Word>) -> f32 {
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
    /// The reading for Latin letters knows these digits too, and better.
    fn has_numerals(&self) -> bool {
        self.latin.iter().any(|word| has_its_digits(&word.text))
    }

    /// Which of them is right, when that can be seen from the words alone. `own_digits` is what
    /// [`has_own_digits`] says of the page.
    fn is_devanagari(&self, own_digits: bool) -> Option<bool> {
        if self.has_numerals() {
            return Some(true);
        }

        if self.devanagari.is_empty() || self.latin.is_empty() {
            return Some(self.latin.is_empty());
        }

        let ours = sureness(self.devanagari.iter());
        let theirs = sureness(self.latin.iter());
        let any = |words: &[Word], is: fn(&str) -> bool| words.iter().any(|word| is(&word.text));

        // Its digits look like Latin ones: that reading is sure of them, and wrong.
        if own_digits
            && theirs < CERTAIN
            && self
                .devanagari
                .iter()
                .any(|word| own_digits_of(&word.text) > 1)
        {
            return Some(true);
        }

        if any(&self.devanagari, is_devanagari) {
            Some(own_digits && theirs < AMONG || ours > theirs + 0.03)
        } else if any(&self.devanagari, has_its_digits) && ours > theirs + 0.1 {
            Some(true)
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

/// Words of the one and of the other reading at one place, and whether it begins a line.
type Both = (Vec<Word>, Vec<Word>, bool);

/// Put a word of the other reading where it stands: after what is left of it in its line, else as a line of its own.
fn put_in(spots: &mut Vec<Both>, word: Word) {
    let place =
        |(base, other, _): &Both| base.first().or_else(|| other.first()).map(|word| word.at);
    let middle = f32::midpoint(word.at[1], word.at[3]);
    let is_beside = |at: &[f32; 4]| at[1] < middle && middle < at[3];
    let before = spots
        .iter()
        .rposition(|spot| place(spot).is_some_and(|at| is_beside(&at) && at[0] <= word.at[0]));
    let after = spots
        .iter()
        .position(|spot| place(spot).is_some_and(|at| is_beside(&at)));

    if let Some(at) = before {
        spots.insert(at + 1, (Vec::new(), vec![word], false));
    } else if let Some(at) = after {
        let start = std::mem::take(&mut spots[at].2);

        spots.insert(at, (Vec::new(), vec![word], start));
    } else {
        let at = spots
            .iter()
            .position(|spot| spot.2 && place(spot).is_some_and(|at| at[1] > middle))
            .unwrap_or(spots.len());

        spots.insert(at, (Vec::new(), vec![word], true));
    }
}

fn own_digits_of(text: &str) -> usize {
    text.chars()
        .filter(|c| matches!(c, '\u{966}'..='\u{96f}'))
        .count()
}

/// Whether the numbers of a page are written in Devanagari, as its reading of that has them. That one knows both.
pub fn has_own_digits(devanagari: &[Word]) -> bool {
    let (own, latin) =
        devanagari
            .iter()
            .filter(|word| word.sure >= 0.4)
            .fold((0, 0), |(own, latin), word| {
                (
                    own + own_digits_of(&word.text),
                    latin + word.text.chars().filter(char::is_ascii_digit).count(),
                )
            });

    own > 5 && own > 2 * latin && has_devanagari(devanagari)
}

/// Put both readings together, word by word. Either may be empty.
pub fn merge(latin: Vec<Word>, devanagari: Vec<Word>) -> Vec<Word> {
    let own_digits = has_own_digits(&devanagari);

    merge_of(latin, devanagari, own_digits)
}

/// The same for a part of a page.
pub fn merge_of(mut latin: Vec<Word>, mut devanagari: Vec<Word>, own_digits: bool) -> Vec<Word> {
    // Better no word than a wrong one: it is read once more, and not shown when that does not help.
    if own_digits {
        for word in &mut latin {
            let has_digits = word.text.contains(|c: char| c.is_ascii_digit());

            if word.sure < if has_digits { CERTAIN } else { AMONG } {
                word.sure = word.sure.min(NOT_SHOWN);
            }
        }
    }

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
    let mut spots: Vec<Both> = Vec::new();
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

    // What only the other one has seen.
    for word in left.into_iter().flatten() {
        if word.sure >= ALONE && word.text.chars().any(char::is_alphanumeric) {
            put_in(&mut spots, word);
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
    let known: Vec<Option<bool>> = spots
        .iter()
        .map(|spot| spot.is_devanagari(own_digits))
        .collect();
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
        let words = if is_devanagari && !spot.has_numerals() {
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
pub(crate) struct Piece {
    pub words: Vec<Word>,
    pub at: [f32; 4],
    /// How large its letters are.
    pub size: f32,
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

    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|word| word.text.as_str()).collect();

        words.join(" ")
    }

    pub fn middle(&self) -> f32 {
        f32::midpoint(self.at[1], self.at[3])
    }

    /// How many letters and digits its longest word has.
    pub fn longest(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.text.chars().filter(|c| c.is_alphanumeric()).count())
            .max()
            .unwrap_or_default()
    }

    /// What is left of a formula or of a drawing: strokes, and letters that are not sure.
    pub fn is_scrap(&self) -> bool {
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

pub(crate) fn median(mut numbers: Vec<f32>) -> Option<f32> {
    numbers.sort_unstable_by(f32::total_cmp);
    numbers.get(numbers.len().saturating_sub(1) / 2).copied()
}

/// How large the letters are, from how high the word is and what letters it has.
pub(crate) fn size_of(word: &Word) -> Option<f32> {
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

/// `ruled` are the lines of a table: what is beside one is another cell.
fn pieces_of(words: &[Word], ruled: &[[f32; 4]]) -> Vec<Piece> {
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
            if part.last().is_some_and(|last| {
                word.at[0] - last.at[2] > CELL * size
                    || are_two(last, &word, size)
                    || tables::is_between(ruled, &last.at, &word.at)
            }) {
                out.push(Piece::new(std::mem::take(&mut part), line));
            }

            part.push(word);
        }

        out.push(Piece::new(part, line));
    }

    joined(out, ruled)
}

/// Two whole numbers beside each other, and not one with a space in it.
fn are_two(one: &Word, two: &Word, size: f32) -> bool {
    two.at[0] - one.at[2] > 0.35 * size
        && is_amount(&one.text)
        && is_amount(&two.text)
        && !one.text.ends_with([',', '.'])
}

/// The reading sometimes takes the two halves of a line for two columns.
fn joined(pieces: Vec<Piece>, lines: &[[f32; 4]]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();

    for piece in pieces {
        let before = out.iter().position(|left| {
            let gap = (piece.at[0] - left.at[2]) / left.size;

            (left.middle() - piece.middle()).abs() < 0.4 * left.size
                && (-0.2..0.9).contains(&gap)
                && !tables::is_between(lines, &left.at, &piece.at)
                && !left
                    .words
                    .last()
                    .zip(piece.words.first())
                    .is_some_and(|(one, two)| are_two(one, two, left.size))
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

/// Where the lines of a page begin and end, and how large its letters are.
#[derive(Clone, Copy)]
struct Room {
    left: f32,
    right: f32,
    body: f32,
}

impl Room {
    /// What the program writes over a paragraph whose lines are in the middle or at the right: `aujar_vault::notes::shape`
    /// reads it. `lines` are the left and right ends of each.
    fn side(self, lines: &[(f32, f32)]) -> &'static str {
        let wide = (self.right - self.left).max(1.0);
        let is_all = |is: &dyn Fn(f32, f32) -> bool| {
            lines
                .iter()
                .all(|(left, right)| is((left - self.left) / wide, (self.right - right) / wide))
        };
        let first = lines.iter().map(|(left, _)| *left).fold(f32::MAX, f32::min);
        let last = lines.iter().map(|(left, _)| *left).fold(0.0, f32::max);

        // Lines that begin under each other are a column.
        if lines.len() > 1 && last - first < 0.5 * self.body {
            return "";
        }

        if is_all(&|before, after| before > 0.35 && after < 0.12 && before > 5.0 * after) {
            "<!-- aujar align=right -->\n"
        } else if is_all(&|before, after| {
            before > 0.1 && after > 0.1 && (before - after).abs() < 0.1
        }) {
            "<!-- aujar align=center -->\n"
        } else {
            ""
        }
    }
}

/// A paragraph, a heading or a list item in the making.
struct Part {
    mark: String,
    text: String,
    /// Where each of its lines begins and ends.
    lines: Vec<(f32, f32)>,
    /// Something else begins where it does: it is in a column.
    in_column: bool,
    size: f32,
    sure: f32,
}

impl Part {
    fn write(&self, room: Room) -> String {
        let side = if self.mark.is_empty() && !self.in_column {
            room.side(&self.lines)
        } else {
            ""
        };

        format!("{side}{}", self.words(room.body))
    }

    fn words(&self, body: f32) -> String {
        let words = self.text.split_whitespace().count();
        let is_heading = self.mark.is_empty()
            && self.lines.len() <= 2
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

/// The page as Markdown, from its words, how wide it is and the lines on it ([`crate::ruled`]). Empty when
/// there are no words on it.
pub fn text_of(words: &[Word], wide: f32, lines: &[[f32; 4]]) -> String {
    let mut words = clear(words);

    // Large numbers are written the same way on all of a page, also in a table that has only two.
    let style = Style::of_table(words.iter().map(|word| word.text.as_str()));

    for word in &mut words {
        word.text = style.tidy_words(&word.text);
    }

    // Two of these would make a formula or code of what is between them.
    for word in &mut words {
        word.text = word.text.replace('$', "\\$").replace('`', "\\`");
    }

    let mut pieces = pieces_of(&words, lines);

    pieces.retain(|piece| {
        !piece.is_scrap()
            || piece.words.iter().any(|word| is_dot(&word.text)) && piece.words.len() > 1
    });

    let body = median(
        pieces
            .iter()
            .flat_map(|piece| piece.words.iter().map(|_| piece.size))
            .collect(),
    )
    .unwrap_or(1.0);
    let tables = tables::find(&pieces, lines, body);
    let table_of = |at: usize| tables.iter().position(|table| table.pieces.contains(&at));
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
    let after: Vec<Option<usize>> = tables
        .iter()
        .map(|table| table.follows(&pieces, |at| table_of(at).is_none()))
        .collect();
    // The reading does not always go from above to below around a table.
    let tables_after = |place: Option<usize>| {
        tables
            .iter()
            .zip(&after)
            .filter(move |(_, after)| **after == place)
            .map(|(table, _)| table.write())
    };
    let room = Room { left, right, body };
    let is_under = |at: usize| {
        let here = &pieces[at];

        pieces.iter().enumerate().any(|(other, piece)| {
            other != at
                && table_of(other).is_none()
                && piece.line != here.line
                && (piece.at[0] - here.at[0]).abs() < 0.5 * body
                // The same words over another table end at one place too.
                && (piece.at[2] - here.at[2]).abs() > 0.5 * body
        })
    };
    let is_right = |at: usize| {
        !is_under(at)
            && room
                .side(&[(pieces[at].at[0], pieces[at].at[2])])
                .contains("right")
    };
    let mut part: Option<Part> = None;
    let mut last: Option<&Piece> = None;

    out.extend(tables_after(None));

    for (at, piece) in pieces.iter().enumerate() {
        if at > 0 && table_of(at - 1).is_none() && after.contains(&Some(at - 1)) {
            out.extend(part.take().map(|part| part.write(room)));
            out.extend(tables_after(Some(at - 1)));
            last = None;
        }

        if table_of(at).is_some() {
            out.extend(part.take().map(|part| part.write(room)));
            last = None;
            continue;
        }

        let text = piece.text();

        // Farther to the right on the same line.
        if let (Some(part), Some(before)) = (&mut part, last)
            && before.line == piece.line
        {
            part.text.push(' ');
            part.text.push_str(&text);

            if let Some((left, right)) = part.lines.last_mut() {
                *left = left.min(piece.at[0]);
                *right = right.max(piece.at[2]);
            }

            last = Some(piece);
            continue;
        }

        let begins = item(&text);
        let goes_on = last.is_some_and(|before| {
            let gap = piece.at[1] - before.at[3];
            let like = piece.size / before.size;

            begins.is_none()
                // A title, and under it what is at the right.
                && is_right(at) == is_right(at - 1)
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
                part.lines.push((piece.at[0], piece.at[2]));
            }
            _ => {
                out.extend(part.take().map(|part| part.write(room)));

                let (mark, text) = begins.map_or_else(
                    || (String::new(), text.clone()),
                    |(mark, rest)| (mark, rest.to_owned()),
                );

                part = Some(Part {
                    mark,
                    text,
                    lines: vec![(piece.at[0], piece.at[2])],
                    in_column: is_under(at),
                    size: piece.size,
                    sure: sureness(piece.words.iter()),
                });
            }
        }

        last = Some(piece);
    }

    out.extend(part.map(|part| part.write(room)));
    out.extend(
        pieces
            .len()
            .checked_sub(1)
            .into_iter()
            .flat_map(|at| tables_after(Some(at))),
    );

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
        text_of(words, 1100.0, &[])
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
            "| Item | Amount | Due |\n| --- | ---: | --- |\n| Rent | 25,000 | Monthly |\n| Water \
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
    fn lines_in_the_middle_and_at_the_right_stay_there() {
        let long = "This is a line of words that goes from one side of the page to the";
        let text = read(&page(&[
            ("Sita Traders", 850.0, 60.0, 28.0),
            ("Yearly report", 460.0, 150.0, 28.0),
            ("of the shop and its branches", 340.0, 192.0, 28.0),
            (long, 60.0, 300.0, 28.0),
            ("other one, and ends here.", 60.0, 342.0, 28.0),
            ("Kathmandu", 880.0, 450.0, 28.0),
            // A column at the right is none of these.
            ("First name", 700.0, 560.0, 28.0),
            ("Second name", 700.0, 660.0, 28.0),
        ]));

        assert_eq!(
            text,
            format!(
                "<!-- aujar align=right -->\nSita Traders\n\n<!-- aujar align=center -->\nYearly \
                 report\nof the shop and its branches\n\n{long} other one, and ends here.\n\n\
                 <!-- aujar align=right -->\nKathmandu\n\nFirst name\n\nSecond name"
            )
        );
    }

    #[test]
    fn what_is_at_the_right_is_not_joined_to_the_title() {
        let long = "This is a line of words that goes from one side of the page to the";
        let text = read(&page(&[
            (long, 60.0, 100.0, 28.0),
            ("For the year 2081", 430.0, 200.0, 28.0),
            ("In NPR", 940.0, 234.0, 28.0),
            (long, 60.0, 400.0, 28.0),
            ("In NPR", 940.0, 500.0, 28.0),
        ]));

        assert_eq!(
            text,
            format!(
                "{long}\n\n<!-- aujar align=center -->\nFor the year 2081\n\n<!-- aujar align=right \
                 -->\nIn NPR\n\n{long}\n\n<!-- aujar align=right -->\nIn NPR"
            )
        );
    }

    #[test]
    fn numbers_are_written_as_on_the_rest_of_the_page() {
        let mixed = read(&page(&[(
            "We paid 65.821.428 and 1,250,000 of 2,144,705.200 there, and 14,781,950 here",
            60.0,
            100.0,
            28.0,
        )]));

        assert!(
            mixed.contains("65,821,428") && mixed.contains("2,144,705,200"),
            "{mixed}"
        );

        let german = "Wir zahlten 65.821.428 und 1.250.000 von 2.144.705,20 dort";

        assert_eq!(read(&page(&[(german, 60.0, 100.0, 28.0)])), german);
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
        latin.extend(line("C832", (100.0, 200.0), 28.0, 0.7));
        devanagari.extend(line("९८४१", (100.0, 200.0), 28.0, 0.92));

        // At the same places, however long they are.
        for (one, two) in latin.iter().zip(&mut devanagari) {
            two.at = one.at;
        }

        let words = merge(latin, devanagari);
        let all: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();

        assert_eq!(
            all,
            ["Rent", "agreement", "घर", "भाडा", "५", "9841", "९८४१"]
        );
        assert_eq!(words.iter().filter(|word| word.start).count(), 3);
    }

    #[test]
    fn numbers_of_a_nepali_page_are_not_read_as_latin_ones() {
        let mut latin = line("9,359,59 E,899", (300.0, 100.0), 28.0, 0.9);
        let mut devanagari = line("१,३८१,८२ ६,६९७", (300.0, 100.0), 28.0, 0.55);

        for (one, two) in latin.iter().zip(&mut devanagari) {
            two.at = one.at;
        }

        // What only the other one has seen, and a number that is Latin.
        latin.extend(line("93.3X0", (300.0, 150.0), 28.0, 0.85));
        latin.extend(line("2025", (300.0, 200.0), 28.0, 0.99));
        devanagari.extend(line("सम्झौता", (20.0, 250.0), 28.0, 0.93));

        let words = merge(latin, devanagari);
        let sure: Vec<&str> = words
            .iter()
            .filter(|word| word.sure > 0.4)
            .map(|word| word.text.as_str())
            .collect();

        assert_eq!(sure, ["१,३८१,८२", "६,६९७", "2025", "सम्झौता"]);
    }

    #[test]
    fn what_only_one_reading_has_stays() {
        let mut latin = line("Total 9841", (300.0, 100.0), 28.0, 0.97);
        let mut devanagari = line("घर भाडा", (20.0, 100.0), 28.0, 0.93);

        latin.extend(line("Bank account number", (20.0, 200.0), 28.0, 0.99));
        devanagari.extend(line("सम्झौता पत्र", (20.0, 150.0), 28.0, 0.93));

        let words = merge(latin, devanagari);
        let all: Vec<String> = words
            .chunk_by(|_, next| !next.start)
            .map(|line| {
                line.iter()
                    .map(|word| word.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();

        assert_eq!(
            all,
            ["घर भाडा Total 9841", "सम्झौता पत्र", "Bank account number"]
        );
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
