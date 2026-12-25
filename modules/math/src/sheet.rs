//! A whole note, from top to bottom. A line sees the names given above it, and only lines
//! whose words or numbers changed are worked out again.

use crate::{
    eval::{Scope, work},
    lexer::{Lexed, Token, lex},
    parser::{self, Known, Names, Read, Tree, WORDS},
    table::{self, Cell, Place},
    units,
    value::{Kind, Options, Trouble, Value},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// A sum in a line of words begins at most this many tokens before its `=`.
const LONGEST: usize = 80;

/// A line of a note, or something between lines.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Words(String),
    /// A heading or an empty line: `total` counts from here.
    Break,
    /// Its cells, and whether the first row is a header.
    Table(Vec<Vec<String>>, bool),
}

/// What comes after an `=`.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// Right after the `=`.
    pub at: usize,
    pub value: Result<Value, Trouble>,
    /// The value as it is shown.
    pub shown: String,
    /// The number that stands there already.
    pub written: Option<Range<usize>>,
    /// Which is what the sum comes to.
    pub agrees: bool,
    /// Only a name: written out, the line would give the name this value.
    pub lone: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub answers: Vec<Answer>,
    /// The name this line gives a value, and where it is.
    pub defines: Option<(Range<usize>, String)>,
    /// Names used in it.
    pub names: Vec<(Range<usize>, String)>,
    pub units: Vec<Range<usize>>,
    pub cells: Vec<(Place, Cell)>,
    set: Option<(String, Value)>,
    /// What it adds to a `total` below.
    counts: Option<Value>,
    /// All its words: when a name of them changes, it is worked out again.
    words: HashSet<String>,
    runs: bool,
    /// Written answers that were right until a name they need lost its value: by their cell
    /// and their `=`. They follow once it has one again.
    waiting: Vec<(Option<Place>, usize)>,
}

/// A written answer that was right, and has to be changed to stay so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Follow {
    pub row: usize,
    /// Of a table's cell.
    pub cell: Option<Place>,
    pub range: Range<usize>,
    pub text: String,
}

/// The names known at a line.
#[derive(Debug, Clone, Default)]
pub struct Env(HashMap<String, Value>);

impl Env {
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        self.0.get(name).copied()
    }
}

impl Names for Env {
    fn find(&self, name: &str) -> Option<Known> {
        self.0.contains_key(name).then_some(Known::Variable)
    }
}

struct Here<'a> {
    env: &'a Env,
    run: &'a [Value],
}

impl Scope for Here<'_> {
    fn name(&self, name: &str) -> Option<Value> {
        self.env.value(name)
    }

    fn run(&self) -> &[Value] {
        self.run
    }
}

/// Where the words of a line begin, after a list's or a quote's marks.
fn beginning(text: &str) -> usize {
    let mut rest = text.trim_start();

    while let Some(next) = rest.strip_prefix("> ") {
        rest = next.trim_start();
    }

    for mark in ["- ", "* ", "+ "] {
        if let Some(next) = rest.strip_prefix(mark) {
            rest = next.trim_start();
            break;
        }
    }

    for mark in ["[ ] ", "[x] ", "[X] "] {
        if let Some(next) = rest.strip_prefix(mark) {
            rest = next;
            break;
        }
    }

    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();

    if digits > 0
        && let Some(next) = rest[digits..].strip_prefix(". ")
    {
        rest = next;
    }

    text.len() - rest.len()
}

/// Whether a sum cannot begin after this token: it would be the end of another one.
fn leads(token: &Lexed) -> bool {
    ['+', '-', '*', '/', '^', '(', ',', '%', '°']
        .iter()
        .any(|sign| token.is(*sign))
}

/// The longest sum at the end of `tokens`; before it may be any words.
fn last_sum(tokens: &[Lexed], names: &dyn Names) -> Option<Read> {
    (tokens.len().saturating_sub(LONGEST)..tokens.len())
        .filter(|from| {
            let sign = ['+', '-'].iter().any(|sign| tokens[*from].is(*sign));

            // `foo - 5` is not -5.
            from.checked_sub(1)
                .is_none_or(|before| !sign && !leads(&tokens[before]))
        })
        .find_map(|from| parser::read(&tokens[from..], names))
}

/// A number alone says nothing new.
fn is_plain(tree: &Tree) -> bool {
    match tree {
        Tree::Number(_) => true,
        Tree::Negative(of) | Tree::Percent(of) | Tree::Measure(of, _) => is_plain(of),
        _ => false,
    }
}

/// A number written right after an `=`: how many tokens, and what it is.
fn written(tokens: &[Lexed]) -> Option<(usize, Value)> {
    let minus = usize::from(tokens.first()?.is('-'));
    let Token::Number(number) = tokens.get(minus)?.token else {
        return None;
    };
    let number = if minus > 0 { -number } else { number };
    let after = minus + 1;
    let (count, value) = if tokens.get(after).is_some_and(|token| token.is('%')) {
        (after + 1, Value::percent(number))
    } else {
        match tokens.get(after).and_then(Lexed::word) {
            Some(word) => {
                let of = |more: usize, between: &str| {
                    let next = tokens.get(after + more)?.word()?;

                    units::find(&format!("{word}{between}{next}"))
                };

                if tokens.get(after + 1).is_some_and(|token| token.is('/'))
                    && let Some(unit) = of(2, "/")
                {
                    (after + 3, Value::of(number, unit))
                } else if let Some(unit) = of(1, " ") {
                    (after + 2, Value::of(number, unit))
                } else if let Some(unit) = units::find(word) {
                    (after + 1, Value::of(number, unit))
                } else {
                    (after, Value::plain(number))
                }
            }
            None => (after, Value::plain(number)),
        }
    };

    // `= 8 + 2` goes on: it is no answer.
    (!tokens.get(count).is_some_and(leads)).then_some((count, value))
}

/// Whether `text` is `value`, as exactly as it is written.
fn agrees(text: &str, written: Value, value: Value) -> bool {
    let places = text.split_once('.').map_or(0, |(_, part)| {
        part.chars().take_while(|c| c.is_numeric()).count()
    });
    let step = 0.5 * 10_f64.powi(-(places.min(15) as i32));

    written.kind == value.kind
        && (written.number - value.number).abs() <= step * 1.000_001 + value.number.abs() * 1e-9
}

/// The answers in a line, from left to right.
pub(crate) fn answers(
    text: &str,
    tokens: &[Lexed],
    env: &Env,
    run: &[Value],
    options: Options,
) -> Vec<Answer> {
    read_answers(text, tokens, 0, env, run, options)
        .into_iter()
        .map(|(answer, _)| answer)
        .collect()
}

/// The same, for every `=` from the token at `from` on, with what was read.
fn read_answers(
    text: &str,
    tokens: &[Lexed],
    from: usize,
    env: &Env,
    run: &[Value],
    options: Options,
) -> Vec<(Answer, Read)> {
    let mut found = Vec::new();
    let mut begin = 0;

    for (at, token) in tokens.iter().enumerate() {
        if !token.is('=') {
            continue;
        }

        let start = std::mem::replace(&mut begin, at + 1);

        if at < from {
            continue;
        }

        let rest = &tokens[at + 1..];
        let end = token.range.end;
        let number = written(rest);
        // `?a=b` asks for nothing.
        let apart = text[end..].chars().next().is_none_or(char::is_whitespace);

        let goes_on = rest
            .first()
            .is_some_and(|token| token.is_number() || leads(token));

        if number.is_none() && (!apart || goes_on) {
            continue;
        }

        let Some(read) = last_sum(&tokens[start..at], env) else {
            continue;
        };
        let lone = matches!(read.tree, Tree::Name(_) | Tree::Run(_));

        if is_plain(&read.tree) || lone && !rest.is_empty() || read.runs && run.is_empty() {
            continue;
        }

        let value = work(&read.tree, &Here { env, run });
        let shown = value
            .as_ref()
            .map(|value| value.written(options))
            .unwrap_or_default();
        let place = number.map(|(count, _)| rest[0].range.start..rest[count - 1].range.end);
        let agrees = match (&number, &place, &value) {
            (Some((_, written)), Some(place), Ok(value)) => {
                agrees(&text[place.clone()], *written, *value)
            }
            _ => false,
        };

        found.push((
            Answer {
                at: end,
                value,
                shown,
                written: place,
                agrees,
                lone,
            },
            read,
        ));
    }

    found
}

/// `monthly total` of `monthly total = …`, and where it is.
fn given_name(tokens: &[Lexed]) -> Option<(Range<usize>, String)> {
    const NEVER: [&str; 6] = ["in", "to", "of", "as", "on", "off"];

    let words: Vec<&str> = tokens.iter().map(Lexed::word).collect::<Option<_>>()?;
    let (first, last) = (tokens.first()?, tokens.last()?);

    if words.len() > WORDS || words.len() == 1 && NEVER.contains(&words[0]) {
        return None;
    }

    // `let x = 5`
    if words.len() > 1 && words[0] == "let" {
        return Some((tokens[1].range.start..last.range.end, words[1..].join(" ")));
    }

    Some((first.range.start..last.range.end, words.join(" ")))
}

/// The names a text gives a value to, or tries to: what is behind their `=` is not looked at.
pub fn names_given(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let tokens = lex(&line[beginning(line)..]);
            let first = tokens.iter().position(|token| token.is('='))?;

            tokens.get(first + 1)?;
            Some(given_name(&tokens[..first])?.1)
        })
        .collect()
}

fn work_line(row: &Row, env: &Env, run: &[Value], options: Options) -> Line {
    let text = match row {
        Row::Break => return Line::default(),
        Row::Table(rows, header) => {
            return Line {
                cells: table::cells(rows, *header, env, options),
                words: rows
                    .iter()
                    .flatten()
                    .filter(|text| text.contains('='))
                    .flat_map(|text| lex(text))
                    .filter_map(|token| token.word().map(str::to_owned))
                    .collect(),
                ..Line::default()
            };
        }
        Row::Words(text) => text,
    };
    let begin = beginning(text);
    let tokens: Vec<Lexed> = lex(&text[begin..])
        .into_iter()
        .map(|token| Lexed {
            range: token.range.start + begin..token.range.end + begin,
            ..token
        })
        .collect();
    let mut line = Line {
        words: tokens
            .iter()
            .filter_map(|token| token.word().map(str::to_owned))
            .collect(),
        ..Line::default()
    };
    // Also when there is nothing above it yet.
    line.runs = tokens.iter().filter_map(Lexed::word).any(parser::is_run);

    let mut signs = tokens.iter().enumerate().filter(|(_, token)| token.is('='));
    let mut from = 0;

    if let Some((first, _)) = signs.next() {
        let end = signs.next().map_or(tokens.len(), |(at, _)| at);

        if let Some(name) = given_name(&tokens[..first])
            && let Some(read) = parser::read(&tokens[first + 1..end], env)
        {
            let empty = read.runs && run.is_empty();
            let value = work(&read.tree, &Here { env, run });

            line.names = read.names;
            line.units = read.units;

            if let Ok(value) = value.as_ref()
                && !empty
            {
                line.set = Some((name.1.clone(), *value));

                if !read.runs {
                    line.counts = Some(*value);
                }
            }

            line.defines = Some(name);
            from = first + 1;
        }
    }

    for (answer, read) in read_answers(text, &tokens, from, env, run, options) {
        if !read.runs && line.set.is_none() {
            line.counts = answer.value.as_ref().ok().copied();
        }

        // The end of a name's line is read twice.
        if line.defines.is_none() || line.names.is_empty() && line.units.is_empty() {
            line.names.extend(read.names);
            line.units.extend(read.units);
        }

        line.answers.push(answer);
    }

    // `1200`, or `Rice: 1200`
    if !tokens.iter().any(|token| token.is('=')) {
        let after = tokens
            .iter()
            .position(|token| token.is(':'))
            .map_or(0, |at| at + 1);

        if let Some(read) = parser::read(&tokens[after..], env).filter(|read| !read.runs) {
            line.counts = work(&read.tree, &Here { env, run }).ok();
            line.names = read.names;
            line.units = read.units;
        }
    }

    line.counts = line.counts.filter(|value| value.kind != Kind::Percent);
    line
}

/// The note as last seen, with its answers.
#[derive(Debug, Default)]
pub struct Sheet {
    rows: Vec<Row>,
    lines: Vec<Line>,
    options: Options,
    /// Lines worked out so far.
    pub worked: usize,
}

impl Sheet {
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// Every name with its value at the end of the sheet.
    pub fn names(&self) -> impl Iterator<Item = (String, Value)> + '_ {
        self.lines.iter().filter_map(|line| line.set.clone())
    }

    pub fn line(&self, at: usize) -> Option<&Line> {
        self.lines.get(at)
    }

    /// The note is `rows` now. Tells which written answers have to follow what changed.
    pub fn update(&mut self, rows: Vec<Row>, options: Options) -> Vec<Follow> {
        if options != self.options {
            self.rows.clear();
            self.lines.clear();
            self.options = options;
        }

        let old_rows = std::mem::replace(&mut self.rows, rows);
        let mut old_lines = std::mem::take(&mut self.lines);
        let head = old_rows
            .iter()
            .zip(&self.rows)
            .take_while(|(a, b)| a == b)
            .count();
        let tail = old_rows[head..]
            .iter()
            .rev()
            .zip(self.rows[head..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (mut old, mut new) = (State::default(), State::default());
        let mut follows = Vec::new();
        let ends = old_lines.split_off(old_rows.len() - tail);
        let middle = old_lines.split_off(head);

        self.lines = old_lines;

        for (row, line) in self.rows.iter().zip(&self.lines) {
            new.add(row, line);
        }

        old.env = new.env.clone();
        old.run.clone_from(&new.run);

        for (row, line) in old_rows[head..].iter().zip(&middle) {
            old.add(row, line);
        }

        let changed = &self.rows[head..self.rows.len() - tail];
        let paired = changed.len() == middle.len();

        for (index, row) in changed.iter().enumerate() {
            let mut line = work_line(row, &new.env, &new.run, options);

            // Between two that changed it may be the same as before.
            if paired && old_rows[head + index] == *row {
                follows.extend(following(self.lines.len(), &middle[index], &mut line));
            }

            self.worked += 1;
            new.add(row, &line);
            self.lines.push(line);
        }

        // Names that are something else now.
        let mut dirty: HashSet<String> = old
            .env
            .0
            .keys()
            .chain(new.env.0.keys())
            .filter(|name| old.env.value(name) != new.env.value(name))
            .cloned()
            .collect();
        let mut same_run = old.run == new.run;

        for (row, was) in self.rows[self.rows.len() - tail..].iter().zip(ends) {
            let at = self.lines.len();
            let hit = was.runs && !same_run
                || dirty
                    .iter()
                    .any(|name| name.split(' ').all(|word| was.words.contains(word)));
            let mut line = if hit {
                self.worked += 1;
                work_line(row, &new.env, &new.run, options)
            } else {
                was.clone()
            };

            if hit {
                follows.extend(following(at, &was, &mut line));
            }

            old.add(row, &was);
            new.add(row, &line);

            for name in [&was, &line]
                .into_iter()
                .filter_map(|line| line.set.as_ref().map(|(name, _)| name))
            {
                if old.env.value(name) == new.env.value(name) {
                    dirty.remove(name);
                } else {
                    dirty.insert(name.clone());
                }
            }

            same_run = match row {
                Row::Words(_) => same_run && was.counts == line.counts,
                _ => true,
            };
            self.lines.push(line);
        }

        follows
    }

    /// Where the name at `offset` of the line `at` gets its value, and every place it is used
    /// with that value.
    pub fn linked(&self, at: usize, offset: usize) -> Vec<(usize, Range<usize>)> {
        let Some(line) = self.lines.get(at) else {
            return Vec::new();
        };
        let touches = |range: &Range<usize>| range.start <= offset && offset <= range.end;
        let given = line.defines.as_ref().filter(|(range, _)| touches(range));
        let used = line.names.iter().find(|(range, _)| touches(range));
        let Some((_, name)) = given.or(used) else {
            return Vec::new();
        };
        let gives = |line: &Line| {
            line.defines
                .as_ref()
                .filter(|(_, other)| other == name && line.set.is_some())
                .map(|(range, _)| range.clone())
        };
        let from = if given.is_some() {
            Some(at)
        } else {
            (0..at).rev().find(|at| gives(&self.lines[*at]).is_some())
        };
        let Some(from) = from else {
            return Vec::new();
        };
        let mut places: Vec<_> = gives(&self.lines[from])
            .map(|range| (from, range))
            .into_iter()
            .collect();

        for (at, line) in self.lines.iter().enumerate().skip(from + 1) {
            places.extend(
                line.names
                    .iter()
                    .filter(|(_, other)| other == name)
                    .map(|(range, _)| (at, range.clone())),
            );

            if gives(line).is_some() {
                break;
            }
        }

        places
    }
}

/// Names and numbers on the way down a note.
#[derive(Default)]
struct State {
    env: Env,
    run: Vec<Value>,
}

impl State {
    fn add(&mut self, row: &Row, line: &Line) {
        match row {
            Row::Words(_) => self.run.extend(line.counts),
            _ => self.run.clear(),
        }

        if let Some((name, value)) = &line.set {
            self.env.0.insert(name.clone(), *value);
        } else if let Some((_, name)) = &line.defines {
            // It was to be something that cannot be: not what it was before.
            self.env.0.remove(name);
        }
    }
}

/// The answers of a line that has the same words as before, but other values.
fn following(row: usize, was: &Line, now: &mut Line) -> Vec<Follow> {
    let written = |line: &Line| -> Vec<(Option<Place>, Answer)> {
        let among = line.cells.iter().flat_map(|(place, cell)| match cell {
            Cell::Among(answers) => answers
                .iter()
                .map(|answer| (Some(*place), answer.clone()))
                .collect(),
            Cell::Stands(_) => Vec::new(),
        });

        line.answers
            .iter()
            .map(|answer| (None, answer.clone()))
            .chain(among)
            .collect()
    };
    let right = written(was)
        .into_iter()
        .filter(|(_, answer)| answer.agrees)
        .map(|(cell, answer)| (cell, answer.at));
    let mut held = was.waiting.clone();

    held.extend(right);

    let answers = written(now);
    let mut follows = Vec::new();

    for (cell, at) in held {
        let answer = answers
            .iter()
            .find(|(other, answer)| *other == cell && answer.at == at)
            .map(|(_, answer)| answer)
            .filter(|answer| answer.value.is_ok());

        match answer {
            None => now.waiting.push((cell, at)),
            Some(answer) if !answer.agrees => {
                follows.extend(answer.written.clone().map(|range| Follow {
                    row,
                    cell,
                    range,
                    text: answer.shown.clone(),
                }))
            }
            Some(_) => {}
        }
    }

    follows
}

/// The rows of a note in Markdown, one for each line. Code is not looked at.
pub fn rows_of(text: &str) -> Vec<Row> {
    let mut code = false;

    text.split('\n')
        .map(|line| {
            let start = line.trim_start();
            let fence = start.starts_with("```");

            if fence {
                code = !code;
            }

            let heading =
                start.starts_with('#') && start.trim_start_matches('#').starts_with([' ', '\t']);

            if fence || code || heading || start.is_empty() {
                Row::Break
            } else {
                Row::Words(line.to_owned())
            }
        })
        .collect()
}

// region:    --- Tests

#[cfg(test)]
mod tests;

// endregion: --- Tests
