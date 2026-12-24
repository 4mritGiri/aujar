//! A database: rows with typed fields, seen as a table, a board or cards. Kept as JSON in the
//! note's text.

use super::Color;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashSet},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Text,
    Number,
    /// One of the field's choices.
    Select,
    /// Several of them, with commas between.
    Tags,
    /// `2026-12-24`.
    Date,
    /// `x` when ticked.
    Checkbox,
    /// A web address.
    Url,
}

impl FieldKind {
    pub const ALL: [Self; 7] = [
        Self::Text,
        Self::Number,
        Self::Select,
        Self::Tags,
        Self::Date,
        Self::Checkbox,
        Self::Url,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Number => "Number",
            Self::Select => "Select",
            Self::Tags => "Tags",
            Self::Date => "Date",
            Self::Checkbox => "Checkbox",
            Self::Url => "Link",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub name: String,
    pub color: Color,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Field {
    pub id: u32,
    pub name: String,
    pub kind: FieldKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// The column's width; 0 for the usual one.
    pub width: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub id: u32,
    /// By the field's id; an empty one is left out.
    pub cells: BTreeMap<u32, String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Table,
    /// Columns of cards, one for each choice.
    Board,
    Gallery,
}

impl Layout {
    pub const ALL: [Self; 3] = [Self::Table, Self::Board, Self::Gallery];

    pub fn label(self) -> &'static str {
        match self {
            Self::Table => "Table",
            Self::Board => "Board",
            Self::Gallery => "Gallery",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    #[default]
    Contains,
    Is,
    IsNot,
    Above,
    Below,
    Empty,
    Filled,
}

impl Test {
    pub const ALL: [Self; 7] = [
        Self::Contains,
        Self::Is,
        Self::IsNot,
        Self::Above,
        Self::Below,
        Self::Empty,
        Self::Filled,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::Is => "is",
            Self::IsNot => "is not",
            Self::Above => "is after / over",
            Self::Below => "is before / under",
            Self::Empty => "is empty",
            Self::Filled => "is not empty",
        }
    }

    pub fn takes_value(self) -> bool {
        !matches!(self, Self::Empty | Self::Filled)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub field: u32,
    pub test: Test,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub name: String,
    pub layout: Layout,
    /// The field, and whether the largest come first.
    pub sort: Option<(u32, bool)>,
    pub filters: Vec<Filter>,
    pub group: Option<u32>,
    pub hidden: Vec<u32>,
}

/// Rows that belong together in a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The value they share; empty for those without one.
    pub value: String,
    pub color: Color,
    /// Positions in [`Database::rows`].
    pub rows: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Database {
    /// The first is the row's title.
    pub fields: Vec<Field>,
    pub rows: Vec<Row>,
    pub views: Vec<View>,
}

/// Colors given to new choices, in turn.
const COLORS: [Color; 8] = [
    Color::Blue,
    Color::Green,
    Color::Orange,
    Color::Purple,
    Color::Pink,
    Color::Teal,
    Color::Yellow,
    Color::Red,
];

/// The number in `1,250.50`, `Rs 40` or `12%`.
pub fn number(text: &str) -> Option<f64> {
    let digits: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
        .collect();

    digits
        .trim_matches('.')
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite())
}

/// The names in `a, b`.
pub fn tags(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

impl Database {
    /// A table to start from.
    pub fn starter() -> Self {
        let choice = |name: &str, color| Choice {
            name: name.to_owned(),
            color,
        };
        let field = |id, name: &str, kind, choices| Field {
            id,
            name: name.to_owned(),
            kind,
            choices,
            width: if id == 1 { 260 } else { 0 },
        };
        let view = |layout: Layout, group| View {
            name: layout.label().to_owned(),
            layout,
            group,
            ..View::default()
        };

        Self {
            fields: vec![
                field(1, "Name", FieldKind::Text, Vec::new()),
                field(
                    2,
                    "Status",
                    FieldKind::Select,
                    vec![
                        choice("To do", Color::Gray),
                        choice("Doing", Color::Blue),
                        choice("Done", Color::Green),
                    ],
                ),
                field(3, "Date", FieldKind::Date, Vec::new()),
            ],
            rows: (1..=3)
                .map(|id| Row {
                    id,
                    ..Row::default()
                })
                .collect(),
            views: vec![view(Layout::Table, None), view(Layout::Board, Some(2))],
        }
    }

    /// Read a note's text. No text yet is a new table; anything else that is no database is an
    /// error, so that it is not written over.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Ok(Self::starter());
        }

        let mut database: Self =
            serde_json::from_str(text).map_err(|error| format!("not a database: {error}"))?;

        // Written by hand or by a script: the rest counts on these.
        let mut seen = HashSet::new();

        if database.fields.iter().any(|field| !seen.insert(field.id)) {
            return Err("two fields have the same id".to_owned());
        }

        seen.clear();

        if database.rows.iter().any(|row| !seen.insert(row.id)) {
            return Err("two rows have the same id".to_owned());
        }

        if database.fields.is_empty() {
            database.fields = Self::starter().fields[..1].to_vec();
        }

        if database.views.is_empty() {
            database.views = Self::starter().views[..1].to_vec();
        }

        Ok(database)
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn field(&self, id: u32) -> Option<&Field> {
        self.fields.iter().find(|field| field.id == id)
    }

    pub fn field_mut(&mut self, id: u32) -> Option<&mut Field> {
        self.fields.iter_mut().find(|field| field.id == id)
    }

    pub fn row(&self, id: u32) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    pub fn value(&self, row: u32, field: u32) -> &str {
        self.row(row)
            .and_then(|row| row.cells.get(&field))
            .map_or("", String::as_str)
    }

    /// The first field's value.
    pub fn title<'a>(&self, row: &'a Row) -> &'a str {
        self.fields
            .first()
            .and_then(|field| row.cells.get(&field.id))
            .map_or("", String::as_str)
    }

    /// Set a cell. A choice that is not there yet is added to the field.
    pub fn set(&mut self, row: u32, field: u32, value: &str) {
        let value = value.trim().to_owned();

        if let Some(field) = self.field_mut(field) {
            field.learn(&value);
        }

        if let Some(row) = self.rows.iter_mut().find(|other| other.id == row) {
            if value.is_empty() {
                row.cells.remove(&field);
            } else {
                row.cells.insert(field, value);
            }
        }
    }

    /// Add a row under all others; returns its id.
    pub fn add_row(&mut self, cells: impl IntoIterator<Item = (u32, String)>) -> u32 {
        let id = self.rows.iter().map(|row| row.id).max().unwrap_or(0) + 1;

        self.rows.push(Row {
            id,
            cells: cells
                .into_iter()
                .filter(|(_, value)| !value.is_empty())
                .collect(),
        });
        id
    }

    /// A new row for `view`, in the group with `value`, filled in so that its filters show it.
    pub fn add_row_in(&mut self, view: usize, value: &str) -> u32 {
        let mut cells = BTreeMap::new();

        if let Some(view) = self.views.get(view) {
            for filter in view.filters.iter().filter(|filter| {
                filter.test == Test::Is
                    || (filter.test == Test::Contains
                        && self
                            .field(filter.field)
                            .is_some_and(|field| field.kind == FieldKind::Tags))
            }) {
                cells.insert(filter.field, filter.value.clone());
            }

            if let Some(group) = view.group {
                cells.insert(group, value.to_owned());
            }
        }

        self.add_row(cells)
    }

    pub fn copy_row(&mut self, id: u32) -> Option<u32> {
        let at = self.rows.iter().position(|row| row.id == id)?;
        let new = self.add_row(self.rows[at].cells.clone());
        let row = self.rows.pop()?;

        self.rows.insert(at + 1, row);
        Some(new)
    }

    pub fn add_field(&mut self, name: &str, kind: FieldKind) -> u32 {
        let id = self.fields.iter().map(|field| field.id).max().unwrap_or(0) + 1;

        self.fields.push(Field {
            id,
            name: name.to_owned(),
            kind,
            ..Field::default()
        });
        id
    }

    /// Delete a field with everything in it. The title stays.
    pub fn remove_field(&mut self, id: u32) {
        if self.fields.first().is_none_or(|field| field.id == id) {
            return;
        }

        self.fields.retain(|field| field.id != id);

        for row in &mut self.rows {
            row.cells.remove(&id);
        }

        for view in &mut self.views {
            view.filters.retain(|filter| filter.field != id);
            view.hidden.retain(|hidden| *hidden != id);
            view.group = view.group.filter(|group| *group != id);
            view.sort = view.sort.filter(|(sort, _)| *sort != id);
        }
    }

    /// Give a field another type. The values stay as they are written.
    pub fn retype(&mut self, id: u32, kind: FieldKind) {
        let values: Vec<String> = self
            .rows
            .iter()
            .filter_map(|row| row.cells.get(&id).cloned())
            .collect();

        if let Some(field) = self.field_mut(id) {
            field.kind = kind;

            for value in values {
                field.learn(&value);
            }
        }
    }

    /// Rename a choice, in the rows that have it too; an empty name removes it.
    pub fn rename_choice(&mut self, field: u32, old: &str, new: &str) {
        let new = new.trim().replace(',', " ");
        let Some(kind) = self.field_mut(field).map(|field| {
            let known = field.choices.iter().any(|choice| choice.name == new);

            field
                .choices
                .retain(|choice| choice.name != old || !(new.is_empty() || known && new != old));

            for choice in &mut field.choices {
                if choice.name == old {
                    choice.name.clone_from(&new);
                }
            }

            field.kind
        }) else {
            return;
        };

        for row in &mut self.rows {
            let Some(value) = row.cells.get_mut(&field) else {
                continue;
            };

            if kind == FieldKind::Tags {
                let names: Vec<&str> = tags(value)
                    .map(|name| if name == old { new.as_str() } else { name })
                    .filter(|name| !name.is_empty())
                    .collect();

                *value = names.join(", ");
            } else if value == old {
                value.clone_from(&new);
            }
        }

        for row in &mut self.rows {
            row.cells.retain(|_, value| !value.is_empty());
        }
    }

    fn passes(&self, row: &Row, filter: &Filter) -> bool {
        let Some(field) = self.field(filter.field) else {
            return true;
        };
        let value = row.cells.get(&field.id).map_or("", String::as_str);
        let wanted = filter.value.trim();

        match filter.test {
            Test::Empty => return value.is_empty(),
            Test::Filled => return !value.is_empty(),
            // Still being typed.
            _ if wanted.is_empty() => return true,
            _ => {}
        }

        let (low, wanted_low) = (value.to_lowercase(), wanted.to_lowercase());
        let same = || match field.kind {
            FieldKind::Tags => tags(&low).any(|tag| tag == wanted_low),
            FieldKind::Number => match (number(value), number(wanted)) {
                (Some(a), Some(b)) => a == b,
                _ => low == wanted_low,
            },
            FieldKind::Checkbox => {
                value.is_empty() == matches!(wanted_low.as_str(), "no" | "false" | "off" | "0")
            }
            _ => low == wanted_low,
        };

        match filter.test {
            Test::Contains => low.contains(&wanted_low),
            Test::Is => same(),
            Test::IsNot => !same(),
            Test::Above => !value.is_empty() && field.compare(value, wanted) == Ordering::Greater,
            Test::Below => !value.is_empty() && field.compare(value, wanted) == Ordering::Less,
            Test::Empty | Test::Filled => true,
        }
    }

    /// The rows a view shows, filtered and sorted, as positions in [`Database::rows`].
    pub fn shown(&self, view: &View) -> Vec<usize> {
        let mut rows: Vec<usize> = (0..self.rows.len())
            .filter(|at| {
                view.filters
                    .iter()
                    .all(|filter| self.passes(&self.rows[*at], filter))
            })
            .collect();

        if let Some((id, down)) = view.sort
            && let Some(field) = self.field(id)
        {
            let value = |at: &usize| self.rows[*at].cells.get(&id).map_or("", String::as_str);

            rows.sort_by(|a, b| {
                let (a, b) = (value(a), value(b));

                // Rows without a value stay last, whichever way it goes.
                match (a.is_empty(), b.is_empty()) {
                    (false, false) if down => field.compare(b, a),
                    (false, false) => field.compare(a, b),
                    (a, b) => a.cmp(&b),
                }
            });
        }

        rows
    }

    /// The rows a view shows, by the field it groups by: one group with all when by none.
    pub fn groups(&self, view: &View) -> Vec<Group> {
        let rows = self.shown(view);
        let Some(field) = view.group.and_then(|id| self.field(id)) else {
            return vec![Group {
                value: String::new(),
                color: Color::Default,
                rows,
            }];
        };
        let mut groups: Vec<Group> = field
            .choices
            .iter()
            .map(|choice| Group {
                value: choice.name.clone(),
                color: choice.color,
                rows: Vec::new(),
            })
            .collect();
        let mut others: Vec<Group> = Vec::new();
        let mut without = Group {
            value: String::new(),
            color: Color::Default,
            rows: Vec::new(),
        };

        for at in rows {
            let value = self.rows[at]
                .cells
                .get(&field.id)
                .map_or("", String::as_str);
            // By their first tag, so that no row is there twice.
            let value = if field.kind == FieldKind::Tags {
                tags(value).next().unwrap_or("")
            } else {
                value
            };

            if value.is_empty() {
                without.rows.push(at);
            } else if let Some(group) = groups
                .iter_mut()
                .chain(&mut others)
                .find(|group| group.value == value)
            {
                group.rows.push(at);
            } else {
                others.push(Group {
                    value: value.to_owned(),
                    color: Color::Default,
                    rows: vec![at],
                });
            }
        }

        others.sort_by(|a, b| field.compare(&a.value, &b.value));
        groups.extend(others);

        if !without.rows.is_empty() || groups.is_empty() || view.layout == Layout::Board {
            groups.insert(0, without);
        }

        groups
    }

    /// What to say under a column: the sum of numbers, how many are ticked, how many are filled.
    pub fn summary(&self, field: &Field, rows: &[usize]) -> String {
        let values: Vec<&str> = rows
            .iter()
            .filter_map(|at| self.rows.get(*at)?.cells.get(&field.id))
            .map(String::as_str)
            .collect();

        match field.kind {
            _ if values.is_empty() => String::new(),
            FieldKind::Number => {
                let sum: f64 = values.iter().filter_map(|value| number(value)).sum();

                format!("Sum {}", (sum * 100.0).round() / 100.0)
            }
            FieldKind::Checkbox => format!("{} of {}", values.len(), rows.len()),
            _ => format!("{} filled", values.len()),
        }
    }

    // ---- Other formats ---------------------------------------------------------------------

    fn table(&self) -> Vec<Vec<String>> {
        let header = self.fields.iter().map(|field| field.name.clone()).collect();

        std::iter::once(header)
            .chain(self.rows.iter().map(|row| {
                self.fields
                    .iter()
                    .map(|field| row.cells.get(&field.id).cloned().unwrap_or_default())
                    .collect()
            }))
            .collect()
    }

    pub fn to_markdown(&self) -> String {
        super::blocks::write(&[super::blocks::Block {
            kind: super::blocks::Kind::Table,
            rows: self.table(),
            ..Default::default()
        }])
    }

    pub fn to_csv(&self) -> String {
        let cell = |text: &String| {
            // A spreadsheet would run a cell that starts like a formula.
            let risky = text.starts_with(['=', '+', '@'])
                || (text.starts_with('-') && number(text).is_none());
            let text = if risky {
                format!("'{text}")
            } else {
                text.clone()
            };

            if text.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", text.replace('"', "\"\""))
            } else {
                text
            }
        };

        self.table()
            .iter()
            .map(|row| row.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n")
            .collect()
    }

    /// A database from a spreadsheet's CSV, with a type guessed for each column.
    pub fn from_csv(text: &str) -> Option<Self> {
        let mut lines = csv(text).into_iter();
        let header = lines
            .next()
            .filter(|row| row.iter().any(|cell| !cell.is_empty()))?;
        let lines: Vec<Vec<String>> = lines
            .filter(|row| row.iter().any(|cell| !cell.is_empty()))
            .collect();
        let mut database = Self {
            views: Self::starter().views[..1].to_vec(),
            ..Self::default()
        };

        for (at, name) in header.iter().enumerate() {
            let values: Vec<&str> = lines
                .iter()
                .filter_map(|row| row.get(at))
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .collect();
            let kind = if at == 0 {
                FieldKind::Text
            } else {
                guess(&values)
            };

            database.add_field(name.trim(), kind);
        }

        for row in lines {
            let cells: Vec<(u32, String)> = database
                .fields
                .iter()
                .zip(row)
                .map(|(field, value)| {
                    let value = value.trim();
                    let value = match field.kind {
                        FieldKind::Checkbox if !is_yes(value) => "",
                        FieldKind::Checkbox => "x",
                        _ => value,
                    };

                    (field.id, value.to_owned())
                })
                .collect();

            for (id, value) in &cells {
                if let Some(field) = database.field_mut(*id) {
                    field.learn(value);
                }
            }

            database.add_row(cells);
        }

        Some(database)
    }
}

impl Field {
    /// Know the choices in `value`.
    fn learn(&mut self, value: &str) {
        let names: Vec<&str> = match self.kind {
            FieldKind::Select => vec![value],
            FieldKind::Tags => tags(value).collect(),
            _ => return,
        };

        for name in names {
            if !name.is_empty() && !self.choices.iter().any(|choice| choice.name == name) {
                self.choices.push(Choice {
                    name: name.to_owned(),
                    color: COLORS[self.choices.len() % COLORS.len()],
                });
            }
        }
    }

    pub fn color(&self, name: &str) -> Color {
        self.choices
            .iter()
            .find(|choice| choice.name == name)
            .map_or(Color::Gray, |choice| choice.color)
    }

    fn compare(&self, a: &str, b: &str) -> Ordering {
        match self.kind {
            FieldKind::Number => match (number(a), number(b)) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                (a, b) => b.is_some().cmp(&a.is_some()),
            },
            FieldKind::Select => {
                let place = |name: &str| {
                    self.choices
                        .iter()
                        .position(|choice| choice.name == name)
                        .unwrap_or(usize::MAX)
                };

                place(a).cmp(&place(b))
            }
            _ => a.to_lowercase().cmp(&b.to_lowercase()),
        }
    }
}

fn is_yes(value: &str) -> bool {
    matches!(
        value.to_lowercase().as_str(),
        "x" | "yes" | "true" | "1" | "checked"
    )
}

/// `2026-12-24`.
pub fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();

    matches!(parts.as_slice(), [year, month, day]
        if year.len() == 4
            && [year, month, day].iter().all(|part| part.bytes().all(|b| b.is_ascii_digit()))
            && month.parse().is_ok_and(|month: u8| (1..=12).contains(&month))
            && day.parse().is_ok_and(|day: u8| (1..=31).contains(&day)))
}

fn guess(values: &[&str]) -> FieldKind {
    let all = |test: &dyn Fn(&str) -> bool| !values.is_empty() && values.iter().all(|v| test(v));
    let few: HashSet<&&str> = values.iter().collect();

    if all(&is_date) {
        FieldKind::Date
    } else if all(&|value| {
        matches!(
            value.to_lowercase().as_str(),
            "yes" | "no" | "true" | "false"
        )
    }) {
        FieldKind::Checkbox
    } else if all(&|value| value.replace(',', "").parse::<f64>().is_ok()) {
        FieldKind::Number
    } else if all(&|value| value.starts_with("http://") || value.starts_with("https://")) {
        FieldKind::Url
    } else if values.len() >= 4
        && few.len() * 2 <= values.len()
        && few.len() <= 12
        && values.iter().all(|v| v.len() <= 30 && !v.contains(','))
    {
        FieldKind::Select
    } else {
        FieldKind::Text
    }
}

fn csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or_default();
    // Spreadsheets in some languages use `;`.
    let comma = [',', ';', '\t']
        .into_iter()
        .max_by_key(|mark| (first.matches(*mark).count(), *mark == ','))
        .unwrap_or(',');
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let mut letters = text.chars().peekable();

    while let Some(letter) = letters.next() {
        let Some(row) = rows.last_mut() else { break };
        let fresh = row.last().is_some_and(String::is_empty);

        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();

                if let Some(cell) = row.last_mut() {
                    cell.push('"');
                }
            }
            '"' if quoted || fresh => quoted = !quoted,
            letter if letter == comma && !quoted => row.push(String::new()),
            '\r' if !quoted => {}
            '\n' if !quoted => rows.push(vec![String::new()]),
            letter => {
                if let Some(cell) = row.last_mut() {
                    cell.push(letter);
                }
            }
        }
    }

    rows
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn trips() -> Database {
        Database::from_csv(
            "Place,Cost,When,Kind,Booked\n\
             Pokhara,\"1,500\",2026-12-24,Trek,yes\n\
             Lumbini,40,2026-11-02,Visit,no\n\
             \"Rara, lake\",,2027-01-05,Trek,no\n\
             Ilam,300,2026-12-01,Visit,yes\n",
        )
        .unwrap()
    }

    fn names(database: &Database, rows: &[usize]) -> Vec<String> {
        rows.iter()
            .map(|at| database.title(&database.rows[*at]).to_owned())
            .collect()
    }

    #[test]
    fn a_spreadsheet_gets_types() {
        let trips = trips();
        let kinds: Vec<FieldKind> = trips.fields.iter().map(|field| field.kind).collect();

        assert_eq!(
            kinds,
            [
                FieldKind::Text,
                FieldKind::Number,
                FieldKind::Date,
                FieldKind::Select,
                FieldKind::Checkbox
            ]
        );
        assert_eq!(trips.fields[3].choices.len(), 2);
        assert_eq!(trips.value(3, 1), "Rara, lake");
        assert_eq!(trips.summary(&trips.fields[1], &[0, 1, 2, 3]), "Sum 1840");
        assert_eq!(trips.summary(&trips.fields[4], &[0, 1, 2, 3]), "2 of 4");
        assert!(Database::from_csv("").is_none());
    }

    #[test]
    fn views_filter_sort_and_group() {
        let trips = trips();
        let mut view = View {
            sort: Some((2, true)),
            ..View::default()
        };

        assert_eq!(
            names(&trips, &trips.shown(&view)),
            ["Pokhara", "Ilam", "Lumbini", "Rara, lake"]
        );

        view.filters = vec![Filter {
            field: 3,
            test: Test::Above,
            value: "2026-11-30".into(),
        }];
        view.group = Some(4);

        let groups = trips.groups(&view);

        assert_eq!(groups[0].value, "Trek");
        assert_eq!(names(&trips, &groups[0].rows), ["Pokhara", "Rara, lake"]);
        assert_eq!(names(&trips, &groups[1].rows), ["Ilam"]);

        view.filters[0] = Filter {
            field: 5,
            test: Test::Is,
            value: "no".into(),
        };
        assert_eq!(
            names(&trips, &trips.shown(&view)),
            ["Lumbini", "Rara, lake"]
        );
    }

    #[test]
    fn it_survives_being_saved() {
        let trips = trips();

        assert_eq!(Database::parse(&trips.to_text()), Ok(trips.clone()));
        assert!(Database::parse("# Not a table").is_err());
        assert!(Database::parse(r#"{"rows":[{"id":1},{"id":1}]}"#).is_err());
        assert_eq!(Database::parse("{}").unwrap().fields.len(), 1);
        assert_eq!(Database::from_csv(&trips.to_csv()).unwrap().rows.len(), 4);
        assert!(trips.to_markdown().starts_with("| Place | Cost |"));
    }

    #[test]
    fn a_new_row_fits_where_it_was_made() {
        let mut trips = trips();

        trips.views[0].group = Some(4);
        trips.views[0].filters.push(Filter {
            field: 5,
            test: Test::Is,
            value: "x".into(),
        });

        let id = trips.add_row_in(0, "Visit");

        assert_eq!((trips.value(id, 4), trips.value(id, 5)), ("Visit", "x"));
        assert!(trips.shown(&trips.views[0]).contains(&4));
    }

    #[test]
    fn choices_can_be_renamed_and_removed() {
        let mut trips = trips();

        trips.rename_choice(4, "Trek", "Hike");
        assert_eq!(trips.value(1, 4), "Hike");
        trips.rename_choice(4, "Hike", "");
        assert_eq!(trips.value(1, 4), "");
        assert_eq!(trips.fields[3].choices.len(), 1);
        trips.retype(4, FieldKind::Tags);
        trips.set(1, 4, "Visit, Family");
        assert_eq!(trips.fields[3].choices.len(), 2);
        trips.remove_field(1);
        assert_eq!(trips.fields.len(), 5, "the title stays");
        trips.remove_field(4);
        assert_eq!(trips.value(1, 4), "");
    }

    #[test]
    fn a_formula_is_not_run_by_a_spreadsheet() {
        let mut database = Database::starter();

        database.set(1, 1, "=1+1");
        database.set(2, 1, "-5");
        assert!(database.to_csv().contains("'=1+1"));
        assert!(database.to_csv().contains("\r\n-5,"));
    }
}

// endregion: --- Tests
