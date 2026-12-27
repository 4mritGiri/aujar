//! What a block looks like beyond what Markdown says: how wide a table's columns are, which of
//! its cells are one, how large a picture is. It is kept in a comment over the block, which
//! other programs do not show. Also what is done to a table's rows and columns.

use super::{blocks::Block, layout};
use serde::{Deserialize, Serialize};
use std::{fmt::Write as _, ops::Range};

const START: &str = "<!-- aujar ";
const END: &str = "-->";
/// A column's width in pixels, when it is set.
pub const WIDTHS: std::ops::RangeInclusive<u16> = 48..=1200;
/// What a new column gets beside others with a width.
pub const NEW_WIDTH: u16 = 140;
/// The narrowest a picture gets, in percent of the page.
pub const LEAST_SHARE: u8 = 10;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    /// As the program likes: text at the left, pictures in the middle.
    #[default]
    Auto,
    Left,
    Center,
    Right,
}

impl Align {
    fn word(self) -> &'static str {
        match self {
            Self::Auto => "",
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    fn of(word: &str) -> Self {
        match word {
            "left" => Self::Left,
            "center" => Self::Center,
            "right" => Self::Right,
            _ => Self::Auto,
        }
    }

    /// What is under a table's header: `:---:`.
    pub(super) fn rule(self) -> &'static str {
        match self {
            Self::Auto => "---",
            Self::Left => ":---",
            Self::Center => ":---:",
            Self::Right => "---:",
        }
    }

    pub(super) fn of_rule(rule: &str) -> Self {
        let rule = rule.trim();

        match (rule.starts_with(':'), rule.ends_with(':')) {
            (true, true) => Self::Center,
            (true, false) => Self::Left,
            (false, true) => Self::Right,
            _ => Self::Auto,
        }
    }
}

/// Where a picture is among the words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// On lines of its own.
    #[default]
    Line,
    /// At one side, with the words beside it.
    Left,
    Right,
    /// Anywhere, over the words or under them: see [`Shape::spot`].
    Front,
    Behind,
}

impl Place {
    pub fn is_line(self) -> bool {
        self == Self::Line
    }

    pub fn is_loose(self) -> bool {
        matches!(self, Self::Front | Self::Behind)
    }

    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Line => "",
            Self::Left => "left",
            Self::Right => "right",
            Self::Front => "front",
            Self::Behind => "behind",
        }
    }

    fn of(word: &str) -> Self {
        match word {
            "left" => Self::Left,
            "right" => Self::Right,
            "front" => Self::Front,
            "behind" => Self::Behind,
            _ => Self::Line,
        }
    }
}

/// The farthest a loose picture is from its place in the text, in pixels.
pub const FARTHEST: i32 = 20_000;

/// Cells of a table that are one: the first of them has the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Merged {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

impl Merged {
    pub fn has(&self, row: usize, column: usize) -> bool {
        (self.row..self.row + self.rows).contains(&row)
            && (self.column..self.column + self.columns).contains(&column)
    }

    fn meets(&self, rows: &Range<usize>, columns: &Range<usize>) -> bool {
        self.row < rows.end
            && rows.start < self.row + self.rows
            && self.column < columns.end
            && columns.start < self.column + self.columns
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// Of a table's columns; empty when all are as the program likes.
    pub aligns: Vec<Align>,
    /// Of a table's columns in pixels; empty when they share the room evenly.
    pub widths: Vec<u16>,
    /// A table's first row looks like the others.
    pub no_header: bool,
    /// A table's first column is a header too.
    pub side: bool,
    /// A table's cells are one line high: what does not fit is cut off.
    pub cut: bool,
    pub merged: Vec<Merged>,
    /// How much of the page's width a picture takes, in percent; 0 for its own size.
    pub share: u8,
    /// Where a picture is, or the lines of a paragraph or heading.
    pub align: Align,
    /// The web address a picture leads to.
    pub link: String,
    /// How many pictures are in a row of the grid this one is in; 0 for none.
    pub in_row: u8,
    /// How many columns the blocks around this one fill; 0 for the page as it is.
    pub columns: u8,
    pub place: Place,
    /// Where a loose picture is: how far from the left in thousandths of the page's width, and
    /// how far under its place in the text in pixels.
    pub spot: (i16, i32),
}

/// Whether a picture can lead to `address`.
pub fn is_address(address: &str) -> bool {
    (address.starts_with("https://") || address.starts_with("http://"))
        && !address.contains(char::is_whitespace)
        && !address.contains(END)
}

/// Whether `line` is a comment of ours.
pub fn is_note(line: &str) -> bool {
    let line = line.trim();

    line.starts_with(START) && line.ends_with(END)
}

/// The comment over `block`; `None` when Markdown says it all.
pub(super) fn note(block: &Block) -> Option<String> {
    let shape = &block.shape;
    let table = !block.rows.is_empty();
    let mut out = String::new();

    if block.indent > 0 && !block.kind.is_list() {
        let _ = write!(out, "indent={} ", block.indent);
    }

    if shape.columns > 1 {
        let _ = write!(out, "columns={} ", shape.columns);
    }

    if table {
        if !shape.widths.is_empty() {
            let widths: Vec<String> = shape.widths.iter().map(u16::to_string).collect();

            let _ = write!(out, "widths={} ", widths.join(","));
        }

        if shape.no_header {
            out.push_str("header=no ");
        }

        if shape.side {
            out.push_str("side=yes ");
        }

        if shape.cut {
            out.push_str("wrap=no ");
        }

        for area in &shape.merged {
            let _ = write!(
                out,
                "merged={},{},{},{} ",
                area.row, area.column, area.rows, area.columns
            );
        }

        // Last: it has spaces in it.
        let caption = block.text.split_whitespace().collect::<Vec<_>>().join(" ");

        if !caption.is_empty() {
            let _ = write!(out, "caption={} ", caption.replace(END, "-- >"));
        }
    } else {
        if shape.share > 0 {
            let _ = write!(out, "width={}% ", shape.share);
        }

        if shape.align != Align::Auto {
            let _ = write!(out, "align={} ", shape.align.word());
        }

        if layout::is_picture(&block.kind) {
            if shape.in_row > 1 {
                let _ = write!(out, "row={} ", shape.in_row);
            }

            if !shape.place.is_line() {
                let _ = write!(out, "place={} ", shape.place.word());
            }

            if shape.place.is_loose() {
                let _ = write!(out, "at={},{} ", shape.spot.0, shape.spot.1);
            }
        }

        if is_address(&shape.link) {
            let _ = write!(out, "link={} ", shape.link);
        }
    }

    (!out.is_empty()).then(|| format!("{START}{out}{END}"))
}

/// Give `block` what the comment over it says. What does not fit it is left out.
pub(super) fn apply(note: &str, block: &mut Block) {
    let Some(words) = note
        .trim()
        .strip_prefix(START)
        .and_then(|note| note.strip_suffix(END))
    else {
        return;
    };
    let table = !block.rows.is_empty();
    let picture = layout::is_picture(&block.kind);
    let (words, caption) = match words.find("caption=").filter(|_| table) {
        Some(at) => (&words[..at], words[at + 8..].trim()),
        None => (words, ""),
    };

    if table {
        caption.clone_into(&mut block.text);
    }

    for (name, value) in words
        .split_whitespace()
        .filter_map(|word| word.split_once('='))
    {
        let shape = &mut block.shape;

        match name {
            "indent" if !block.kind.is_list() => {
                block.indent = value.parse::<u8>().unwrap_or(0).min(8);
            }
            "columns" => {
                shape.columns = value
                    .parse::<u8>()
                    .ok()
                    .filter(|count| (2..=layout::MOST_COLUMNS).contains(count))
                    .unwrap_or(0);
            }
            "row" if picture => {
                shape.in_row = value
                    .parse::<u8>()
                    .ok()
                    .filter(|count| (2..=layout::MOST_IN_ROW).contains(count))
                    .unwrap_or(0);
            }
            "place" if picture => shape.place = Place::of(value),
            "at" if picture => {
                if let Some((across, down)) = value.split_once(',') {
                    shape.spot = (
                        across.parse::<i16>().unwrap_or(0).clamp(-500, 1000),
                        down.parse::<i32>().unwrap_or(0).clamp(-FARTHEST, FARTHEST),
                    );
                }
            }
            "widths" if table => {
                shape.widths = value
                    .split(',')
                    .map(|width| {
                        width
                            .parse::<u16>()
                            .unwrap_or(NEW_WIDTH)
                            .clamp(*WIDTHS.start(), *WIDTHS.end())
                    })
                    .collect();
            }
            "header" if table => shape.no_header = value == "no",
            "side" if table => shape.side = value == "yes",
            "wrap" if table => shape.cut = value == "no",
            "merged" if table => {
                let parts: Vec<usize> = value
                    .split(',')
                    .filter_map(|part| part.parse().ok())
                    .collect();

                if let [row, column, rows, columns] = parts[..] {
                    shape.merged.push(Merged {
                        row,
                        column,
                        rows,
                        columns,
                    });
                }
            }
            "width" if !table => {
                shape.share = value
                    .trim_end_matches('%')
                    .parse::<u8>()
                    .map_or(0, |share| share.clamp(LEAST_SHARE, 100));
            }
            "align" if !table => shape.align = Align::of(value),
            "link" if !table && is_address(value) => value.clone_into(&mut shape.link),
            _ => {}
        }
    }

    block.tidy();
}

/// Where `from..to` of `areas` along one side are after their lines were put in `order` (the
/// old places, in the new order); `None` when they are not together any more.
fn moved(start: usize, count: usize, order: &[usize]) -> Option<usize> {
    let mut places: Vec<usize> = (start..start + count)
        .map(|old| order.iter().position(|other| *other == old))
        .collect::<Option<_>>()?;

    places.sort_unstable();
    (places.last()? - places[0] + 1 == count).then_some(places[0])
}

/// `0..count` with `from` at the place `to`.
fn order(count: usize, from: usize, to: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();

    if from < count && to < count {
        let line = order.remove(from);

        order.insert(to, line);
    }

    order
}

/// How much of `start..start + count` is left without `gone`, and where it starts then.
fn cut(start: usize, count: usize, gone: &Range<usize>) -> (usize, usize) {
    let end = start + count;
    let inside = gone.end.min(end).saturating_sub(gone.start.max(start));
    let before = gone.end.min(start).saturating_sub(gone.start);

    (start - before, count - inside)
}

/// What is done to a table.
impl Block {
    pub fn columns(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }

    /// The merged cells the one here belongs to.
    pub fn merged_at(&self, row: usize, column: usize) -> Option<Merged> {
        self.shape
            .merged
            .iter()
            .copied()
            .find(|area| area.has(row, column))
    }

    /// Take out of the shape what does not fit the table.
    fn tidy(&mut self) {
        let (rows, columns) = (self.rows.len(), self.columns());
        let shape = &mut self.shape;

        if shape.widths.len() != columns {
            shape.widths.clear();
        }

        if shape.aligns.len() != columns || shape.aligns.iter().all(|a| *a == Align::Auto) {
            shape.aligns.clear();
        }

        let mut kept: Vec<Merged> = Vec::new();

        for area in shape.merged.drain(..) {
            let fits = area.rows > 0
                && area.columns > 0
                && (area.rows > 1 || area.columns > 1)
                && area
                    .row
                    .checked_add(area.rows)
                    .is_some_and(|end| end <= rows)
                && area
                    .column
                    .checked_add(area.columns)
                    .is_some_and(|end| end <= columns);

            if fits
                && !kept.iter().any(|other| {
                    other.meets(
                        &(area.row..area.row + area.rows),
                        &(area.column..area.column + area.columns),
                    )
                })
            {
                kept.push(area);
            }
        }

        shape.merged = kept;
    }

    pub fn insert_row(&mut self, at: usize) {
        let at = at.min(self.rows.len());

        self.rows.insert(at, vec![String::new(); self.columns()]);

        for area in &mut self.shape.merged {
            if area.row >= at {
                area.row += 1;
            } else if at < area.row + area.rows {
                area.rows += 1;
            }
        }
    }

    pub fn insert_column(&mut self, at: usize) {
        let at = at.min(self.columns());

        for row in &mut self.rows {
            row.insert(at, String::new());
        }

        let shape = &mut self.shape;

        if !shape.widths.is_empty() {
            shape.widths.insert(at, NEW_WIDTH);
        }

        if !shape.aligns.is_empty() {
            shape.aligns.insert(at, Align::Auto);
        }

        for area in &mut shape.merged {
            if area.column >= at {
                area.column += 1;
            } else if at < area.column + area.columns {
                area.columns += 1;
            }
        }
    }

    /// The words of merged cells whose first one goes are kept in the first that stays.
    fn save_words(&mut self, rows: &Range<usize>, columns: &Range<usize>) {
        for area in self.shape.merged.clone() {
            let (row, column) = (area.row, area.column);
            let to = (
                if rows.contains(&row) { rows.end } else { row },
                if columns.contains(&column) {
                    columns.end
                } else {
                    column
                },
            );

            if to != (row, column) && area.has(to.0, to.1) {
                let words = std::mem::take(&mut self.rows[row][column]);

                self.rows[to.0][to.1] = words;
            }
        }
    }

    /// Take the words out of these cells.
    pub fn clear_cells(&mut self, rows: Range<usize>, columns: Range<usize>) {
        for row in self.rows.iter_mut().take(rows.end).skip(rows.start) {
            for cell in row.iter_mut().take(columns.end).skip(columns.start) {
                cell.clear();
            }
        }
    }

    pub fn remove_rows(&mut self, gone: Range<usize>) {
        let gone = gone.start.min(self.rows.len())..gone.end.min(self.rows.len());

        self.save_words(&gone, &(0..0));

        for area in &mut self.shape.merged {
            (area.row, area.rows) = cut(area.row, area.rows, &gone);
        }

        self.rows.drain(gone);
        self.tidy();
    }

    pub fn remove_columns(&mut self, gone: Range<usize>) {
        let gone = gone.start.min(self.columns())..gone.end.min(self.columns());

        self.save_words(&(0..0), &gone);

        for area in &mut self.shape.merged {
            (area.column, area.columns) = cut(area.column, area.columns, &gone);
        }

        for row in &mut self.rows {
            row.drain(gone.clone());
        }

        if !self.shape.widths.is_empty() {
            self.shape.widths.drain(gone.clone());
        }

        if !self.shape.aligns.is_empty() {
            self.shape.aligns.drain(gone);
        }

        self.tidy();
    }

    pub fn move_row(&mut self, from: usize, to: usize) {
        let order = order(self.rows.len(), from, to);

        self.rows = order
            .iter()
            .map(|old| std::mem::take(&mut self.rows[*old]))
            .collect();
        self.shape.merged = std::mem::take(&mut self.shape.merged)
            .into_iter()
            .filter_map(|area| {
                let row = moved(area.row, area.rows, &order)?;

                Some(Merged { row, ..area })
            })
            .collect();
        self.lift_words();
    }

    pub fn move_column(&mut self, from: usize, to: usize) {
        let order = order(self.columns(), from, to);

        for row in &mut self.rows {
            *row = order
                .iter()
                .map(|old| std::mem::take(&mut row[*old]))
                .collect();
        }

        let shape = &mut self.shape;

        if !shape.widths.is_empty() {
            shape.widths = order.iter().map(|old| shape.widths[*old]).collect();
        }

        if !shape.aligns.is_empty() {
            shape.aligns = order.iter().map(|old| shape.aligns[*old]).collect();
        }

        shape.merged = std::mem::take(&mut shape.merged)
            .into_iter()
            .filter_map(|area| {
                let column = moved(area.column, area.columns, &order)?;

                Some(Merged { column, ..area })
            })
            .collect();
        self.lift_words();
    }

    /// The words of merged cells are in the first of them.
    fn lift_words(&mut self) {
        for area in self.shape.merged.clone() {
            let mut words: Vec<String> = Vec::new();

            for row in &mut self.rows[area.row..area.row + area.rows] {
                for cell in &mut row[area.column..area.column + area.columns] {
                    let cell = std::mem::take(cell);

                    if !cell.trim().is_empty() {
                        words.push(cell);
                    }
                }
            }

            self.rows[area.row][area.column] = words.join("\n");
        }
    }

    /// `rows` and `columns` with all of the merged cells they touch.
    pub fn around(
        &self,
        mut rows: Range<usize>,
        mut columns: Range<usize>,
    ) -> (Range<usize>, Range<usize>) {
        loop {
            let before = (rows.clone(), columns.clone());

            for area in &self.shape.merged {
                if area.meets(&rows, &columns) {
                    rows = rows.start.min(area.row)..rows.end.max(area.row + area.rows);
                    columns =
                        columns.start.min(area.column)..columns.end.max(area.column + area.columns);
                }
            }

            if before == (rows.clone(), columns.clone()) {
                return before;
            }
        }
    }

    /// Make one cell of these, with the words of all.
    pub fn merge(&mut self, rows: Range<usize>, columns: Range<usize>) {
        let (rows, columns) = self.around(rows, columns);

        if rows.end > self.rows.len() || columns.end > self.columns() {
            return;
        }

        self.shape
            .merged
            .retain(|area| !area.meets(&rows, &columns));
        self.shape.merged.push(Merged {
            row: rows.start,
            column: columns.start,
            rows: rows.len(),
            columns: columns.len(),
        });
        self.lift_words();
        self.tidy();
    }

    /// Make merged cells among these single ones again. The words stay in the first.
    pub fn split(&mut self, rows: &Range<usize>, columns: &Range<usize>) {
        self.shape.merged.retain(|area| !area.meets(rows, columns));
    }

    pub fn align_columns(&mut self, columns: Range<usize>, align: Align) {
        let count = self.columns();

        self.shape.aligns.resize(count, Align::Auto);

        for of_column in self
            .shape
            .aligns
            .iter_mut()
            .take(columns.end)
            .skip(columns.start)
        {
            *of_column = align;
        }

        self.tidy();
    }
}

/// `text` with `open` and `close` around each of its lines, and not inside of them too.
fn with_marks(text: &str, open: &str, close: &str) -> String {
    text.split('\n')
        .map(|line| match line.trim() {
            "" => String::new(),
            line if open == "*" => format!("{open}{line}{close}"),
            line => format!("{open}{}{close}", line.replace(open, "").replace(close, "")),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text` without the marks around each line; `None` when one has none.
fn without_marks(text: &str, open: &str, close: &str) -> Option<String> {
    let lines: Option<Vec<&str>> = text
        .split('\n')
        .map(|line| match line.trim() {
            "" => Some(""),
            line => {
                let inner = line.strip_prefix(open)?.strip_suffix(close)?;
                // `**bold**` is not italic, and `**a** and **b**` not one piece.
                let other = inner.starts_with(open) != inner.ends_with(close)
                    || inner.contains(close)
                        && !(inner.starts_with(open) && inner.ends_with(close));

                (!other && !inner.is_empty() && !(open == "*" && is_bold_only(line)))
                    .then_some(inner)
            }
        })
        .collect();

    lines.map(|lines| lines.join("\n"))
}

/// `**words**`, with two marks at each end and not three.
fn is_bold_only(line: &str) -> bool {
    let marks = line.bytes().take_while(|byte| *byte == b'*').count();

    marks == 2
}

/// Put a mark around the words of every cell, or take it away when all have it.
pub fn mark_cells(cells: &mut [&mut String], open: &str, close: &str) {
    let mut filled: Vec<&mut &mut String> = cells
        .iter_mut()
        .filter(|cell| !cell.trim().is_empty())
        .collect();
    let bare: Option<Vec<String>> = filled
        .iter()
        .map(|cell| without_marks(cell, open, close))
        .collect();

    match bare {
        Some(bare) => {
            for (cell, bare) in filled.iter_mut().zip(bare) {
                ***cell = bare;
            }
        }
        None => {
            for cell in filled {
                if without_marks(cell, open, close).is_none() {
                    **cell = with_marks(cell, open, close);
                }
            }
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::{super::blocks::*, *};

    fn grid(rows: usize, columns: usize) -> Block {
        let mut block = Block::table(columns, rows - 1);

        for (r, row) in block.rows.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = format!("{r}{c}");
            }
        }

        block
    }

    fn again(block: &Block) -> Block {
        let mut read = parse(&write(std::slice::from_ref(block)));

        assert_eq!(read.len(), 1, "{}", write(std::slice::from_ref(block)));
        read.remove(0)
    }

    #[test]
    fn what_markdown_has_no_words_for_is_kept() {
        let mut table = grid(3, 3);

        table.text = "Prices -->, in 2026".to_owned();
        table.shape.widths = vec![120, 240, 90];
        table.shape.aligns = vec![Align::Auto, Align::Center, Align::Right];
        table.shape.no_header = true;
        table.shape.side = true;
        table.shape.cut = true;
        table.merge(1..3, 0..2);

        let read = again(&table);

        assert_eq!(read.text, "Prices -- >, in 2026");
        assert_eq!((&read.shape, &read.rows), (&table.shape, &table.rows));
        assert!(write(&[table]).contains("| --- | :---: | ---: |"));

        let mut picture = Block::new(
            Kind::File {
                picture: true,
                path: "files/a.png".into(),
            },
            "View",
        );

        picture.shape.share = 50;
        picture.shape.align = Align::Right;
        picture.shape.link = "https://example.com/?caption=1&a=b".to_owned();
        assert_eq!(again(&picture), picture);

        picture.shape.place = Place::Behind;
        picture.shape.spot = (250, -40);
        picture.shape.in_row = 3;
        assert_eq!(again(&picture), picture);

        let mut text = Block::new(Kind::Text, "Further in");

        text.indent = 2;
        text.shape.columns = 3;
        assert_eq!(again(&text), text);
    }

    #[test]
    fn a_comment_that_does_not_fit_does_no_harm() {
        let read = |note: &str| parse(&format!("{note}\n| a | b |\n| --- | --- |\n| 1 | 2 |"));

        for note in [
            "<!-- aujar widths=1 merged=0,0,9,9 merged=x header -->",
            "<!-- aujar merged=18446744073709551615,0,2,1 -->",
            "<!-- aujar merged=0,0,0,0 width=50% align=left -->",
            "<!-- aujar columns=9 row=2 place=front at=1,2 -->",
            "<!-- aujar -->",
        ] {
            assert_eq!(read(note)[0].shape, Shape::default(), "{note}");
        }

        // Someone else's comment stays what it was.
        assert_eq!(parse("<!-- mine -->")[0].kind, Kind::Text);
        // Nothing is left over when its block is gone.
        assert!(parse("<!-- aujar indent=2 -->").is_empty());
    }

    #[test]
    fn merged_cells_go_along_with_rows_and_columns() {
        let mut table = grid(4, 4);

        table.merge(1..3, 1..3);
        assert_eq!(table.rows[1][1], "11\n12\n21\n22");
        assert_eq!(table.rows[2][2], "");

        table.insert_row(2);
        table.insert_column(0);

        let area = Merged {
            row: 1,
            column: 2,
            rows: 3,
            columns: 2,
        };

        assert_eq!(table.shape.merged, [area]);

        table.move_column(4, 0);
        assert_eq!(table.shape.merged[0].column, 3);
        // Its words stay when its first row goes.
        table.remove_rows(1..2);
        assert_eq!(table.rows[1][3], "11\n12\n21\n22");
        assert_eq!(table.shape.merged[0].rows, 2);
        // A column out of it takes it apart.
        table.move_column(3, 0);
        assert!(table.shape.merged.is_empty());

        let mut table = grid(2, 3);

        table.merge(0..1, 0..2);
        table.remove_columns(1..2);
        assert!(table.shape.merged.is_empty());
        assert_eq!(table.rows[0], ["00\n01", "02"]);
        table.remove_columns(0..9);
        assert_eq!(table.columns(), 0);
    }

    #[test]
    fn what_touches_merged_cells_takes_all_of_them() {
        let mut table = grid(4, 4);

        table.merge(0..2, 0..2);
        assert_eq!(table.around(1..3, 1..2), (0..3, 0..2));
        table.merge(1..3, 1..2);
        assert_eq!(table.shape.merged.len(), 1);
        table.split(&(2..3), &(1..2));
        assert!(table.shape.merged.is_empty());
    }

    #[test]
    fn marks_go_around_every_cell_and_away_again() {
        let mark = |cells: &[&str], open: &str, close: &str| -> Vec<String> {
            let mut cells: Vec<String> = cells.iter().map(|cell| (*cell).to_owned()).collect();
            let mut all: Vec<&mut String> = cells.iter_mut().collect();

            mark_cells(&mut all, open, close);
            cells
        };

        assert_eq!(
            mark(&["a", "", "**b**"], "**", "**"),
            ["**a**", "", "**b**"]
        );
        assert_eq!(mark(&["**a**", "", "**b**"], "**", "**"), ["a", "", "b"]);
        assert_eq!(mark(&["**a**"], "*", "*"), ["***a***"]);
        assert_eq!(mark(&["***a***"], "*", "*"), ["**a**"]);
        assert_eq!(mark(&["**a** b **c**"], "**", "**"), ["**a b c**"]);
        assert_eq!(mark(&["a\nb"], "<u>", "</u>"), ["<u>a</u>\n<u>b</u>"]);
    }
}

// endregion: --- Tests
