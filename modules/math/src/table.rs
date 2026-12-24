//! Sums in the cells of a table: `=Price * Qty`, `=B2*C2`, `=sum(B2:B5)`, `=sum` of what is
//! above.

use crate::{
    eval::{Scope, work},
    lexer::{Lexed, lex},
    parser::{self, Cells, Known, Names, Read},
    sheet::{Answer, Env, answers},
    value::{Options, Trouble, Value},
};
use std::{cell::RefCell, collections::HashMap, ops::Range};

/// What a cell has to show.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// It starts with `=`: this stands in its place.
    Stands(Result<String, Trouble>),
    /// Its words have sums in them.
    Among(Vec<Answer>),
}

/// A cell, by its row and column.
pub type Place = (usize, usize);

#[derive(Clone)]
enum State {
    Busy,
    Done(Result<Option<Value>, Trouble>),
}

struct Table<'a> {
    rows: &'a [Vec<String>],
    /// The first row names the columns.
    header: bool,
    env: &'a Env,
    names: HashMap<String, usize>,
    states: RefCell<HashMap<Place, State>>,
}

/// `B2`.
fn called((row, column): Place) -> String {
    let letter = |at: usize| char::from(b'A' + (at % 26) as u8);
    let mut name = String::new();

    if column >= 26 {
        name.push(letter(column / 26 - 1));
    }

    name.push(letter(column));
    format!("{name}{}", row + 1)
}

/// The sum in a cell, without its `=`.
fn formula(text: &str) -> Option<&str> {
    text.trim_start()
        .strip_prefix('=')
        .filter(|rest| !rest.starts_with('='))
}

impl Table<'_> {
    fn text(&self, (row, column): Place) -> Option<&str> {
        self.rows.get(row)?.get(column).map(String::as_str)
    }

    fn first(&self) -> usize {
        usize::from(self.header)
    }

    /// The number in a cell; `None` when it is empty or has words.
    fn value(&self, place: Place) -> Result<Option<Value>, Trouble> {
        let state = self.states.borrow().get(&place).cloned();

        match state {
            Some(State::Busy) => return Err(Trouble::Circle),
            Some(State::Done(value)) => return value,
            None => {}
        }

        self.states.borrow_mut().insert(place, State::Busy);

        let text = self.text(place).unwrap_or_default();
        let value = if let Some(sum) = formula(text) {
            match self.read(&lex(sum)) {
                Some(read) => work(&read.tree, &At(self, place)).map(Some),
                None => Ok(None),
            }
        } else if text.contains('=') {
            answers(text, &lex(text), self.env, &[], Options::default())
                .pop()
                .map_or(Ok(None), |answer| answer.value.map(Some))
        } else {
            let tokens = lex(text);
            // Only an amount: a date is not taken for a subtraction.
            let amount = !tokens
                .iter()
                .any(|token| ['*', '/', '^', '+', '('].iter().any(|sign| token.is(*sign)))
                && !tokens.iter().skip(1).any(|token| token.is('-'));

            Ok(parser::read(&tokens, &Nothing)
                .filter(|read| amount && !read.runs)
                .and_then(|read| work(&read.tree, &At(self, place)).ok()))
        };

        self.states
            .borrow_mut()
            .insert(place, State::Done(value.clone()));
        value
    }

    fn read(&self, tokens: &[Lexed]) -> Option<Read> {
        parser::read(tokens, self)
    }

    fn places(&self, from: Place, to: Place) -> impl Iterator<Item = Place> + use<> {
        let columns = from.1.min(to.1)..=from.1.max(to.1);

        (from.0.min(to.0)..=from.0.max(to.0))
            .flat_map(move |row| columns.clone().map(move |column| (row, column)))
    }
}

struct Nothing;

impl Names for Nothing {
    fn find(&self, _: &str) -> Option<Known> {
        None
    }
}

impl Names for Table<'_> {
    fn find(&self, name: &str) -> Option<Known> {
        match self.names.get(name) {
            Some(column) => Some(Known::Column(*column)),
            None => self.env.find(name),
        }
    }

    fn has_cells(&self) -> bool {
        true
    }
}

/// The table, seen from one of its cells.
struct At<'a, 'b>(&'a Table<'b>, Place);

impl Scope for At<'_, '_> {
    fn name(&self, name: &str) -> Option<Value> {
        self.0.env.value(name)
    }

    fn cell(&self, row: usize, column: usize) -> Result<Value, Trouble> {
        let place = (row, column);

        match self.0.text(place) {
            None => Err(Trouble::NoCell(called(place))),
            Some(text) => match self.0.value(place)? {
                Some(value) => Ok(value),
                None if text.trim().is_empty() => Ok(Value::plain(0.)),
                None => Err(Trouble::Words(called(place))),
            },
        }
    }

    fn cells(&self, cells: &Cells) -> Result<Vec<Value>, Trouble> {
        let (table, (row, column)) = (self.0, self.1);
        let first = table.first();
        let places: Vec<Place> = match cells {
            Cells::Above => (first..row).map(|row| (row, column)).collect(),
            Cells::Left => (0..column).map(|column| (row, column)).collect(),
            // The whole column, but for the cell the sum is in.
            Cells::Column(of) => (first..table.rows.len())
                .map(|row| (row, *of))
                .filter(|place| *place != self.1)
                .collect(),
            Cells::Area(from, to) => {
                for place in [*from, *to] {
                    if table.text(place).is_none() {
                        return Err(Trouble::NoCell(called(place)));
                    }
                }

                table.places(*from, *to).collect()
            }
        };

        places
            .into_iter()
            .filter_map(|place| table.value(place).transpose())
            .collect()
    }

    fn beside(&self, column: usize) -> Result<Value, Trouble> {
        self.cell(self.1.0, column)
    }
}

/// What the cells with sums show, in a note where `env` is known.
pub(crate) fn cells(
    rows: &[Vec<String>],
    header: bool,
    env: &Env,
    options: Options,
) -> Vec<(Place, Cell)> {
    // Most tables have none.
    if !rows.iter().flatten().any(|text| text.contains('=')) {
        return Vec::new();
    }

    let top = rows
        .first()
        .filter(|_| header)
        .map_or(&[][..], Vec::as_slice);
    let names = top
        .iter()
        .enumerate()
        .filter_map(|(at, name)| {
            let words: Option<Vec<String>> = lex(name)
                .iter()
                .map(|token| token.word().map(str::to_owned))
                .collect();
            let name = words?.join(" ");

            (!name.is_empty()).then_some((name, at))
        })
        // The first of two that are called the same.
        .rev()
        .collect();
    let table = Table {
        rows,
        header,
        env,
        names,
        states: RefCell::default(),
    };

    rows.iter()
        .enumerate()
        .flat_map(|(row, cells)| (0..cells.len()).map(move |column| (row, column)))
        .filter_map(|place| {
            let text = table.text(place)?;

            if formula(text).is_some() {
                let shown = match table.value(place) {
                    Ok(value) => Ok(value?.written(options)),
                    Err(trouble) => Err(trouble),
                };

                return Some((place, Cell::Stands(shown)));
            }

            if !text.contains('=') {
                return None;
            }

            let found = answers(text, &lex(text), env, &[], options);

            (!found.is_empty()).then_some((place, Cell::Among(found)))
        })
        .collect()
}

/// The names and units in a cell's sum, to be colored.
pub fn tints(text: &str) -> Vec<Range<usize>> {
    lex(text)
        .into_iter()
        .filter(|token| token.word().is_some())
        .map(|token| token.range)
        .collect()
}
