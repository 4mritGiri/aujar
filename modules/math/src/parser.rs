//! From tokens to a tree, by recursive descent. What is no sum, or not one yet, gives `None`.

use crate::{
    lexer::{Lexed, Token},
    units::{self, Unit},
};
use std::ops::Range;

/// Names of more words are not looked for.
pub const WORDS: usize = 5;
/// Parentheses in each other, at most.
const DEEPEST: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Plus,
    Minus,
    Times,
    Over,
    Power,
    /// `15% of 800`, `20% off 500`, `13% on 500`.
    Of,
    Off,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    Sqrt,
    Cbrt,
    Abs,
    Floor,
    Ceil,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Ln,
    Log,
    Log2,
    Exp,
    Round,
}

/// One number of many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Many {
    Sum,
    Average,
    Least,
    Most,
    Count,
}

/// Cells of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cells {
    /// The numbers over the cell, or left of it.
    Above,
    Left,
    /// From one corner to the other: row and column of each.
    Area((usize, usize), (usize, usize)),
    /// A column, by the words in its header.
    Column(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tree {
    Number(f64),
    Percent(Box<Tree>),
    Degrees(Box<Tree>),
    Measure(Box<Tree>, &'static Unit),
    Name(String),
    Negative(Box<Tree>),
    Pair(Op, Box<Tree>, Box<Tree>),
    Convert(Box<Tree>, &'static Unit),
    Call(Function, Box<Tree>, Option<Box<Tree>>),
    Many(Many, Vec<Tree>),
    /// `total`: of the numbers in the lines above.
    Run(Many),
    Cell(usize, usize),
    Cells(Cells),
}

/// What a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    Variable,
    /// A column of the table the sum is in.
    Column(usize),
}

pub trait Names {
    fn find(&self, name: &str) -> Option<Known>;

    /// Whether `B2` is a cell here.
    fn has_cells(&self) -> bool {
        false
    }
}

/// A sum that was read, and what to color in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub tree: Tree,
    pub names: Vec<(Range<usize>, String)>,
    pub units: Vec<Range<usize>>,
    /// Uses the numbers above it.
    pub runs: bool,
}

pub fn constant(name: &str) -> Option<f64> {
    match name {
        "pi" | "\u{3c0}" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        _ => None,
    }
}

fn function(name: &str) -> Option<Function> {
    Some(match name {
        "sqrt" | "root" => Function::Sqrt,
        "cbrt" => Function::Cbrt,
        "abs" => Function::Abs,
        "floor" => Function::Floor,
        "ceil" => Function::Ceil,
        "sin" => Function::Sin,
        "cos" => Function::Cos,
        "tan" => Function::Tan,
        "asin" | "arcsin" => Function::Asin,
        "acos" | "arccos" => Function::Acos,
        "atan" | "arctan" => Function::Atan,
        "ln" => Function::Ln,
        "log" | "log10" => Function::Log,
        "log2" => Function::Log2,
        "exp" => Function::Exp,
        "round" => Function::Round,
        _ => return None,
    })
}

fn many(name: &str) -> Option<Many> {
    Some(match name {
        "sum" | "total" => Many::Sum,
        "avg" | "average" | "mean" => Many::Average,
        "min" => Many::Least,
        "max" => Many::Most,
        "count" => Many::Count,
        _ => return None,
    })
}

pub(crate) fn is_function(name: &str) -> bool {
    function(name).is_some() || many(name).is_some()
}

/// Whether `name` is of the numbers above it.
pub fn is_run(name: &str) -> bool {
    many(name).is_some_and(|many| !matches!(many, Many::Least | Many::Most))
}

/// `B12` as row and column, from 0.
pub fn cell(word: &str) -> Option<(usize, usize)> {
    let letters = word.bytes().take_while(u8::is_ascii_lowercase).count();
    let (column, row) = word.split_at(letters);

    if !(1..=2).contains(&letters) || row.len() > 4 {
        return None;
    }

    let row: usize = row.parse().ok().filter(|row| *row > 0)?;
    let column = column
        .bytes()
        .fold(0, |sum, letter| sum * 26 + usize::from(letter - b'a') + 1);

    Some((row - 1, column - 1))
}

/// Read all of `tokens` as one sum.
pub fn read(tokens: &[Lexed], names: &dyn Names) -> Option<Read> {
    let mut parser = Parser {
        tokens,
        names,
        at: 0,
        deep: 0,
        found: Vec::new(),
        units: Vec::new(),
        runs: false,
    };
    let tree = parser.whole()?;

    (parser.at == tokens.len()).then_some(Read {
        tree,
        names: parser.found,
        units: parser.units,
        runs: parser.runs,
    })
}

struct Parser<'a> {
    tokens: &'a [Lexed],
    names: &'a dyn Names,
    at: usize,
    deep: usize,
    found: Vec<(Range<usize>, String)>,
    units: Vec<Range<usize>>,
    runs: bool,
}

impl<'a> Parser<'a> {
    fn peek(&self, ahead: usize) -> Option<&'a Lexed> {
        self.tokens.get(self.at + ahead)
    }

    fn word(&self, ahead: usize) -> Option<&'a str> {
        self.peek(ahead)?.word()
    }

    fn is(&self, sign: char) -> bool {
        self.peek(0).is_some_and(|token| token.is(sign))
    }

    fn take(&mut self, sign: char) -> bool {
        let is = self.is(sign);

        self.at += usize::from(is);
        is
    }

    /// Whether nothing stands between the last token and the next one.
    fn touches(&self) -> bool {
        self.at > 0
            && self
                .peek(0)
                .is_some_and(|next| next.range.start == self.tokens[self.at - 1].range.end)
    }

    /// The unit `ahead` tokens on, and of how many tokens its name is.
    fn unit(&self, ahead: usize) -> Option<(&'static Unit, usize)> {
        let first = self.word(ahead)?;

        // `km/h`, `fl oz`.
        if let Some(third) = self.word(ahead + 2)
            && self.peek(ahead + 1)?.is('/')
            && let Some(unit) = units::find(&format!("{first}/{third}"))
        {
            return Some((unit, 3));
        }

        if let Some(second) = self.word(ahead + 1)
            && let Some(unit) = units::find(&format!("{first} {second}"))
        {
            return Some((unit, 2));
        }

        units::find(first).map(|unit| (unit, 1))
    }

    fn take_unit(&mut self, count: usize) {
        let range = self.tokens[self.at].range.start..self.tokens[self.at + count - 1].range.end;

        self.units.push(range);
        self.at += count;
    }

    fn whole(&mut self) -> Option<Tree> {
        let mut tree = self.sum()?;

        while matches!(self.word(0), Some("in" | "to" | "as")) {
            let Some((unit, count)) = self.unit(1) else {
                break;
            };

            self.at += 1;
            self.take_unit(count);
            tree = Tree::Convert(Box::new(tree), unit);
        }

        Some(tree)
    }

    fn sum(&mut self) -> Option<Tree> {
        let mut tree = self.product()?;

        loop {
            let op = if self.take('+') {
                Op::Plus
            } else if self.take('-') {
                Op::Minus
            } else {
                return Some(tree);
            };

            tree = Tree::Pair(op, Box::new(tree), Box::new(self.product()?));
        }
    }

    fn product(&mut self) -> Option<Tree> {
        let mut tree = self.signed()?;

        loop {
            let op = if self.take('*') {
                Op::Times
            } else if self.take('/') {
                Op::Over
            } else {
                let next = |sign: char| self.peek(1).is_some_and(|token| token.is(sign));
                // Only a percentage is off or on something.
                let parts = matches!(tree, Tree::Percent(_) | Tree::Name(_));
                let by = |word: &str| match word {
                    "of" => Some(Op::Of),
                    "off" if parts => Some(Op::Off),
                    "on" if parts => Some(Op::On),
                    // `3 x 4`
                    "x" if self.names.find("x").is_none()
                        && (next('(') || self.peek(1).is_some_and(Lexed::is_number)) =>
                    {
                        Some(Op::Times)
                    }
                    _ => None,
                };

                match self.word(0).and_then(by) {
                    Some(op) => {
                        self.at += 1;
                        op
                    }
                    // `2(3 + 4)`, `2pi`
                    None if self.touches()
                        && (self.is('(')
                            || self.word(0).is_some_and(|word| {
                                constant(word).is_some() || self.names.find(word).is_some()
                            })) =>
                    {
                        Op::Times
                    }
                    None => return Some(tree),
                }
            };

            tree = Tree::Pair(op, Box::new(tree), Box::new(self.signed()?));
        }
    }

    fn signed(&mut self) -> Option<Tree> {
        let mut minus = false;

        loop {
            if self.take('-') {
                minus = !minus;
            } else if !self.take('+') {
                break;
            }
        }

        let tree = self.power()?;

        Some(if minus {
            Tree::Negative(Box::new(tree))
        } else {
            tree
        })
    }

    /// Whatever is in something else comes through here: it is where the depth is counted.
    fn power(&mut self) -> Option<Tree> {
        self.deep += 1;

        if self.deep > DEEPEST {
            return None;
        }

        let mut tree = self.measured()?;

        if self.take('^') {
            tree = Tree::Pair(Op::Power, Box::new(tree), Box::new(self.signed()?));
        }

        self.deep -= 1;
        Some(tree)
    }

    /// A thing with `%`, `°` or a unit after it.
    fn measured(&mut self) -> Option<Tree> {
        let amount = self.peek(0)?.is_number() || self.is('(');
        let mut tree = self.thing()?;

        loop {
            if self.take('%') {
                tree = Tree::Percent(Box::new(tree));
            } else if self.is('°') || amount && matches!(self.word(0), Some("deg" | "degrees")) {
                self.at += 1;
                tree = Tree::Degrees(Box::new(tree));
            } else {
                break;
            }
        }

        if !amount {
            return Some(tree);
        }

        let Some((unit, count)) = self.unit(0) else {
            return Some(tree);
        };

        // `5 in cm` is no 5 inches.
        if self.word(0) == Some("in") && self.unit(1).is_some() && self.word(1) != Some("in") {
            return Some(tree);
        }

        self.take_unit(count);
        tree = Tree::Measure(Box::new(tree), unit);

        // `5 ft 3 in`
        let mut last = unit;

        while let Some(Token::Number(number)) = self.peek(0).map(|token| &token.token) {
            let Some((unit, count)) = self
                .unit(1)
                .filter(|(unit, _)| unit.category == last.category && unit.factor < last.factor)
            else {
                break;
            };

            self.at += 1;
            self.take_unit(count);
            tree = Tree::Pair(
                Op::Plus,
                Box::new(tree),
                Box::new(Tree::Measure(Box::new(Tree::Number(*number)), unit)),
            );
            last = unit;
        }

        Some(tree)
    }

    fn thing(&mut self) -> Option<Tree> {
        let token = self.peek(0)?;

        match &token.token {
            Token::Number(number) => {
                self.at += 1;
                Some(Tree::Number(*number))
            }
            Token::Sign('(') => {
                self.at += 1;

                let tree = self.whole()?;

                self.take(')').then_some(tree)
            }
            Token::Sign(_) => None,
            Token::Word(word) => self.named(word),
        }
    }

    fn named(&mut self, word: &str) -> Option<Tree> {
        let called = self.peek(1).is_some_and(|token| token.is('('));

        if called && let Some(many) = many(word) {
            self.at += 2;
            return self.listed(many);
        }

        if let Some(function) = function(word)
            && (called || self.names.find(word).is_none())
        {
            self.at += 1;

            if !called {
                return Some(Tree::Call(function, Box::new(self.power()?), None));
            }

            self.at += 1;

            let first = Box::new(self.whole()?);
            let second = if function == Function::Round && self.take(',') {
                Some(Box::new(self.whole()?))
            } else {
                None
            };

            return self
                .take(')')
                .then_some(Tree::Call(function, first, second));
        }

        // The longest name there is.
        let mut name = String::new();
        let mut best = None;

        for count in 0..WORDS {
            let Some(word) = self.word(count) else {
                break;
            };

            if count > 0 {
                name.push(' ');
            }

            name.push_str(word);

            if let Some(known) = self.names.find(&name) {
                best = Some((count + 1, name.clone(), known));
            }
        }

        if let Some((count, name, known)) = best {
            let last = self.at + count - 1;

            self.found.push((
                self.tokens[self.at].range.start..self.tokens[last].range.end,
                name.clone(),
            ));
            self.at += count;

            return Some(match known {
                Known::Variable => Tree::Name(name),
                Known::Column(column) => Tree::Cells(Cells::Column(column)),
            });
        }

        if self.names.has_cells()
            && let Some((row, column)) = cell(word)
        {
            self.at += 1;
            return Some(Tree::Cell(row, column));
        }

        if let Some(many) = many(word)
            && !matches!(many, Many::Least | Many::Most)
        {
            self.at += 1;

            return Some(if self.names.has_cells() {
                Tree::Many(many, vec![Tree::Cells(Cells::Above)])
            } else {
                self.runs = true;
                Tree::Run(many)
            });
        }

        if self.names.has_cells() && matches!(word, "min" | "max") {
            self.at += 1;
            return Some(Tree::Many(many(word)?, vec![Tree::Cells(Cells::Above)]));
        }

        let number = constant(word)?;

        self.at += 1;
        Some(Tree::Number(number))
    }

    /// What `many` is of, up to its closing parenthesis.
    fn listed(&mut self, many: Many) -> Option<Tree> {
        let mut parts = Vec::new();

        loop {
            let cells = self.names.has_cells();
            let ends = |parser: &Self, ahead: usize| {
                parser
                    .peek(ahead)
                    .is_some_and(|token| token.is(',') || token.is(')'))
            };

            if cells && ends(self, 1) && matches!(self.word(0), Some("above" | "left")) {
                parts.push(Tree::Cells(if self.word(0) == Some("left") {
                    Cells::Left
                } else {
                    Cells::Above
                }));
                self.at += 1;
            } else if cells
                && ends(self, 3)
                && self.peek(1).is_some_and(|token| token.is(':'))
                && let Some(from) = self.word(0).and_then(cell)
                && let Some(to) = self.word(2).and_then(cell)
            {
                parts.push(Tree::Cells(Cells::Area(from, to)));
                self.at += 3;
            } else {
                parts.push(self.whole()?);
            }

            if self.take(')') {
                return Some(Tree::Many(many, parts));
            }

            if !self.take(',') {
                return None;
            }
        }
    }
}
