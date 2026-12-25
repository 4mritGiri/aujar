//! Equations as curves: `y = x^2`, `f(x) = sin x`, `x = y^2`, `x^2 + y^2 = 25`, `y = a x` with
//! `a = 2` on a line of its own, and points as `(1, 2)`. What is drawn is worked out here, in the
//! numbers of the axes; nothing here knows how it looks.

use crate::{
    eval::{Scope, work},
    lexer::{Lexed, Token, lex},
    parser::{Known, Names, Tree, constant, is_function, read as read_sum},
    value::Value,
};
use std::collections::HashMap;

/// More lines are not read, and longer ones not either.
const LINES: usize = 40;
const LONG: usize = 400;
/// Squares across and down that a curve given by both `x` and `y` is looked for in.
const SQUARES: (usize, usize) = (220, 160);
/// The axes, when nothing says otherwise: from minus this to this.
const REACH: f64 = 10.;

/// What part of the plane is seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x: (f64, f64),
    pub y: (f64, f64),
}

impl View {
    /// With the point at `part` of its width and height staying where it is.
    pub fn zoomed(self, by: f64, part: (f64, f64)) -> Self {
        let axis = |(from, to): (f64, f64), part: f64| {
            let middle = from + (to - from) * part;
            let next = (middle + (from - middle) * by, middle + (to - middle) * by);
            let wide = next.1 - next.0;
            let far = next.0.abs().max(next.1.abs());

            // Further in, neighbouring numbers are the same.
            if wide > far * 1e-9 && wide > 1e-12 && far < 1e12 {
                next
            } else {
                (from, to)
            }
        };

        Self {
            x: axis(self.x, part.0),
            y: axis(self.y, part.1),
        }
    }

    /// Moved by these parts of its width and height.
    pub fn moved(self, x: f64, y: f64) -> Self {
        let (x, y) = ((self.x.1 - self.x.0) * x, (self.y.1 - self.y.0) * y);

        Self {
            x: (self.x.0 + x, self.x.1 + x),
            y: (self.y.0 + y, self.y.1 + y),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// `y` for every `x`.
    Up(Tree),
    /// `x` for every `y`.
    Along(Tree),
    /// Where both sides are the same.
    Both(Tree, Tree),
    Point(Tree, Tree),
}

/// What a line of the text is.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Blank,
    /// The number of its curve.
    Curve(usize),
    /// Gives a letter a number, or says what part is seen.
    Setting,
    Wrong(&'static str),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graph {
    curves: Vec<Shape>,
    rows: Vec<Row>,
    names: HashMap<String, Value>,
    x: Option<(f64, f64)>,
    y: Option<(f64, f64)>,
}

/// One curve in parts that hang together, or points.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn {
    pub lines: Vec<Vec<(f64, f64)>>,
    pub points: Vec<(f64, f64)>,
}

struct Letters<'a>(&'a HashMap<String, Value>);

impl Names for Letters<'_> {
    fn find(&self, name: &str) -> Option<Known> {
        (matches!(name, "x" | "y") || self.0.contains_key(name)).then_some(Known::Variable)
    }
}

struct At<'a> {
    names: &'a HashMap<String, Value>,
    x: f64,
    y: f64,
}

impl Scope for At<'_> {
    fn name(&self, name: &str) -> Option<Value> {
        match name {
            "x" => Some(Value::plain(self.x)),
            "y" => Some(Value::plain(self.y)),
            name => self.names.get(name).copied(),
        }
    }
}

/// TeX as this reads it: `\\frac{a}{b}` is `((a)/(b))`.
fn plain(text: &str) -> String {
    let mut text = text.replace('$', "");

    // From the innermost on: one in another is found after it.
    while let Some(at) = text.rfind("\\frac") {
        let rest = &text[at + 5..];
        let Some((above, after)) = braced(rest) else {
            break;
        };
        let Some((below, after)) = braced(after) else {
            break;
        };
        let made = format!("(({above})/({below})){after}");

        text.truncate(at);
        text.push_str(&made);
    }

    for (from, to) in [
        ("\\left", ""),
        ("\\right", ""),
        ("\\cdot", "*"),
        ("\\times", "*"),
        ("\\,", " "),
        ("\\", ""),
        ("{", "("),
        ("}", ")"),
        ("**", "^"),
        ("\u{b2}", "^2"),
        ("\u{b3}", "^3"),
        ("\u{3b8}", "x"),
    ] {
        text = text.replace(from, to);
    }

    text
}

/// What is in the braces `text` starts with, and what comes after.
fn braced(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start().strip_prefix('{')?;
    let mut deep = 0;

    for (at, letter) in text.char_indices() {
        match letter {
            '{' => deep += 1,
            '}' if deep == 0 => return Some((&text[..at], &text[at + 1..])),
            '}' => deep -= 1,
            _ => {}
        }
    }

    None
}

/// The tokens with everything written out that is only meant: `2x sin 3x` is
/// `2 * x * sin(3 * x)`, `|x|` is `abs(x)` and `xy` is `x * y`.
fn written_out(tokens: Vec<Lexed>, names: &dyn Names) -> Vec<Lexed> {
    let sign = |sign: char| Lexed {
        token: Token::Sign(sign),
        range: 0..0,
    };
    let word = |word: &str| Lexed {
        token: Token::Word(word.to_owned()),
        range: 0..0,
    };
    let is_known = |word: &str| names.find(word).is_some() || constant(word).is_some();
    let mut cut = Vec::new();

    for token in tokens {
        match token.word() {
            // Letters side by side that are nothing together.
            Some(letters)
                if !is_known(letters)
                    && !is_function(letters)
                    && letters
                        .chars()
                        .all(|letter| is_known(letter.encode_utf8(&mut [0; 4]))) =>
            {
                cut.extend(letters.chars().map(|letter| word(&letter.to_string())));
            }
            _ => cut.push(token),
        }
    }

    let mut out: Vec<Lexed> = Vec::new();
    // For every parenthesis that was put after a function: how deep it is in others.
    let mut owed: Vec<usize> = Vec::new();
    let mut bars = Vec::new();
    let mut deep = 0;
    let mut tokens = cut.into_iter().peekable();

    while let Some(token) = tokens.next() {
        let ends_thing = out.last().is_some_and(|last: &Lexed| {
            last.is_number()
                || last.is(')')
                || last.is('%')
                || last.is('\u{b0}')
                || last.word().is_some_and(is_known)
        });
        let bar = token.is('|');
        let closes_bar = bar && ends_thing && bars.last() == Some(&deep);
        let starts_thing = token.is_number()
            || token.is('(')
            || bar && !closes_bar
            || token
                .word()
                .is_some_and(|word| is_known(word) || is_function(word));
        // `sin 2x cos x`: the next function is not in this one.
        let next = token.word().is_some_and(is_function) && ends_thing;
        let stops = ['+', '-', '*', '/', ')', ',', '=']
            .iter()
            .any(|sign| token.is(*sign));

        // `sin -x`: that sign is its own.
        if (stops && ends_thing) || next || closes_bar {
            while owed.last() == Some(&deep) {
                owed.pop();
                deep -= 1;
                out.push(sign(')'));
            }
        }

        if starts_thing && ends_thing {
            out.push(sign('*'));
        }

        if closes_bar || bar && bars.last() == Some(&deep) && ends_thing {
            bars.pop();
            deep -= 1;
            out.push(sign(')'));
            continue;
        }

        if bar {
            out.push(word("abs"));
            out.push(sign('('));
            deep += 1;
            bars.push(deep);
            continue;
        }

        if token.is('(') {
            deep += 1;
        } else if token.is(')') {
            deep = deep.saturating_sub(1);
        }

        let calls = token.word().is_some_and(is_function)
            && tokens.peek().is_some_and(|next| !next.is('('));

        out.push(token);

        if calls {
            deep += 1;
            owed.push(deep);
            out.push(sign('('));
        }
    }

    out.extend(owed.iter().map(|_| sign(')')));
    out
}

fn uses(tree: &Tree, letter: &str) -> bool {
    match tree {
        Tree::Name(name) => name == letter,
        Tree::Percent(of)
        | Tree::Degrees(of)
        | Tree::Measure(of, _)
        | Tree::Negative(of)
        | Tree::Convert(of, _) => uses(of, letter),
        Tree::Pair(_, a, b) => uses(a, letter) || uses(b, letter),
        Tree::Call(_, of, other) => {
            uses(of, letter) || other.as_ref().is_some_and(|other| uses(other, letter))
        }
        Tree::Many(_, parts) => parts.iter().any(|part| uses(part, letter)),
        Tree::Number(_) | Tree::Run(_) | Tree::Cell(..) | Tree::Cells(_) => false,
    }
}

/// `f(x)`, `y`: what a line may give a value for every `x`.
fn is_height(tokens: &[Lexed]) -> bool {
    match tokens {
        [y] => y.word() == Some("y"),
        [name, open, x, close] => {
            name.word().is_some_and(|name| name.chars().count() == 1)
                && open.is('(')
                && x.word() == Some("x")
                && close.is(')')
        }
        _ => false,
    }
}

const NOT_READ: &str = "This is no equation with x and y";

impl Graph {
    /// Read `text`, one equation in a line. `known` are names with a value from elsewhere.
    pub fn read(text: &str, known: impl IntoIterator<Item = (String, Value)>) -> Self {
        let mut graph = Self {
            names: known
                .into_iter()
                .filter(|(name, _)| !matches!(name.as_str(), "x" | "y"))
                .collect(),
            ..Self::default()
        };
        let lines: Vec<&str> = text.lines().take(LINES).collect();
        // Letters first: one may be given below the line that uses it, and use another.
        let mut settings = vec![false; lines.len()];

        for _ in 0..3 {
            for (line, setting) in lines.iter().zip(&mut settings) {
                *setting |= graph.set(line);
            }
        }

        for (line, setting) in lines.into_iter().zip(settings) {
            let row = if line.trim().is_empty() {
                Row::Blank
            } else if setting {
                Row::Setting
            } else {
                match graph.curve(line) {
                    Some(shape) => {
                        graph.curves.push(shape);
                        Row::Curve(graph.curves.len() - 1)
                    }
                    None => Row::Wrong(NOT_READ),
                }
            };

            graph.rows.push(row);
        }

        graph
    }

    /// Whether `text` alone has something to draw. A name with a number is none.
    pub fn can_draw(text: &str) -> bool {
        !Self::read(text, []).curves.is_empty()
    }

    fn tree(&self, tokens: &[Lexed]) -> Option<Tree> {
        let letters = Letters(&self.names);
        let tokens = written_out(tokens.to_vec(), &letters);

        (!tokens.is_empty())
            .then(|| read_sum(&tokens, &letters))
            .flatten()
            .map(|read| read.tree)
    }

    fn number(&self, tokens: &[Lexed]) -> Option<f64> {
        let tree = self.tree(tokens)?;

        (!uses(&tree, "x") && !uses(&tree, "y"))
            .then(|| self.at(&tree, 0., 0.))
            .flatten()
    }

    /// `a = 2`, or `x: -5 .. 5`.
    fn set(&mut self, line: &str) -> bool {
        if line.len() > LONG {
            return false;
        }

        if let Some((axis, range)) = line.split_once(':')
            && let Some((from, to)) = range.split_once("..")
            && let axis @ ("x" | "y") = axis.trim()
            && let Some(from) = self.number(&lex(&plain(from)))
            && let Some(to) = self.number(&lex(&plain(to)))
            && to - from > 1e-9
        {
            *(if axis == "x" {
                &mut self.x
            } else {
                &mut self.y
            }) = Some((from, to));
            return true;
        }

        let tokens = lex(&plain(line));
        let [name, equals, rest @ ..] = tokens.as_slice() else {
            return false;
        };
        let Some(name) = name
            .word()
            .filter(|name| !name.chars().all(|letter| matches!(letter, 'x' | 'y')))
            .filter(|name| !is_function(name))
        else {
            return false;
        };

        if !equals.is('=') {
            return false;
        }

        match self.number(rest) {
            Some(value) => {
                self.names.insert(name.to_owned(), Value::plain(value));
                true
            }
            None => false,
        }
    }

    fn curve(&self, line: &str) -> Option<Shape> {
        if line.len() > LONG {
            return None;
        }

        let tokens = lex(&plain(line));

        if let [open, within @ .., close] = tokens.as_slice()
            && open.is('(')
            && close.is(')')
            && let Some(at) = within.iter().position(|token| token.is(','))
            && let Some(x) = self.tree(&within[..at])
            && let Some(y) = self.tree(&within[at + 1..])
        {
            let free = |tree: &Tree| uses(tree, "x") || uses(tree, "y");

            return (!free(&x) && !free(&y)).then_some(Shape::Point(x, y));
        }

        let Some(at) = tokens.iter().position(|token| token.is('=')) else {
            // `sin x` alone.
            return self
                .tree(&tokens)
                .filter(|tree| uses(tree, "x") && !uses(tree, "y"))
                .map(Shape::Up);
        };
        let (left, right) = (&tokens[..at], &tokens[at + 1..]);
        let other = self.tree(right)?;

        if is_height(left) && !uses(&other, "y") {
            return Some(Shape::Up(other));
        }

        if let [x] = left
            && x.word() == Some("x")
            && !uses(&other, "x")
        {
            return Some(Shape::Along(other));
        }

        let tree = self.tree(left)?;
        let free = [&tree, &other]
            .iter()
            .any(|tree| uses(tree, "x") || uses(tree, "y"));

        free.then_some(Shape::Both(tree, other))
    }

    /// The lines of the text: what each is.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// How many curves there are.
    pub fn len(&self) -> usize {
        self.curves.len()
    }

    pub fn is_empty(&self) -> bool {
        self.curves.is_empty()
    }

    fn at(&self, tree: &Tree, x: f64, y: f64) -> Option<f64> {
        let scope = At {
            names: &self.names,
            x,
            y,
        };

        work(tree, &scope)
            .ok()
            .map(|value| value.number)
            .filter(|number| number.is_finite())
    }

    /// The height of the curve `curve` at `x`, when it has one for every `x`.
    pub fn height(&self, curve: usize, x: f64) -> Option<f64> {
        match self.curves.get(curve)? {
            Shape::Up(tree) => self.at(tree, x, 0.),
            _ => None,
        }
    }

    /// What to look at first, on a sheet `tall` times as high as it is wide.
    pub fn view(&self, tall: f64) -> View {
        let points: Vec<(f64, f64)> = self
            .curves
            .iter()
            .filter_map(|shape| match shape {
                Shape::Point(x, y) => Some((self.at(x, 0., 0.)?, self.at(y, 0., 0.)?)),
                _ => None,
            })
            .collect();
        let far = |start: f64, of: fn(&(f64, f64)) -> f64| {
            points
                .iter()
                .map(|point| of(point).abs() * 1.2)
                .fold(start, f64::max)
        };
        let x = self.x.unwrap_or_else(|| {
            let far = far(REACH, |point| point.0);

            (-far, far)
        });
        let half = (x.1 - x.0) * tall / 2.;
        let even = (-half, half);
        let y = self.y.unwrap_or_else(|| {
            let mut heights: Vec<f64> = (0..self.curves.len())
                .flat_map(|curve| (0..=200).map(move |step| (curve, f64::from(step) / 200.)))
                .filter_map(|(curve, part)| self.height(curve, x.0 + (x.1 - x.0) * part))
                .chain(points.iter().map(|point| point.1))
                .collect();

            heights.sort_by(f64::total_cmp);

            let Some((low, high)) = heights
                .get(heights.len() / 20)
                .copied()
                .zip(heights.get((heights.len() * 19 / 20).min(heights.len().wrapping_sub(1))))
                .map(|(low, high)| (low, *high))
            else {
                return even;
            };
            let seen = heights
                .iter()
                .filter(|height| (even.0..=even.1).contains(*height))
                .count();
            let flat = high - low < half * 0.1 && high.abs().max(low.abs()) < half * 0.1;

            // The same step on both axes, unless next to nothing would be seen of the curves.
            if seen * 8 >= heights.len() && !(flat && high > low) {
                return even;
            }

            let (low, high) = (low.min(0.), high.max(0.));
            let room = ((high - low) * 0.08).max(1e-9);

            (low - room, high + room)
        });

        View { x, y }
    }

    /// The curves as far as they are in `view`, on a sheet `across` dots wide.
    pub fn draw(&self, view: View, across: usize) -> Vec<Drawn> {
        let across = across.clamp(16, 2000);

        self.curves
            .iter()
            .map(|shape| match shape {
                Shape::Up(tree) => Drawn {
                    lines: self.follow(view.x, view.y, across, |x| self.at(tree, x, 0.)),
                    ..Drawn::default()
                },
                Shape::Along(tree) => Drawn {
                    lines: self
                        .follow(view.y, view.x, across, |y| self.at(tree, 0., y))
                        .into_iter()
                        .map(|line| line.into_iter().map(|(y, x)| (x, y)).collect())
                        .collect(),
                    ..Drawn::default()
                },
                Shape::Both(a, b) => Drawn {
                    lines: outline(view, |x, y| Some(self.at(a, x, y)? - self.at(b, x, y)?)),
                    ..Drawn::default()
                },
                Shape::Point(x, y) => Drawn {
                    points: self
                        .at(x, 0., 0.)
                        .zip(self.at(y, 0., 0.))
                        .into_iter()
                        .collect(),
                    ..Drawn::default()
                },
            })
            .collect()
    }

    /// `of` from one end to the other, in parts: apart where it has no value and where it jumps.
    fn follow(
        &self,
        (from, to): (f64, f64),
        seen: (f64, f64),
        steps: usize,
        of: impl Fn(f64) -> Option<f64>,
    ) -> Vec<Vec<(f64, f64)>> {
        let high = seen.1 - seen.0;
        // Far out of sight all is the same; what draws it need not know such numbers.
        let near = |value: f64| value.clamp(seen.0 - high * 4., seen.1 + high * 4.);
        let mut lines = Vec::new();
        let mut line: Vec<(f64, f64)> = Vec::new();
        let mut before: Option<(f64, Option<f64>)> = None;

        for step in 0..=steps {
            let x = from + (to - from) * step as f64 / steps as f64;
            let now = of(x);

            match (before, now) {
                (Some((last, Some(old))), Some(new)) => {
                    if (new - old).abs() > high * 0.5 && jumps((last, old), (x, new), &of) {
                        lines.push(std::mem::take(&mut line));
                    }
                }
                // It ends or starts in between: `sqrt x` at 0.
                (Some((last, Some(_))), None) => {
                    if let Some((x, y)) = edge(last, x, &of) {
                        line.push((x, near(y)));
                    }

                    lines.push(std::mem::take(&mut line));
                }
                (Some((last, None)), Some(_)) => {
                    if let Some((x, y)) = edge(x, last, &of) {
                        line.push((x, near(y)));
                    }
                }
                _ => {}
            }

            if let Some(now) = now {
                line.push((x, near(now)));
            }

            before = Some((x, now));
        }

        lines.push(line);
        lines.retain(|line| line.len() > 1);
        lines
    }
}

/// Whether a curve is torn between two points: halving the way does not halve the height.
fn jumps(mut a: (f64, f64), mut b: (f64, f64), of: &impl Fn(f64) -> Option<f64>) -> bool {
    let whole = (b.1 - a.1).abs();

    for _ in 0..24 {
        let middle = (a.0 + b.0) / 2.;
        let Some(height) = of(middle) else {
            return true;
        };

        if (height - a.1).abs() > (b.1 - height).abs() {
            b = (middle, height);
        } else {
            a = (middle, height);
        }
    }

    (b.1 - a.1).abs() > whole * 0.4
}

/// The last place with a value on the way from `with` to `without`.
fn edge(mut with: f64, mut without: f64, of: &impl Fn(f64) -> Option<f64>) -> Option<(f64, f64)> {
    for _ in 0..40 {
        let middle = (with + without) / 2.;

        if of(middle).is_some() {
            with = middle;
        } else {
            without = middle;
        }
    }

    of(with).map(|height| (with, height))
}

/// Where `of` is nothing, as short lines through squares over the whole view.
fn outline(view: View, of: impl Fn(f64, f64) -> Option<f64>) -> Vec<Vec<(f64, f64)>> {
    let (wide, high) = SQUARES;
    // Not on the lines people think in: a curve through the corners of the squares is torn.
    let at = |(from, to): (f64, f64), step: usize, of: usize| {
        from + (to - from) * (step as f64 - 0.271) / (of as f64 - 0.5)
    };
    let row = |down: usize| -> Vec<Option<f64>> {
        (0..=wide)
            .map(|step| of(at(view.x, step, wide), at(view.y, down, high)))
            .collect()
    };
    let mut lines = Vec::new();
    let mut above = row(0);

    for down in 0..high {
        let below = row(down + 1);

        for step in 0..wide {
            let corners = [
                (step, down, above[step]),
                (step + 1, down, above[step + 1]),
                (step + 1, down + 1, below[step + 1]),
                (step, down + 1, below[step]),
            ];
            let mut crossed = Vec::with_capacity(4);

            for side in 0..4 {
                let (a, b) = (corners[side], corners[(side + 1) % 4]);

                if let (Some(old), Some(new)) = (a.2, b.2)
                    && (old < 0.) != (new < 0.)
                {
                    let part = old / (old - new);
                    let place = |corner: (usize, usize, Option<f64>)| {
                        (at(view.x, corner.0, wide), at(view.y, corner.1, high))
                    };
                    let (from, to) = (place(a), place(b));
                    let on = (
                        from.0 + (to.0 - from.0) * part,
                        from.1 + (to.1 - from.1) * part,
                    );

                    // `1/x = y` changes its sign at 0 without being nothing there.
                    if of(on.0, on.1).is_some_and(|rest| rest.abs() <= old.abs().max(new.abs())) {
                        crossed.push(on);
                    }
                }
            }

            for pair in crossed.chunks_exact(2) {
                lines.push(pair.to_vec());
            }
        }

        above = below;
    }

    lines
}

/// Where the lines of an axis go: 1, 2 or 5 times a power of ten apart, about `count` of them.
pub fn ticks((from, to): (f64, f64), count: usize) -> Vec<f64> {
    let rough = (to - from) / count.max(1) as f64;

    if !rough.is_finite() || rough <= 0. {
        return Vec::new();
    }

    let power = 10_f64.powf(rough.log10().floor());
    let step = [1., 2., 5., 10.]
        .into_iter()
        .map(|times| times * power)
        .find(|step| *step >= rough)
        .unwrap_or(10. * power);
    let first = (from / step).ceil();
    let last = (to / step).floor();

    (0..=(last - first).clamp(0., 200.) as usize)
        .map(|at| (first + at as f64) * step)
        .map(|tick| if tick.abs() < step / 2. { 0. } else { tick })
        .filter(|tick| (from..=to).contains(tick))
        .collect()
}

/// A number beside an axis or at the pointer, when `step` is a small part of what is seen.
pub fn label(number: f64, step: f64) -> String {
    let far = number.abs();

    if number == 0. || far < step * 1e-3 {
        return "0".to_owned();
    }

    if !(1e-4..1e6).contains(&far) {
        let text = format!("{number:.2e}");

        return match text.split_once('e') {
            Some((digits, power)) if digits.contains('.') => format!(
                "{}e{power}",
                digits.trim_end_matches('0').trim_end_matches('.')
            ),
            _ => text,
        };
    }

    let places = (-step.log10().floor()).clamp(0., 9.) as usize;
    let text = format!("{number:.places$}");

    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Graph {
        Graph::read(text, [])
    }

    fn height(text: &str, x: f64) -> Option<f64> {
        read(text).height(0, x)
    }

    #[track_caller]
    fn near(text: &str, x: f64, y: f64) {
        let found = height(text, x);

        assert!(
            found.is_some_and(|found| (found - y).abs() < 1e-9),
            "{text} at {x}: {found:?}, not {y}"
        );
    }

    const SQUARE: View = View {
        x: (-10., 10.),
        y: (-10., 10.),
    };

    #[test]
    fn functions_are_read_as_people_write_them() {
        near("y = x^2", 3., 9.);
        near("x^2", -3., 9.);
        near("f(x) = 2x + 1", 3., 7.);
        near("y = -x^2", 3., -9.);
        near("y = 3x^2 - 2x(x + 1)", 2., 0.);
        near("y = sin x", 1., 1_f64.sin());
        near("y = sin 2x + 1", 1., 2_f64.sin() + 1.);
        near("y = 2 sin(x) cos(x)", 1., 2_f64.sin());
        near("y = 2 sin x cos x", 1., 2_f64.sin());
        near("y = sin -x", 1., (-1_f64).sin());
        near("y = (x + 1)(x - 1)", 3., 8.);
        near("y = |x - 5| + 1", 3., 3.);
        near("y = 2|x|", -3., 6.);
        near("y = e^x", 1., std::f64::consts::E);
        near("y = 2pi x", 1., std::f64::consts::TAU);
        near("y = x\u{b2} / 2", 4., 8.);
        near(r"y = \frac{x^2}{\frac{1}{2}} + \sqrt{x} \cdot 2", 4., 36.);
        near("y = sqrt x", 9., 3.);
        assert_eq!(height("y = 1/x", 0.), None);
        assert_eq!(height("y = sqrt x", -1.), None);
    }

    #[test]
    fn letters_have_their_numbers_from_other_lines_and_the_note() {
        near("y = a x + b\na = 2\nb = a + 1", 3., 9.);

        let known = [
            ("rate".to_owned(), Value::plain(4.)),
            ("x".to_owned(), Value::plain(9.)),
        ];
        let graph = Graph::read("y = rate * x\nwords only\n\ny = q x", known);

        assert_eq!(graph.height(0, 2.), Some(8.));
        assert_eq!(
            graph.rows(),
            [
                Row::Curve(0),
                Row::Wrong(NOT_READ),
                Row::Blank,
                Row::Wrong(NOT_READ)
            ]
        );
    }

    #[test]
    fn only_equations_can_be_drawn() {
        for text in ["", "rent = 500", "Buy milk", "5 = 5", "240 * 1.13 =", "y ="] {
            assert!(!Graph::can_draw(text), "{text}");
        }

        for text in [
            "y = 2",
            "x = 3",
            "x = y^2",
            "x^2 + y^2 = 25",
            "(1, 2)",
            "xy = 4",
        ] {
            assert!(Graph::can_draw(text), "{text}");
        }
    }

    #[test]
    fn a_circle_is_round() {
        let drawn = read("x^2 + y^2 = 25").draw(SQUARE, 400);
        let lines = &drawn[0].lines;

        assert!(lines.len() > 100);
        assert!(
            lines
                .iter()
                .flatten()
                .all(|(x, y)| (x.hypot(*y) - 5.).abs() < 0.02)
        );
    }

    #[test]
    fn a_curve_is_apart_where_it_jumps() {
        let parts = |text: &str| read(text).draw(SQUARE, 400)[0].lines.len();

        assert_eq!(parts("y = x^3"), 1);
        assert_eq!(parts("y = 40x"), 1);
        assert_eq!(parts("y = 1/x"), 2);
        // At pi/2 and every pi from there.
        assert_eq!(parts("y = tan x"), 7);
        // The fifth step is only the last point.
        assert_eq!(parts("y = 20 floor(x / 5)"), 4);
    }

    #[test]
    fn a_root_starts_where_it_starts() {
        let drawn = read("y = sqrt(x - 0.3)").draw(SQUARE, 100);
        let first = drawn[0].lines[0][0];

        assert!((first.0 - 0.3).abs() < 1e-6 && first.1 < 1e-3, "{first:?}");
    }

    #[test]
    fn what_is_seen_fits_the_curves() {
        // Round things stay round.
        assert_eq!(
            read("x^2 + y^2 = 25").view(0.5),
            View {
                x: (-10., 10.),
                y: (-5., 5.)
            }
        );
        assert_eq!(read("y = x^2").view(0.5).y, (-5., 5.));

        let money = read("y = 25000 * 1.1^x").view(0.5);

        assert!(money.y.1 > 50_000. && money.y.0 < 0.);
        assert_eq!(read("y = x\nx: 0 .. 4\ny: -1 .. 2pi").view(1.).x, (0., 4.));

        let far = read("(30, 200)").view(0.5);

        assert!(far.x.1 > 30. && far.y.1 > 200.);
    }

    #[test]
    fn the_point_under_the_mouse_stays_when_zooming() {
        let zoomed = SQUARE.zoomed(0.5, (0.25, 0.5));

        assert_eq!(zoomed.x, (-7.5, 2.5));
        assert_eq!(zoomed.y, (-5., 5.));

        let mut deep = SQUARE;

        for _ in 0..500 {
            deep = deep.zoomed(0.5, (0.3, 0.3));
        }

        assert!(deep.x.1 > deep.x.0);
        assert_eq!(SQUARE.moved(0.1, -0.1).x, (-8., 12.));
    }

    #[test]
    fn the_axes_have_round_numbers() {
        assert_eq!(ticks((-10., 10.), 8), [-10., -5., 0., 5., 10.]);
        assert_eq!(
            ticks((0., 1.), 5),
            [0., 0.2, 0.4, 0.6000000000000001, 0.8, 1.]
        );
        assert!(ticks((0., 0.), 5).is_empty());
        assert_eq!(label(0.6000000000000001, 0.2), "0.6");
        assert_eq!(label(1500., 500.), "1500");
        assert_eq!(label(2_500_000., 500_000.), "2.5e6");
        assert_eq!(label(1e-17, 0.2), "0");
    }

    #[test]
    fn nonsense_ends() {
        for text in [
            "y = ((((",
            "y = |||",
            "|",
            "\\frac{",
            "y = sin",
            "y = sin sin sin x",
            "(,)",
            "x: ..",
            "y = )x(",
            "== = =",
        ] {
            let graph = read(text);

            graph.draw(graph.view(0.5), 100);
        }

        read(&"(".repeat(300));
        read(&"\\frac{1}{".repeat(60));
    }
}

// endregion: --- Tests
