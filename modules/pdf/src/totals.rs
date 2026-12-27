//! Do the sums of a table fit? What was read of a page is checked with the page's own totals: a row that says
//! it is one is what the rows above it add up to, and a column is often what those before it make. No number
//! is changed here: what does not fit is said, with the one that would.

use crate::amounts::{Style, WHOLE, digit, is_amount, is_local, is_nothing};
use serde::Serialize;

/// Words of a row that is a total, in small letters.
const TOTAL: &[&str] = &[
    "total",
    "sum",
    "subtotal",
    "sub-total",
    "net",
    "amount due",
    "balance due",
    "closing balance",
    "gesamt",
    "summe",
    "somme",
    "suma",
    "totale",
    "totaal",
    "totalt",
    "toplam",
    "jumlah",
    "итого",
    "всего",
    "合计",
    "总计",
    "合計",
    "합계",
    "المجموع",
    "الإجمالي",
    "जम्मा",
    "कुल",
    "योग",
    "মোট",
];
/// The same, where the end of a time is meant.
const AT_THE_END: &[&str] = &["at the end", "at end", "closing", "carried forward"];
/// What such a row says is taken away, also without a minus.
const LESS: &[&str] = &[
    "less",
    "discount",
    "deduct",
    "minus",
    "rabatt",
    "remise",
    "descuento",
    "घटाउ",
    "छुट",
];
/// A row that is what is left: costs are taken away from what comes in, and mostly no minus says so.
const RESULT: &[&str] = &[
    "profit",
    "loss",
    "surplus",
    "deficit",
    "gewinn",
    "bénéfice",
    "beneficio",
    "नाफा",
    "नोक्सान",
];
/// Heads of columns that say where to read more.
const REFERENCE: &[&str] = &["note", "schedule", "annex", "ref", "अनुस", "टिप्पणी"];
/// Digits that look like each other when they are read.
const ALIKE: &[(char, char)] = &[
    ('0', '6'),
    ('0', '8'),
    ('0', '9'),
    ('1', '4'),
    ('1', '7'),
    ('2', '7'),
    ('3', '5'),
    ('3', '8'),
    ('3', '9'),
    ('4', '9'),
    ('5', '6'),
    ('5', '8'),
    ('5', '9'),
    ('6', '8'),
    ('8', '9'),
];
/// The same for digits of Devanagari.
const LOCAL_ALIKE: &[(char, char)] = &[
    ('0', '1'),
    ('0', '9'),
    ('1', '9'),
    ('2', '3'),
    ('3', '6'),
    ('4', '5'),
    ('6', '9'),
    ('7', '9'),
];

/// A number that would make it fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Guess {
    /// Rows under the head of the table, from 0.
    pub row: usize,
    pub column: usize,
    /// What is there now.
    pub was: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub table: usize,
    pub row: usize,
    pub column: usize,
    pub fits: bool,
    /// What the row and the column are called.
    pub name: String,
    pub of: String,
    /// What is printed, what it should be, and how far they are from each other.
    pub printed: String,
    pub sum: String,
    pub off: String,
    /// From the other columns, and not from the rows above.
    pub is_across: bool,
    pub guess: Option<Guess>,
}

struct Table {
    head: Vec<String>,
    rows: Vec<Vec<String>>,
    styles: Vec<Style>,
    values: Vec<Vec<Option<i128>>>,
}

/// One that does not fit, or fits, before it is said.
struct Found {
    row: usize,
    column: usize,
    sum: i128,
    fits: bool,
    is_across: bool,
    /// Any of these alone would make it fit.
    could: Vec<(usize, usize, i128)>,
}

// ---- The tables of a text ----------------------------------------------------------------------

/// The cells of a row as they are written, with what stands before a `|` or a `$` in them.
fn written(line: &str) -> Option<Vec<String>> {
    let line = line.trim().strip_prefix('|')?;
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut out = vec![String::new()];
    let mut is_kept = false;

    for c in line.chars() {
        match out.last_mut() {
            Some(cell) if c != '|' || is_kept => cell.push(c),
            _ => out.push(String::new()),
        }

        is_kept = c == '\\' && !is_kept;
    }

    Some(out.iter().map(|cell| cell.trim().to_owned()).collect())
}

fn cells(line: &str) -> Option<Vec<String>> {
    let plain = |cell: &String| {
        let mut is_kept = false;

        cell.chars()
            .filter(|&c| {
                is_kept = c == '\\' && !is_kept;
                !is_kept
            })
            .collect()
    };

    Some(written(line)?.iter().map(plain).collect())
}

fn is_rule(line: &str) -> bool {
    line.contains("--") && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// Where the tables are: the line of the head, and the one after the last.
fn places(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;

    while at + 1 < lines.len() {
        if lines[at].trim_start().starts_with('|') && is_rule(lines[at + 1]) {
            let end = (at + 2..lines.len())
                .find(|&line| !lines[line].trim_start().starts_with('|'))
                .unwrap_or(lines.len());

            out.push((at, end));
            at = end;
        } else {
            at += 1;
        }
    }

    out
}

impl Table {
    fn new(lines: &[&str]) -> Option<Self> {
        let head = cells(lines.first()?)?;
        let mut rows: Vec<Vec<String>> = lines
            .iter()
            .skip(2)
            .filter_map(|line| cells(line))
            .collect();

        for row in &mut rows {
            row.resize(head.len(), String::new());
        }

        let styles: Vec<Style> = (0..head.len())
            .map(|column| Style::of(rows.iter().map(|row| row[column].as_str())))
            .collect();
        let values = rows
            .iter()
            .map(|row| {
                row.iter()
                    .zip(&styles)
                    .map(|(cell, style)| style.read(cell))
                    .collect()
            })
            .collect();

        Some(Self {
            head,
            rows,
            styles,
            values,
        })
    }

    /// The words of a row: what is in it before its first number.
    fn label(&self, row: usize) -> String {
        let words: Vec<&str> = self.rows[row]
            .iter()
            .zip(&self.values[row])
            .take_while(|(_, value)| value.is_none())
            .map(|(cell, _)| cell.as_str())
            .filter(|cell| !cell.is_empty() && !is_nothing(cell))
            .collect();

        words.join(" ")
    }

    /// Nothing but words: it names what is under it.
    fn is_section(&self, row: usize) -> bool {
        // A number that was not read well is not nothing.
        let has_digits = self.rows[row]
            .iter()
            .skip(1)
            .any(|cell| cell.contains(char::is_numeric));

        !has_digits && !self.label(row).is_empty() && self.values[row].iter().all(Option::is_none)
    }

    fn is_total(&self, row: usize) -> bool {
        let label = self.label(row).to_lowercase();

        if label.is_empty() {
            return self.rows[row].iter().any(|cell| is_amount(cell));
        }

        // A whole word where words have spaces: "net", not "network".
        let has = |word: &&str| {
            label.match_indices(word).any(|(at, word)| {
                !word.is_ascii()
                    || !label[..at].ends_with(char::is_alphanumeric)
                        && !label[at + word.len()..].starts_with(char::is_alphanumeric)
            })
        };

        TOTAL.iter().chain(AT_THE_END).any(has)
    }

    fn is_less(&self, row: usize) -> bool {
        let label = self.label(row).to_lowercase();

        LESS.iter().any(|word| label.starts_with(word))
    }

    fn is_result(&self, row: usize) -> bool {
        let label = self.label(row).to_lowercase();

        RESULT.iter().any(|word| label.contains(word))
    }

    /// Numbers of notes: nobody adds them up.
    fn is_reference(&self, column: usize) -> bool {
        let head = self.head[column].to_lowercase();

        REFERENCE.iter().any(|word| head.starts_with(word))
    }

    // ---- Down a column -------------------------------------------------------------------------

    fn down(&self, column: usize) -> Vec<Found> {
        /// What is still to be added up.
        struct Item {
            /// `None`: a sum that was made here.
            row: usize,
            value: i128,
            is_sum: bool,
        }

        if self.is_reference(column) {
            return Vec::new();
        }

        let mut items: Vec<Item> = Vec::new();
        let mut section = 0;
        // Under a result nobody can say which rows a total is of.
        let mut has_result = false;
        // Here something was written that is no number.
        let mut lost: Vec<usize> = Vec::new();
        let mut out = Vec::new();

        for row in 0..self.rows.len() {
            if self.is_section(row) {
                section = items.len();
                lost.clear();
                continue;
            }

            let cell = &self.rows[row][column];
            let is_total = self.is_total(row);
            let Some(value) = self.values[row][column] else {
                // A cell with nothing in it can be right, when others have nothing there too.
                let is_lost = if cell.is_empty() {
                    !is_total && self.values[row].iter().flatten().count() > 0
                } else {
                    !is_nothing(cell)
                };

                if is_lost {
                    lost.push(row);
                }

                continue;
            };

            let is_result = self.is_result(row);

            has_result |= is_result;

            // The first of them without all others.
            let left = (0..items.len().saturating_sub(1)).rev().find(|&from| {
                is_result
                    && items[from].value
                        - items[from + 1..]
                            .iter()
                            .map(|item| item.value.abs())
                            .sum::<i128>()
                        == value
            });

            if !is_total && left.is_none() {
                let value = if self.is_less(row) {
                    -value.abs()
                } else {
                    value
                };

                items.push(Item {
                    row,
                    value,
                    is_sum: false,
                });
                continue;
            }

            let sum = |from: usize| items[from..].iter().map(|item| item.value).sum::<i128>();
            // Numbers in thousands are often one off, as each was rounded.
            let is_near = |from: usize| {
                let off = (sum(from) - value).abs();

                off == 0 || off <= WHOLE && items.len() - from > 2 && value.abs() > 1_000 * WHOLE
            };
            let fitting = left
                .into_iter()
                .chain((0..items.len()).rev().filter(|&from| sum(from) == value))
                .chain((0..items.len()).rev().filter(|&from| is_near(from)))
                .next();
            let from = fitting.or_else(|| {
                [section, 0]
                    .into_iter()
                    .filter(|&from| items.len().saturating_sub(from) + lost.len() > 1)
                    .min_by_key(|&from| (sum(from) - value).abs())
            });
            let Some(from) = from else {
                items.push(Item {
                    row,
                    value,
                    is_sum: true,
                });
                section = items.len();
                lost.clear();
                continue;
            };
            let fits = fitting.is_some();

            // Only its name may be what was not read.
            if !fits && self.label(row).is_empty() && !self.is_alike(row, column, sum(from)) {
                items.push(Item {
                    row,
                    value,
                    is_sum: false,
                });
                continue;
            }

            let sum = if left == Some(from) { value } else { sum(from) };
            let mut kept = value;

            // A sum of one is no check, and nothing can be said when several of its numbers were not read or when some of
            // them may be costs.
            if if fits {
                items.len() - from > 1
            } else {
                lost.len() < 2 && !is_result && (!has_result || self.is_alike(row, column, sum))
            } {
                let mut could = Vec::new();

                if !fits {
                    if let [row] = lost[..] {
                        could.push((row, column, value - sum));
                    } else if lost.is_empty() {
                        could.push((row, column, sum));
                        could.extend(items[from..].iter().filter(|item| !item.is_sum).map(
                            |item| {
                                let new = item.value + value - sum;
                                let is_turned = self.values[item.row][column] != Some(item.value);

                                (item.row, column, if is_turned { -new } else { new })
                            },
                        ));
                    }

                    // What is under it is added to what was meant.
                    if self.is_alike(row, column, sum) {
                        kept = sum;
                    }
                }

                out.push(Found {
                    row,
                    column,
                    sum,
                    fits,
                    is_across: false,
                    could,
                });
            }

            items.truncate(from);
            items.push(Item {
                row,
                value: kept,
                is_sum: true,
            });
            section = items.len();
            lost.clear();
        }

        out
    }

    // ---- Along a row ---------------------------------------------------------------------------

    /// `column` is what the ones before it make, in most rows.
    fn along(&self, column: usize) -> Vec<Found> {
        type Way = (Vec<usize>, fn(&[i128]) -> Option<i128>);

        let numbers: Vec<usize> = (0..column)
            .filter(|&column| {
                self.values
                    .iter()
                    .filter(|row| row[column].is_some())
                    .count()
                    > 2
            })
            .collect();
        let add: fn(&[i128]) -> Option<i128> = |all| Some(all.iter().sum());
        let mut ways: Vec<Way> = (0..numbers.len().saturating_sub(1))
            .map(|from| (numbers[from..].to_vec(), add))
            .collect();

        for (index, &one) in numbers.iter().enumerate() {
            for &two in &numbers[index + 1..] {
                ways.push((vec![one, two], add));
                ways.push((vec![one, two], |all| Some(all[0] - all[1])));
                ways.push((vec![one, two], |all| {
                    all[0].checked_mul(all[1]).map(|product| product / WHOLE)
                }));
            }
        }

        // Each row that has all of them, and how far it is off.
        let rows_of = |(from, make): &Way| -> Vec<(usize, i128, i128)> {
            self.values
                .iter()
                .enumerate()
                .filter_map(|(row, values)| {
                    let given: Vec<i128> = from
                        .iter()
                        .map(|&column| values[column])
                        .collect::<Option<_>>()?;
                    let value = values[column]?;

                    (given.iter().filter(|value| **value != 0).count() > 1)
                        .then(|| make(&given))
                        .flatten()
                        .map(|made| (row, made, made - value))
                })
                .collect()
        };
        // Of a price with cents times a number, not more than one is seen.
        let fits = |off: i128| off.abs() <= WHOLE / 100;
        let best = ways
            .iter()
            .map(|way| {
                let rows = rows_of(way);
                let good = rows.iter().filter(|(.., off)| fits(*off)).count();

                (way, rows, good)
            })
            .filter(|(_, rows, good)| *good > 2 && good * 3 >= rows.len() * 2)
            .max_by_key(|(.., good)| *good);
        let Some(((from, make), rows, _)) = best else {
            return Vec::new();
        };

        rows.into_iter()
            .map(|(row, sum, off)| {
                let is_right = fits(off);
                let mut could = Vec::new();

                if !is_right {
                    could.push((row, column, sum));

                    // How far each of them has to go.
                    let given: Vec<i128> =
                        from.iter().filter_map(|&at| self.values[row][at]).collect();

                    for (index, &at) in from.iter().enumerate() {
                        // The other one of a product.
                        let part = (given.len() == 2)
                            .then(|| {
                                (self.values[row][column]? * WHOLE).checked_div(given[1 - index])
                            })
                            .flatten();

                        for new in [Some(given[index] - off), Some(given[index] + off), part]
                            .into_iter()
                            .flatten()
                        {
                            let mut other = given.clone();

                            other[index] = new;

                            if make(&other) == self.values[row][column] {
                                could.push((row, at, new));
                                break;
                            }
                        }
                    }
                }

                Found {
                    row,
                    column,
                    sum,
                    fits: is_right,
                    is_across: true,
                    could,
                }
            })
            .collect()
    }

    // ---- What it should be ---------------------------------------------------------------------

    /// One digit was read as another that looks like it.
    fn is_alike(&self, row: usize, column: usize, new: i128) -> bool {
        let digits = |text: &str| -> String { text.chars().filter_map(digit).collect() };
        let text = &self.rows[row][column];
        let old = digits(text);
        let Some(value) = self.values[row][column] else {
            return true;
        };
        let new_text = digits(&self.styles[column].write(new, &self.rows[row][column]));

        if (new < 0) != (value < 0) {
            return new == -value;
        }

        if self.is_dollar(row, column, new) {
            return true;
        }

        let pairs = if is_local(text) { LOCAL_ALIKE } else { ALIKE };
        let mut other = old
            .chars()
            .zip(new_text.chars())
            .filter(|(one, two)| one != two);

        old.len() == new_text.len()
            && other
                .next()
                .is_some_and(|(one, two)| pairs.contains(&(one.min(two), one.max(two))))
            && other.next().is_none()
    }

    /// A 5 was read as a dollar.
    fn is_dollar(&self, row: usize, column: usize, new: i128) -> bool {
        let digits = |text: &str| -> String { text.chars().filter_map(digit).collect() };
        let text = &self.rows[row][column];

        text.contains('$')
            && format!("5{}", digits(text)) == digits(&self.styles[column].write(new, text))
    }

    fn checks(&self, table: usize) -> Vec<Check> {
        let found: Vec<Found> = (0..self.head.len())
            .flat_map(|column| self.down(column).into_iter().chain(self.along(column)))
            .collect();
        let wrong: Vec<&Found> = found.iter().filter(|found| !found.fits).collect();
        // A number that fits here and there is right.
        let is_good = |row: usize, column: usize| {
            found.iter().any(|found| {
                found.fits && found.row == row && (found.column == column || found.is_across)
            })
        };

        found
            .iter()
            .map(|one| {
                let twice = one.could.iter().find(|could| {
                    wrong
                        .iter()
                        .filter(|other| other.could.contains(could))
                        .count()
                        > 1
                });
                let dollar = || {
                    one.could
                        .iter()
                        .find(|&&(row, column, new)| self.is_dollar(row, column, new))
                };
                let alike = || {
                    let mut all = one.could.iter().filter(|&&(row, column, new)| {
                        !is_good(row, column) && self.is_alike(row, column, new)
                    });

                    all.next().filter(|_| all.next().is_none())
                };
                let text = |value: i128, row: usize, column: usize| {
                    let like = &self.rows[row][column];
                    let like = if like.is_empty() {
                        &self.rows[one.row][one.column]
                    } else {
                        like
                    };

                    self.styles[column].write(value, like)
                };
                let value = self.values[one.row][one.column].unwrap_or_default();

                Check {
                    table,
                    row: one.row,
                    column: one.column,
                    fits: one.fits,
                    name: self.label(one.row),
                    of: self.head[one.column].clone(),
                    printed: self.rows[one.row][one.column].clone(),
                    sum: text(one.sum, one.row, one.column),
                    off: self.styles[one.column].write((one.sum - value).abs(), ""),
                    is_across: one.is_across,
                    guess: twice
                        .or_else(dollar)
                        .or_else(alike)
                        .map(|&(row, column, new)| Guess {
                            row,
                            column,
                            was: self.rows[row][column].clone(),
                            text: text(new, row, column),
                        }),
                }
            })
            .collect()
    }
}

/// Every sum in the tables of a text, whether it fits or not.
pub fn check(text: &str) -> Vec<Check> {
    let lines: Vec<&str> = text.lines().collect();

    places(&lines)
        .into_iter()
        .enumerate()
        .filter_map(|(index, (from, to))| Some((index, Table::new(&lines[from..to])?)))
        .flat_map(|(index, table)| table.checks(index))
        .collect()
}

/// The text with another number in one cell of a table.
pub fn put(text: &str, table: usize, row: usize, column: usize, new: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let place = places(&lines)
        .get(table)
        .map(|(from, to)| (from + 2 + row, *to))
        .filter(|(line, to)| line < to);
    let Some((at, _)) = place else {
        return text.to_owned();
    };
    let mut out: Vec<String> = lines.iter().map(|&line| line.to_owned()).collect();

    if let Some(mut row) = written(lines[at]).filter(|row| column < row.len()) {
        new.clone_into(&mut row[column]);
        out[at] = format!("| {} |", row.join(" | "));
    }

    out.join("\n")
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_is_what_is_left_of_the_income() {
        let text = "| Details | Note | 2025 |\n| --- | ---: | ---: |\n| Sales | 21 | 9,381,829,169 |\n\
            | Cost | 22 | 6,697,119,642 |\n| Trade cost | 23 | 1,629,203,196 |\n| Total profit | | 1,055,506,331 |\n\
            | Other income | 24 | 77,361,672 |\n| Total operating profit | | 1,132,868,003 |";
        let found = check(text);

        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|check| check.fits && check.column == 2));

        // One of its numbers is wrong or a cost: that is not known.
        assert!(
            check(&text.replace("1,055,506,331", "1,055,506,999"))
                .iter()
                .all(|check| check.fits)
        );
    }

    #[test]
    fn what_is_under_a_result_is_no_sum_of_all_rows() {
        let text = "| Details | 2025 |\n| --- | ---: |\n| Sales | 9,381,829,169 |\n| Cost | 8,326,322,838 |\n\
            | Profit | 1,055,506,331 |\n| Tax | 992,257,903 |\n| Total comprehensive income | 63,248,428 |";

        assert!(check(text).iter().all(|check| check.fits));
    }

    #[test]
    fn a_row_without_a_name_is_a_total_when_it_nearly_fits() {
        let table = |last: &str| {
            format!(
                "| Name | Amount |\n| --- | ---: |\n| Rice | 12,500 |\n| Tea | 5,000 |\n|  | {last} |"
            )
        };

        assert!(check(&table("17,500"))[0].fits);
        assert!(!check(&table("17,800"))[0].fits);
        assert!(check(&table("90,250")).is_empty());
    }

    #[test]
    fn a_digit_of_devanagari_that_was_read_wrong_is_found() {
        let text = "| विवरण | रकम |\n| --- | ---: |\n| चामल | १२,१०० |\n| चिया | ५,२९० |\n| जम्मा | १८,१९० |";
        let found = check(text);

        assert_eq!(
            found[0].guess.as_ref().map(|guess| guess.text.as_str()),
            Some("१२,९००")
        );
    }

    #[test]
    fn nothing_is_said_when_several_numbers_were_not_read() {
        let table = |one: &str| {
            format!(
                "| Name | Amount |\n| --- | ---: |\n| Rice | {one} |\n| Tea | १,३%८ |\n| Salt | 5,000 |\n| Oil | 7,000 |\n| Total | 20,000 |"
            )
        };

        assert!(check(&table("१,३८१,८ २१,")).is_empty());
    }

    const ASSETS: &str = "Other assets\n\n| Particulars | 2082 | 2081 |\n| --- | --- | --- |\n\
        | Non-Current |  |  |\n| Deposits | 46,520,594 | 38,236,714 |\n\
        | Advance to companies | 1,653,445,668 | 1,695,186,585 |\n\
        | Less: Allowance | (85,000,000) | (60,000,000) |\n\
        | Total (a) | 1,614,966,262 | 1,673,423,299 |\n| Current |  |  |\n\
        | Prepaid expenses | 3,417,156 | 2,630,325 |\n| Sundry deposits | 7,455,380 | 4,503,376 |\n\
        | Total (b) | 10,872,536 | 7,133,701 |\n| Total (a + b) | 1,625,838,798 | 1,680,557,000 |";

    fn wrong(text: &str) -> Vec<Check> {
        check(text)
            .into_iter()
            .filter(|check| !check.fits)
            .collect()
    }

    #[test]
    fn totals_of_parts_and_of_all_fit() {
        let all = check(ASSETS);

        assert_eq!(all.len(), 6);
        assert!(all.iter().all(|check| check.fits), "{all:?}");
    }

    #[test]
    fn a_digit_that_was_read_wrong_is_found() {
        let all = wrong(&ASSETS.replace("7,455,380", "7,485,380"));

        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(
            (all[0].name.as_str(), all[0].of.as_str()),
            ("Total (b)", "2082")
        );
        assert_eq!(
            (all[0].sum.as_str(), all[0].off.as_str()),
            ("10,902,536", "30,000")
        );

        let guess = all[0].guess.as_ref().unwrap();

        assert_eq!(
            (guess.was.as_str(), guess.text.as_str()),
            ("7,485,380", "7,455,380")
        );

        let better = put(
            &ASSETS.replace("7,455,380", "7,485,380"),
            0,
            guess.row,
            guess.column,
            &guess.text,
        );

        assert_eq!(better, ASSETS);
    }

    #[test]
    fn a_five_that_was_read_as_a_dollar_is_found() {
        let text = ASSETS
            .replace("38,236,714", "\\$ 8,236,714")
            .replace("1,673,423,299", "1,693,423,299");
        let text = text.replace("1,680,557,000", "1,700,557,000");
        let all = wrong(&text);

        assert_eq!(all[0].guess.as_ref().unwrap().text, "58,236,714", "{all:?}");
    }

    #[test]
    fn the_other_cells_stay_as_they_are() {
        let text = "| A \\| B | C |\n| --- | --- |\n| x \\| y | \\$ 5 |\n| z | 7 |";

        assert_eq!(cells("| x \\| y | \\$ 5 |").unwrap(), ["x | y", "$ 5"]);
        assert_eq!(put(text, 0, 1, 1, "8"), text.replace("| 7 |", "| 8 |"));
        assert_eq!(put(text, 0, 0, 1, "6"), text.replace("\\$ 5", "6"));
        assert_eq!(put(text, 0, 5, 1, "6"), text);
        assert_eq!(put(text, 1, 0, 1, "6"), text);
    }

    #[test]
    fn a_number_that_is_missing_is_known_from_the_total() {
        let all = wrong(&ASSETS.replace("| 3,417,156 |", "|  |"));

        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].guess.as_ref().unwrap().text, "3,417,156");
    }

    #[test]
    fn a_wrong_total_does_not_spoil_the_next_one() {
        let all = wrong(&ASSETS.replace("| 10,872,536", "| 70,872,536"));

        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].guess.as_ref().unwrap().text, "10,872,536");
    }

    #[test]
    fn columns_that_make_another_are_seen() {
        let text = "| Item | Price | Pieces | Amount |\n| --- | --- | --- | --- |\n\
            | Rice | 80.50 | 4 | 322.00 |\n| Tea | 250.00 | 2 | 500.00 |\n| Oil | 210.00 | 3 | 680.00 |\n\
            | Salt | 25.00 | 2 | 50.00 |\n| Total |  |  | 1,502.00 |";
        let all = wrong(text);

        assert_eq!(all.len(), 2, "{all:?}");
        // Both say the same.
        for check in &all {
            assert_eq!(check.guess.as_ref().unwrap().text, "630.00");
        }
    }

    #[test]
    fn a_wrong_part_of_a_product_is_found() {
        let text = "| Name | Face | Shares | Amount |\n| --- | --- | --- | --- |\n\
            | A | 100 | 106,025 | 10,602,500 |\n| B | 75 | 627,474 | 62,060,550 |\n\
            | C | 100 | 250,000 | 25,000,000 |\n| D | 100 | 21,500 | 2,150,000 |";
        let all = wrong(text);

        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].guess.as_ref().unwrap().text, "827,474");
    }

    #[test]
    fn one_off_from_rounding_fits() {
        let text = "| A | 2025 |\n| --- | --- |\n| One | 91,648,148 |\n| Two | 55,393,013 |\n\
            | Three | 49,094,813 |\n| Four | 53,975,037 |\n|  | 250,111,010 |";
        let all = check(text);

        assert!(all.len() == 1 && all[0].fits, "{all:?}");
    }

    #[test]
    fn words_and_other_numbers_are_left_alone() {
        for text in [
            "Nothing here",
            "| Name | Born |\n| --- | --- |\n| Sita | 1990 |\n| Hari | 1985 |",
            "| Network | Speed |\n| --- | --- |\n| Internet | 100 |\n| Network | 1,000 |\n| Netzwerk | 40 |",
        ] {
            assert_eq!(check(text), [], "{text}");
        }
    }
}

// endregion: --- Tests
