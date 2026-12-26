//! Spreadsheets (`.xlsx`, `.ods`), slides (`.pptx`, `.odp`) and texts (`.odt`) as Markdown, to
//! read: their words and values, without formulas, charts, pictures and looks.

use super::packed::{self, Token, attribute, plain, tokens};
use std::{collections::HashMap, fmt::Write as _};

/// Rows and columns of a sheet at most: more is no reading.
const MAX_ROWS: usize = 2000;
const MAX_COLUMNS: usize = 60;
/// Letters of Markdown at most.
const MAX_TEXT: usize = 8 * 1024 * 1024;

/// The file as Markdown, by the ending of its name; `None` when it is of another kind.
pub fn to_markdown(ending: &str, file: &[u8]) -> Option<Result<String, String>> {
    let read = match ending {
        "xlsx" | "xlsm" => workbook(file),
        "pptx" => slides(file),
        "odt" | "ods" | "odp" => open_document(file),
        _ => return None,
    };

    Some(read.and_then(|text| {
        if text.len() > MAX_TEXT {
            Err("it is too large".to_owned())
        } else {
            Ok(text)
        }
    }))
}

/// A cell or a line cannot have line ends, nor what would end it.
fn cell(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('\\', "\\\\")
        .replace('|', "\\|")
}

fn table(rows: &[Vec<String>]) -> String {
    let last = rows
        .iter()
        .rposition(|row| row.iter().any(|cell| !cell.is_empty()));
    let rows = &rows[..last.map_or(0, |last| last + 1)];
    let columns = rows
        .iter()
        .filter_map(|row| row.iter().rposition(|cell| !cell.is_empty()))
        .max()
        .map_or(0, |last| last + 1);
    let mut out = String::new();

    if columns == 0 {
        return out;
    }

    for (at, row) in rows.iter().enumerate() {
        out.push('|');

        for column in 0..columns {
            let _ = write!(out, " {} |", row.get(column).map_or("", String::as_str));
        }

        out.push('\n');

        if at == 0 {
            out.push('|');
            out.push_str(&" --- |".repeat(columns));
            out.push('\n');
        }
    }

    out.push('\n');
    out
}

// region:    --- Spreadsheets

fn workbook(file: &[u8]) -> Result<String, String> {
    let book = packed::text(file, "xl/workbook.xml")?.ok_or("it is no spreadsheet")?;
    let links: HashMap<String, String> = packed::text(file, "xl/_rels/workbook.xml.rels")?
        .map(|text| {
            tokens(&text)
                .filter_map(|token| match token {
                    Token::Open("Relationship", about) => {
                        Some((attribute(about, "Id")?, attribute(about, "Target")?))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let words = packed::text(file, "xl/sharedStrings.xml")?
        .map(|text| shared(&text))
        .unwrap_or_default();
    let dates = packed::text(file, "xl/styles.xml")?
        .map(|text| date_styles(&text))
        .unwrap_or_default();
    let mut out = String::new();

    for token in tokens(&book) {
        let Token::Open("sheet", about) = token else {
            continue;
        };
        let name = attribute(about, "name").unwrap_or_default();
        // `sheetId` ends the same: this is the one with a prefix.
        let Some(path) = about
            .split_whitespace()
            .find_map(|part| part.strip_prefix("r:id="))
            .and_then(|id| links.get(id.trim_matches(['"', '\''])))
        else {
            continue;
        };
        let path = match path.strip_prefix('/') {
            Some(whole) => whole.to_owned(),
            None => format!("xl/{path}"),
        };

        if let Some(sheet) = packed::text(file, &path)? {
            let _ = write!(out, "## {}\n\n", cell(&name));
            out.push_str(&table(&rows(&sheet, &words, &dates)));
        }
    }

    Ok(out)
}

/// The words that cells point to.
fn shared(xml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut takes, mut sounds) = (false, false);

    for token in tokens(xml) {
        match token {
            Token::Open("si", _) => out.push(String::new()),
            Token::Open("rPh", _) => sounds = true,
            Token::Close("rPh") => sounds = false,
            Token::Open("t", _) => takes = !sounds,
            Token::Close("t") => takes = false,
            Token::Text(text) if takes => {
                if let Some(last) = out.last_mut() {
                    last.push_str(&plain(text));
                }
            }
            _ => {}
        }
    }

    out
}

/// Which of the looks of cells show a number as a day.
fn date_styles(xml: &str) -> Vec<bool> {
    let mut own = HashMap::new();
    let mut out = Vec::new();
    let mut inside = false;

    for token in tokens(xml) {
        match token {
            Token::Open("numFmt", about) => {
                if let (Some(id), Some(code)) =
                    (attribute(about, "numFmtId"), attribute(about, "formatCode"))
                {
                    // Not the words and the color in it.
                    let mut quoted = false;
                    let bare: String = code
                        .chars()
                        .filter(|c| {
                            quoted ^= matches!(c, '"' | '[' | ']');
                            !quoted
                        })
                        .collect();

                    own.insert(id, bare.contains(['y', 'Y', 'd', 'D']));
                }
            }
            Token::Open("cellXfs", _) => inside = true,
            Token::Close("cellXfs") => inside = false,
            Token::Open("xf", about) if inside => {
                let id = attribute(about, "numFmtId").unwrap_or_default();

                out.push(
                    own.get(&id)
                        .copied()
                        .unwrap_or(matches!(id.as_str(), "14" | "15" | "16" | "17" | "22")),
                );
            }
            _ => {}
        }
    }

    out
}

fn rows(xml: &str, words: &[String], dates: &[bool]) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut at = 0;
    let (mut kind, mut style) = (String::new(), 0);
    let (mut value, mut takes) = (String::new(), false);

    for token in tokens(xml) {
        match token {
            Token::Open("row", _) => {
                if out.len() == MAX_ROWS {
                    out.push(vec!["\u{2026}".to_owned()]);
                    break;
                }

                out.push(Vec::new());
                at = 0;
            }
            Token::Open("c", about) => {
                at = attribute(about, "r")
                    .and_then(|name| column(&name))
                    .unwrap_or(at);
                kind = attribute(about, "t").unwrap_or_default();
                style = attribute(about, "s")
                    .and_then(|style| style.parse().ok())
                    .unwrap_or(0);
                value.clear();
            }
            Token::Open("v" | "t", _) => takes = true,
            Token::Close("v" | "t") => takes = false,
            Token::Text(text) if takes => value.push_str(&plain(text)),
            Token::Close("c") => {
                let shown = match kind.as_str() {
                    "s" => value
                        .parse()
                        .ok()
                        .and_then(|at: usize| words.get(at).cloned())
                        .unwrap_or_default(),
                    "b" => if value == "1" { "TRUE" } else { "FALSE" }.to_owned(),
                    "" | "n" => value.parse().map_or_else(
                        |_| value.clone(),
                        |number: f64| {
                            if dates.get(style) == Some(&true) {
                                day(number)
                            } else {
                                short(number)
                            }
                        },
                    ),
                    _ => value.clone(),
                };

                if let Some(row) = out.last_mut().filter(|_| at < MAX_COLUMNS) {
                    if row.len() <= at {
                        row.resize(at + 1, String::new());
                    }

                    row[at] = cell(&shown);
                }

                at += 1;
            }
            _ => {}
        }
    }

    out
}

/// `AB12` is in column 27.
fn column(name: &str) -> Option<usize> {
    name.bytes()
        .take_while(u8::is_ascii_uppercase)
        .try_fold(0_usize, |sum, letter| {
            sum.checked_mul(26)?
                .checked_add(usize::from(letter - b'A') + 1)
        })?
        .checked_sub(1)
}

/// A number without what comes from counting in twos: 0.1 + 0.2 is 0.3.
fn short(number: f64) -> String {
    let rounded: f64 = format!("{number:.12e}").parse().unwrap_or(number);

    rounded.to_string()
}

/// Days since the end of 1899 as a date, with the time when there is one.
fn day(number: f64) -> String {
    if !(1.0..2_958_466.0).contains(&number) {
        return short(number);
    }

    // The 29th of February 1900 never was, but Excel counts it.
    let days = number.floor() as i64 - i64::from(number >= 60.0);
    let minutes = ((number.fract() * 1440.0).round() as i64).min(1439);
    // Days since 1 March of the year 0; years begin in March, so that a leap day is the last.
    let days = days - 1 + 693_901;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    let mut out = format!("{year:04}-{month:02}-{date:02}");

    if minutes > 0 {
        let _ = write!(out, " {:02}:{:02}", minutes / 60, minutes % 60);
    }

    out
}

// endregion: --- Spreadsheets

fn slides(file: &[u8]) -> Result<String, String> {
    let mut numbers: Vec<u32> = packed::names(file)?
        .iter()
        .filter_map(|name| {
            name.strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?
                .parse()
                .ok()
        })
        .collect();

    if numbers.is_empty() {
        return Err("there are no slides in it".to_owned());
    }

    numbers.sort_unstable();

    let mut out = String::new();

    for (at, number) in numbers.iter().enumerate() {
        let Some(slide) = packed::text(file, &format!("ppt/slides/slide{number}.xml"))? else {
            continue;
        };
        let mut lines = vec![String::new()];
        let mut takes = false;

        for token in tokens(&slide) {
            match token {
                Token::Open("p", _) => lines.push(String::new()),
                Token::Open("br", _) => lines.push(String::new()),
                Token::Open("t", _) => takes = true,
                Token::Close("t") => takes = false,
                Token::Text(text) if takes => {
                    if let Some(line) = lines.last_mut() {
                        line.push_str(&plain(text));
                    }
                }
                _ => {}
            }
        }

        let _ = write!(out, "## Slide {}\n\n", at + 1);

        for line in lines.iter().filter(|line| !line.trim().is_empty()) {
            let _ = write!(out, "{}\n\n", line.trim());
        }
    }

    Ok(out)
}

/// LibreOffice's own files: the words, headings, lists and tables.
fn open_document(file: &[u8]) -> Result<String, String> {
    let xml = packed::text(file, "content.xml")?.ok_or("it is no office document")?;
    // Tables in a text have names that nobody gave them.
    let sheets = xml.contains("<office:spreadsheet");
    let mut out = String::new();
    let mut line = String::new();
    // Rows of the table that is open, and how often the row and the cell are there.
    let mut table_of: Option<Vec<Vec<String>>> = None;
    let mut again = 1;
    let (mut depth, mut level, mut skip) = (0_usize, 0, 0_u32);
    let repeated = |about: &str, name: &str| {
        attribute(about, name)
            .and_then(|many| many.parse::<usize>().ok())
            .unwrap_or(1)
    };

    for token in tokens(&xml) {
        match token {
            Token::Open("annotation" | "tracked-changes", _) => skip += 1,
            Token::Close("annotation" | "tracked-changes") => skip = skip.saturating_sub(1),
            _ if skip > 0 => {}
            Token::Open("table", about) => {
                if let Some(name) = attribute(about, "name").filter(|_| sheets) {
                    let _ = write!(out, "## {}\n\n", cell(&name));
                }

                table_of = Some(Vec::new());
            }
            Token::Close("table") => out.push_str(&table(&table_of.take().unwrap_or_default())),
            Token::Open("table-row", _) => {
                if let Some(rows) = table_of.as_mut().filter(|rows| rows.len() < MAX_ROWS) {
                    rows.push(Vec::new());
                }
            }
            Token::Open("table-cell" | "covered-table-cell", about) => {
                again = repeated(about, "number-columns-repeated");
                line.clear();
            }
            Token::Close("table-cell" | "covered-table-cell") => {
                if let Some(row) = table_of.as_mut().and_then(|rows| rows.last_mut()) {
                    for _ in 0..again.min(MAX_COLUMNS.saturating_sub(row.len())) {
                        row.push(cell(&line));
                    }
                }

                line.clear();
            }
            Token::Open("list", _) => depth += 1,
            Token::Close("list") => {
                depth = depth.saturating_sub(1);

                if depth == 0 {
                    out.push('\n');
                }
            }
            Token::Open("h", about) => level = repeated(about, "outline-level").clamp(1, 6),
            Token::Open("page", _) => out.push_str("---\n\n"),
            Token::Open("s", about) => line.push_str(&" ".repeat(repeated(about, "c").min(20))),
            Token::Open("tab" | "line-break", _) => line.push(' '),
            Token::Text(text) => line.push_str(&plain(text)),
            Token::Close("p" | "h") if table_of.is_some() => line.push(' '),
            Token::Close(name @ ("p" | "h")) => {
                let text = line.trim();

                if !text.is_empty() {
                    if name == "h" {
                        let _ = write!(out, "{} {text}\n\n", "#".repeat(level));
                    } else if depth > 0 {
                        let _ = writeln!(out, "{}- {text}", "  ".repeat(depth - 1));
                    } else {
                        let _ = write!(out, "{text}\n\n");
                    }
                }

                line.clear();
            }
            _ => {}
        }
    }

    Ok(out)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_have_their_values() {
        let words = shared(
            "<si><t>Tea</t></si><si><r><t>Ri</t></r><r><t>ce &amp;</t></r><rPh><t>x</t></rPh></si>",
        );
        let dates = date_styles(
            "<numFmts><numFmt numFmtId='164' formatCode='[Red]\"day\" 0'/><numFmt numFmtId='165' formatCode='yyyy\\-mm'/></numFmts>\
             <cellStyleXfs><xf numFmtId='14'/></cellStyleXfs><cellXfs><xf numFmtId='0'/><xf numFmtId='14'/><xf numFmtId='164'/><xf numFmtId='165'/></cellXfs>",
        );

        assert_eq!(words, ["Tea", "Rice &"]);
        assert_eq!(dates, [false, true, false, true]);

        let found = rows(
            "<row><c r='A1' t='s'><v>1</v></c><c r='C1'><f>A1</f><v>0.30000000000000004</v></c></row>\
             <row><c r='B2' s='1'><v>46016.5</v></c><c t='b'><v>1</v></c><c t='inlineStr'><is><t>a|b</t></is></c></row>",
            &words,
            &dates,
        );

        assert_eq!(found[0], ["Rice &", "", "0.3"]);
        assert_eq!(found[1], ["", "2025-12-25 12:00", "TRUE", "a\\|b"]);
        assert_eq!(
            table(&found[..1]),
            "| Rice & |  | 0.3 |\n| --- | --- | --- |\n\n"
        );
    }

    #[test]
    fn days_are_dates() {
        assert_eq!(day(1.0), "1900-01-01");
        assert_eq!(day(61.0), "1900-03-01");
        assert_eq!(day(45351.0), "2024-02-29");
        assert_eq!(day(45658.0), "2025-01-01");
        assert_eq!(day(0.5), "0.5");
        assert_eq!(column("AB12"), Some(27));
        assert_eq!(column("12"), None);
    }

    #[test]
    fn other_kinds_are_left() {
        assert!(to_markdown("exe", b"").is_none());
        assert!(to_markdown("xlsx", b"hello").unwrap().is_err());
    }
}

// endregion: --- Tests
