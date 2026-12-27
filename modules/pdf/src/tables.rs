//! Tables on a page: from the lines around their cells, or from numbers and words that stand under each
//! other.

use crate::amounts::{Style, is_amount, percents};
use crate::words::{CELLS_SURE, Piece, sureness};
use std::fmt::Write as _;

/// A table without lines has so many of its cells.
const CELLS_THERE: f32 = 0.6;
/// The cells of a table with lines may be less sure than the text around it.
const RULED_SURE: f32 = 0.55;
/// Rows of one table are not farther from each other than this, in letter sizes.
const APART: f32 = 4.0;
/// The head of a table has no more lines of writing.
const HEAD: usize = 5;

pub(crate) struct Table {
    /// Which pieces of the page are in it.
    pub pieces: Vec<usize>,
    /// The first is its head.
    rows: Vec<Vec<String>>,
}

type Row = Vec<usize>;

fn middle((left, right): (f32, f32)) -> f32 {
    f32::midpoint(left, right)
}

fn goes_down(line: &[f32; 4]) -> bool {
    line[3] - line[1] > line[2] - line[0]
}

/// A line of a table goes down between these two, which are beside each other.
pub(crate) fn is_between(lines: &[[f32; 4]], left: &[f32; 4], right: &[f32; 4]) -> bool {
    let at = f32::midpoint(left[1], left[3]);

    lines.iter().filter(|line| goes_down(line)).any(|line| {
        let x = middle((line[0], line[2]));

        (line[1]..line[3]).contains(&at)
            && x > middle((left[0], left[2]))
            && x < middle((right[0], right[2]))
            && x > left[2] - 0.3 * (left[2] - left[0])
            && x < right[0] + 0.3 * (right[2] - right[0])
    })
}

// ---- Rows and columns --------------------------------------------------------------------------

/// The pieces in rows from above, each from the left.
fn rows_of(mut order: Vec<usize>, pieces: &[Piece], body: f32) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();

    order.sort_unstable_by(|&one, &two| pieces[one].middle().total_cmp(&pieces[two].middle()));

    for at in order {
        let piece = &pieces[at];

        // The place of a word is sometimes higher than the word, and it seems larger.
        match rows.last_mut().filter(|row| {
            let first = &pieces[row[0]];

            piece.middle() - first.middle() < 0.5 * piece.size.max(first.size).min(1.15 * body)
        }) {
            Some(row) => row.push(at),
            None => rows.push(vec![at]),
        }
    }

    for row in &mut rows {
        row.sort_unstable_by(|&one, &two| pieces[one].at[0].total_cmp(&pieces[two].at[0]));
    }

    rows
}

/// Left and right of what stands under each other.
fn columns_of<'a>(pieces: impl Iterator<Item = &'a Piece>) -> Vec<(f32, f32)> {
    let mut sides: Vec<(f32, f32)> = pieces.map(|piece| (piece.at[0], piece.at[2])).collect();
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

fn has_amount(row: &[String]) -> bool {
    row.iter().any(|cell| is_amount(cell))
}

/// Only its first cell has something in it: it says what the rows under it are.
fn is_section(row: &[String]) -> bool {
    row.first().is_some_and(|cell| !cell.is_empty()) && row[1..].iter().all(String::is_empty)
}

fn join(rows: &[Vec<String>]) -> Vec<String> {
    let columns = rows.first().map_or(0, Vec::len);

    (0..columns)
        .map(|column| {
            let cells: Vec<&str> = rows
                .iter()
                .map(|row| row[column].as_str())
                .filter(|cell| !cell.is_empty())
                .collect();

            cells.join(" ")
        })
        .collect()
}

/// The lines of writing that are its head become one row.
fn with_head(mut rows: Vec<Vec<String>>, known: Option<usize>) -> Vec<Vec<String>> {
    let has = rows.iter().any(|row| has_amount(row));
    let many = known.unwrap_or_else(|| {
        let many = rows
            .iter()
            .take_while(|row| !has_amount(row) && !is_section(row))
            .count();
        let named = rows[..many].iter().filter(|row| !row[0].is_empty()).count();

        // Else they are rows of words.
        if has && many <= HEAD && named < 2 {
            many
        } else {
            1
        }
    });

    if many > 1 {
        let head = join(&rows[..many]);

        rows.splice(..many, [head]);
    } else if has && rows.first().is_some_and(|row| has_amount(row)) {
        // It has none.
        rows.insert(0, vec![String::new(); rows[0].len()]);
    }

    rows
}

/// Commas that were read as dots, and what is left of a line beside a word.
fn tidied(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let columns = rows.first().map_or(0, Vec::len);

    for row in rows.iter_mut().skip(1) {
        for cell in row {
            let text = cell.trim_matches(['|', '_', '[', ']', '\u{2018}', ' ']);
            // Half of a pair before a letter.
            let is_half = text.starts_with('(')
                && !text.contains(')')
                && text.chars().nth(1).is_some_and(char::is_alphabetic);

            *cell = text.trim_start_matches(|c| is_half && c == '(').to_owned();
        }
    }

    let table = Style::of_table(rows.iter().skip(1).flatten().map(String::as_str));

    for column in 0..columns {
        let style = table.of_column(rows.iter().skip(1).map(|row| row[column].as_str()));

        for row in rows.iter_mut().skip(1) {
            if let Some(text) = style.tidy(&row[column]) {
                row[column] = text;
            } else if row[column].contains(char::is_alphabetic) {
                row[column] = table.tidy_words(&row[column]);
            }
        }

        let percents = percents(rows.iter().skip(1).map(|row| row[column].as_str()));

        for (row, text) in rows.iter_mut().skip(1).zip(percents) {
            if let Some(text) = text {
                row[column] = text;
            }
        }
    }

    rows
}

/// Each piece in the column that it is under most.
fn cells_of(rows: &[Row], columns: &[(f32, f32)], pieces: &[Piece]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| {
            let mut cells = vec![String::new(); columns.len()];

            for piece in row.iter().map(|&at| &pieces[at]) {
                let shared =
                    |(left, right): &(f32, f32)| piece.at[2].min(*right) - piece.at[0].max(*left);
                let Some((column, _)) = columns
                    .iter()
                    .enumerate()
                    .max_by(|(_, one), (_, two)| shared(one).total_cmp(&shared(two)))
                else {
                    continue;
                };

                if !cells[column].is_empty() {
                    cells[column].push(' ');
                }

                cells[column].push_str(&piece.text());
            }

            cells
        })
        .collect()
}

// ---- With lines --------------------------------------------------------------------------------

/// Lines that touch each other.
struct Frame {
    at: [f32; 4],
    columns: Vec<(f32, f32)>,
    /// How high the lines are that go from side to side.
    across: Vec<f32>,
}

/// Sorted, those near each other as one.
fn places(mut all: Vec<f32>, near: f32) -> Vec<f32> {
    all.sort_unstable_by(f32::total_cmp);
    all.dedup_by(|next, before| *next - *before < near);
    all
}

fn frames_of(lines: &[[f32; 4]], body: f32) -> Vec<Frame> {
    let near = 0.8 * body;
    let mut groups: Vec<Vec<[f32; 4]>> = Vec::new();

    for line in lines {
        let touches = |other: &[f32; 4]| {
            (0..2).all(|low| line[low] - near < other[low + 2] && other[low] - near < line[low + 2])
        };
        let (mine, mut rest): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|group| group.iter().any(touches));

        rest.push(mine.into_iter().flatten().chain([*line]).collect());
        groups = rest;
    }

    groups
        .into_iter()
        .filter_map(|group| {
            let at = group.iter().fold(
                [f32::MAX, f32::MAX, 0.0, 0.0],
                |[left, top, right, bottom], line| {
                    [
                        left.min(line[0]),
                        top.min(line[1]),
                        right.max(line[2]),
                        bottom.max(line[3]),
                    ]
                },
            );
            let (down, across): (Vec<_>, Vec<_>) = group.into_iter().partition(goes_down);
            let mut sides: Vec<f32> = down
                .iter()
                .filter(|line| line[3] - line[1] > 0.3 * (at[3] - at[1]))
                .map(|line| middle((line[0], line[2])))
                .collect();
            let across: Vec<f32> = across
                .iter()
                .filter(|line| line[2] - line[0] > 0.6 * (at[2] - at[0]))
                .map(|line| middle((line[1], line[3])))
                .collect();

            // Many tables have no lines at their sides.
            sides.extend([at[0], at[2]]);

            let sides = places(sides, 1.2 * body);
            let columns: Vec<(f32, f32)> = sides.windows(2).map(|two| (two[0], two[1])).collect();

            (columns.len() > 1 && !across.is_empty() && !down.is_empty()).then(|| Frame {
                at,
                columns,
                across: places(across, 0.5 * body),
            })
        })
        .collect()
}

/// Where there are tables with lines.
pub(crate) fn frames(lines: &[[f32; 4]], body: f32) -> Vec<[f32; 4]> {
    frames_of(lines, body)
        .into_iter()
        .map(|frame| frame.at)
        .collect()
}

impl Frame {
    /// Numbers beside each other between the same two lines are in columns of their own.
    fn split(&mut self, rows: &[Row], pieces: &[Piece]) {
        let mut out = Vec::new();

        for &(left, right) in &self.columns {
            let inside = rows
                .iter()
                .flatten()
                .map(|&at| &pieces[at])
                .filter(|piece| {
                    (left..right).contains(&middle((piece.at[0], piece.at[2])))
                        && is_amount(&piece.text())
                });
            let mut from = left;

            for two in columns_of(inside).windows(2) {
                let border = middle((two[0].1, two[1].0));

                out.push((from, border));
                from = border;
            }

            out.push((from, right));
        }

        self.columns = out;
    }

    fn table(mut self, pieces: &[Piece], body: f32) -> Option<Table> {
        let [left, top, right, bottom] = self.at;
        let mut inside: Vec<usize> = (0..pieces.len())
            .filter(|&at| {
                let piece = &pieces[at];

                (top..bottom).contains(&piece.middle())
                    && (left..right).contains(&middle((piece.at[0], piece.at[2])))
            })
            .collect();
        let mut rows = rows_of(inside.clone(), pieces, body);

        // `In NPR` over the last column, at its right end: it is about the table, and no head of a column.
        if rows.len() > 2
            && let [at] = rows[0][..]
            && let Some(&(from, _)) = self.columns.last().filter(|_| self.columns.len() > 1)
            && let piece = &pieces[at]
            && piece.at[0] > from
            && piece.at[0] - from > 3.0 * (right - piece.at[2]).max(0.3 * body)
            && !is_amount(&piece.text())
        {
            rows.remove(0);
            inside.retain(|other| *other != at);
        }

        self.split(&rows, pieces);

        let mut cells = cells_of(&rows, &self.columns, pieces);
        let full = cells
            .iter()
            .filter(|row| row.iter().filter(|cell| !cell.is_empty()).count() > 1)
            .count();

        // A drawing, or words in a box.
        if full < 2 || sureness(inside.iter().flat_map(|&at| &pieces[at].words)) < RULED_SURE {
            return None;
        }

        let band = |row: &Row| {
            let at = pieces[row[0]].middle();

            self.across.iter().filter(|line| **line < at).count()
        };
        let bands: Vec<usize> = rows.iter().map(band).collect();
        let mut many: Vec<usize> = bands
            .chunk_by(|one, two| one == two)
            .map(<[usize]>::len)
            .collect();

        // A line under each row: what is between two of them is one.
        if many.len() > 2 && many.len() as f32 > 0.6 * rows.len() as f32 {
            let mut joined = Vec::new();
            let mut from = 0;

            // Unless both have numbers: the line between them was not seen.
            let is_full = |row: &Vec<String>| row.iter().filter(|cell| is_amount(cell)).count() > 1;

            for count in many {
                let band = &cells[from..from + count];
                let mut one = 0;

                for at in 1..count {
                    if is_full(&band[at]) && band[one..at].iter().any(is_full) {
                        joined.push(join(&band[one..at]));
                        one = at;
                    }
                }

                joined.push(join(&band[one..]));
                from += count;
            }

            many = vec![1; joined.len()];
            cells = joined;
        }

        let head = many.first().copied().filter(|&head| {
            many.len() > 1 && head <= HEAD && !cells[..head].iter().any(|row| has_amount(row))
        });

        Some(Table::new(with_head(cells, head), inside))
    }
}

// ---- Without lines -----------------------------------------------------------------------------

/// Rows with more than one cell, and those with one between them.
struct Run {
    rows: Vec<Row>,
    /// How many of them have more than one.
    full: usize,
}

impl Run {
    fn columns(&self, pieces: &[Piece]) -> Vec<(f32, f32)> {
        columns_of(
            self.rows
                .iter()
                .filter(|row| row.len() > 1)
                .flatten()
                .map(|&at| &pieces[at]),
        )
    }

    fn has_amount(&self, pieces: &[Piece]) -> bool {
        self.rows
            .iter()
            .flatten()
            .any(|&at| is_amount(&pieces[at].text()))
    }

    /// The same columns go on under what is between them.
    fn goes_on(&self, between: &[Row], next: &Self, pieces: &[Piece]) -> bool {
        let (mine, theirs) = (self.columns(pieces), next.columns(pieces));
        let both = columns_of(
            self.rows
                .iter()
                .chain(&next.rows)
                .filter(|row| row.len() > 1)
                .flatten()
                .map(|&at| &pieces[at]),
        );

        (self.has_amount(pieces) || next.has_amount(pieces))
            && between.len() < 3
            && both.len() > 1
            && both.len() == mine.len().max(theirs.len())
            // It says what comes next, and is not a paragraph.
            && between.iter().flatten().all(|&at| {
                let piece = &pieces[at];

                (piece.at[0] - both[0].0).abs() < 3.0 * piece.size
                    && piece.at[2] < both[both.len() - 1].0
                    && piece.words.len() < 9
            })
    }

    fn table(&self, pieces: &[Piece]) -> Option<Table> {
        let columns = self.columns(pieces);
        let full = || {
            self.rows
                .iter()
                .filter(|row| row.len() > 1)
                .flatten()
                .map(|&at| &pieces[at])
        };
        let cells = full().count();
        let words: usize = full().map(|piece| piece.words.len()).sum();

        // Two columns of running text have more words beside each other, and the numbers of a formula
        // stand here and there.
        (self.full > 1
            && columns.len() > 1
            && words <= cells * 4
            && cells as f32 >= CELLS_THERE * (self.full * columns.len()) as f32
            && full().all(|piece| !piece.is_scrap() && !piece.text().ends_with('='))
            && sureness(full().flat_map(|piece| &piece.words)) >= CELLS_SURE
            // Words or numbers, and not only the letters of a formula.
            && full().filter(|piece| piece.longest() > 2).count() * 2 >= cells)
            .then(|| {
                Table::new(
                    with_head(cells_of(&self.rows, &columns, pieces), None),
                    self.rows.concat(),
                )
            })
    }
}

fn runs_of(rows: Vec<Row>, pieces: &[Piece]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut between: Vec<Row> = Vec::new();
    let groups: Vec<Vec<Row>> = rows
        .chunk_by(|one, two| {
            let (above, under) = (&pieces[one[0]], &pieces[two[0]]);

            (one.len() > 1) == (two.len() > 1)
                && under.middle() - above.middle() < APART * above.size
        })
        .map(<[Row]>::to_vec)
        .collect();

    for rows in groups {
        if rows[0].len() < 2 {
            between.extend(rows);
            continue;
        }

        let run = Run {
            full: rows.len(),
            rows,
        };
        let is_near = out.last().is_some_and(|last| {
            let all: Vec<&Row> = last
                .rows
                .last()
                .into_iter()
                .chain(&between)
                .chain(&run.rows)
                .collect();

            all.windows(2).take(between.len() + 1).all(|two| {
                let (above, under) = (&pieces[two[0][0]], &pieces[two[1][0]]);

                under.middle() - above.middle() < APART * above.size
            })
        });

        match out
            .last_mut()
            .filter(|last| is_near && last.goes_on(&between, &run, pieces))
        {
            Some(last) => {
                last.rows.append(&mut between);
                last.rows.extend(run.rows);
                last.full += run.full;
            }
            None => out.push(run),
        }

        between.clear();
    }

    out
}

// ---- Both --------------------------------------------------------------------------------------

/// `body` is how large most letters of the page are.
pub(crate) fn find(pieces: &[Piece], lines: &[[f32; 4]], body: f32) -> Vec<Table> {
    let mut out: Vec<Table> = frames_of(lines, body)
        .into_iter()
        .filter_map(|frame| frame.table(pieces, body))
        .collect();
    let rest = (0..pieces.len())
        .filter(|at| !out.iter().any(|table| table.pieces.contains(at)))
        .collect();

    out.extend(
        runs_of(rows_of(rest, pieces, body), pieces)
            .iter()
            .filter_map(|run| run.table(pieces)),
    );
    out
}

impl Table {
    fn new(rows: Vec<Vec<String>>, pieces: Vec<usize>) -> Self {
        let mut rows = tidied(rows);
        let columns = rows.first().map_or(0, Vec::len);

        // Nothing was read in it: the edge of the paper beside a line.
        for column in (0..columns).rev() {
            if rows.iter().all(|row| row[column].is_empty()) {
                for row in &mut rows {
                    row.remove(column);
                }
            }
        }

        Self { pieces, rows }
    }

    /// Which pieces of the page it comes after: the last one that is above it.
    pub fn follows(&self, all: &[Piece], is_free: impl Fn(usize) -> bool) -> Option<usize> {
        let mine = self.pieces.iter().map(|&at| all[at].at);
        let [left, top, right] = mine.fold([f32::MAX, f32::MAX, 0.0], |[left, top, right], at| {
            [left.min(at[0]), top.min(at[1]), right.max(at[2])]
        });

        (0..all.len()).rev().filter(|&at| is_free(at)).find(|&at| {
            let piece = &all[at];

            piece.middle() < top && piece.at[0] < right && piece.at[2] > left
        })
    }

    /// These stand at the right, as on the paper.
    fn is_of_numbers(&self, column: usize) -> bool {
        let filled = || {
            self.rows[1..]
                .iter()
                .map(|row| &row[column])
                .filter(|cell| !cell.is_empty())
        };

        column > 0 && filled().filter(|cell| is_amount(cell)).count() * 2 > filled().count()
    }

    pub fn write(&self) -> String {
        let mut out = String::new();

        for (index, row) in self.rows.iter().enumerate() {
            out.push('|');

            for cell in row {
                let _ = write!(out, " {} |", cell.replace('|', "\\|"));
            }

            out.push('\n');

            if index == 0 {
                out.push('|');

                for column in 0..row.len() {
                    out.push_str(if self.is_of_numbers(column) {
                        " ---: |"
                    } else {
                        " --- |"
                    });
                }

                out.push('\n');
            }
        }

        out.trim_end().to_owned()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use crate::words::{Word, text_of};

    /// Words where they are, 16 dots high. `>` begins a line.
    fn words(all: &[(&str, f32, f32)]) -> Vec<Word> {
        all.iter()
            .map(|(text, left, middle)| Word {
                text: text.trim_start_matches('>').into(),
                sure: 0.9,
                at: [
                    *left,
                    middle - 8.0,
                    left + 9.0 * text.trim_start_matches('>').len() as f32,
                    middle + 8.0,
                ],
                start: text.starts_with('>'),
            })
            .collect()
    }

    const PAGE: &[(&str, f32, f32)] = &[
        (">Asat", 330.0, 130.0),
        ("Asat", 530.0, 130.0),
        (">Particulars", 110.0, 155.0),
        ("2082", 330.0, 155.0),
        ("2081", 530.0, 155.0),
        (">Current", 110.0, 200.0),
        (">Deposits", 110.0, 225.0),
        ("46.520.594", 330.0, 225.0),
        // Nearly at the line, and near the next one.
        ("1,000,000", 428.0, 225.0),
        ("38,236,714", 530.0, 225.0),
        (">[Advance", 110.0, 250.0),
        ("7,455,380", 330.0, 250.0),
        ("2,000,000", 428.0, 250.0),
        ("4,503,376", 530.0, 250.0),
        (">Total", 110.0, 275.0),
        ("53,975,974", 330.0, 275.0),
        ("3,000,000", 428.0, 275.0),
        ("42,740,090", 530.0, 275.0),
    ];

    #[test]
    fn a_table_with_lines_is_one_table() {
        let lines = [
            [100.0, 110.0, 104.0, 290.0],
            [310.0, 110.0, 314.0, 290.0],
            [514.0, 110.0, 518.0, 290.0],
            [640.0, 110.0, 644.0, 290.0],
            [100.0, 110.0, 644.0, 114.0],
            [100.0, 175.0, 644.0, 179.0],
            [100.0, 287.0, 644.0, 291.0],
        ];

        assert_eq!(
            text_of(&words(PAGE), 800.0, &lines),
            "| Particulars | Asat 2082 |  | Asat 2081 |\n| --- | ---: | ---: | ---: |\n\
             | Current |  |  |  |\n| Deposits | 46,520,594 | 1,000,000 | 38,236,714 |\n\
             | Advance | 7,455,380 | 2,000,000 | 4,503,376 |\n\
             | Total | 53,975,974 | 3,000,000 | 42,740,090 |"
        );
    }

    #[test]
    fn what_a_group_of_rows_is_called_does_not_end_the_table() {
        let mut page: Vec<_> = PAGE
            .iter()
            .filter(|(.., left, _)| *left != 428.0)
            .copied()
            .collect();

        page.extend([
            (">Later", 110.0, 300.0),
            (">Loans", 110.0, 325.0),
            ("1,200,000", 330.0, 325.0),
            ("1,300,000", 530.0, 325.0),
        ]);

        let text = text_of(&words(&page), 800.0, &[]);

        assert_eq!(text.matches("---:").count(), 2, "{text}");
        assert!(
            text.starts_with("| Particulars | Asat 2082 | Asat 2081 |"),
            "{text}"
        );
        assert!(
            text.contains("| Current |  |  |\n") && text.contains("| Later |  |  |\n"),
            "{text}"
        );
    }

    #[test]
    fn what_is_above_a_table_is_written_before_it() {
        let mut page = PAGE.to_vec();

        // Read last, as is what comes after the table.
        page.extend([(">Movement", 300.0, 80.0), (">Notes", 110.0, 420.0)]);

        let text = text_of(&words(&page), 800.0, &[]);
        let at = |word: &str| text.find(word).unwrap();

        assert!(
            at("Movement") < at("Particulars") && at("Total") < at("Notes"),
            "{text}"
        );
    }

    #[test]
    fn a_frame_around_words_is_no_table() {
        let lines = [
            [100.0, 110.0, 104.0, 290.0],
            [640.0, 110.0, 644.0, 290.0],
            [100.0, 110.0, 644.0, 114.0],
            [100.0, 287.0, 644.0, 291.0],
        ];
        let text = text_of(
            &words(&[
                (">Important", 110.0, 150.0),
                ("notice", 200.0, 150.0),
                (">Closed", 110.0, 175.0),
            ]),
            800.0,
            &lines,
        );

        assert!(!text.contains('|'), "{text}");
    }
}

// endregion: --- Tests
