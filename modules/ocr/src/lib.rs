//! Reads the printed words in a picture: one small neural network finds where writing is, a quick one reads
//! each line, and a larger one reads again what the quick one is not sure of. They know Latin letters, digits
//! and signs. A small one knows the digits of Devanagari. Everything happens on the device ([`models/README.md`](../models/README.md)).

mod find;
mod line;
mod order;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub mod web;

use rten::{Model, ModelOptions};
use serde::{Deserialize, Serialize};

const QUICK_LETTERS: &str = include_str!("../models/quick.txt");
const SURE_LETTERS: &str = include_str!("../models/sure.txt");
const NUMERALS_LETTERS: &str = include_str!("../models/numerals.txt");
/// What that one says for any letter that is no digit.
const OTHER: char = '?';
/// Surer than this of every letter, no other digits are looked for.
const CERTAIN: f32 = 0.97;
/// So sure has to be who reads those.
const NUMERAL: f32 = 0.5;
/// And of a number that is as short as a blurred word can look.
const SHORT_NUMERAL: f32 = 0.9;
/// When the quick one is less sure of a single letter, the line is read again.
const DOUBT: f32 = 0.8;

#[derive(Debug, thiserror::Error)]
pub enum Fault {
    #[error("the picture cannot be used")]
    Picture,
    #[error("the words could not be read: {0}")]
    Engine(String),
}

pub type Result<T> = std::result::Result<T, Fault>;

pub(crate) fn engine(fault: impl std::fmt::Display) -> Fault {
    Fault::Engine(fault.to_string())
}

/// The same as a word of `aujar-pdf`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    /// From 0 to 1.
    pub sure: f32,
    /// Left, top, right, bottom, in dots.
    pub at: [f32; 4],
    /// It is the first of its line.
    pub start: bool,
}

/// Dots, four bytes each: red, green, blue and one that is not looked at.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    wide: usize,
    high: usize,
    dots: &'a [u8],
}

impl<'a> Page<'a> {
    pub fn new(wide: usize, high: usize, dots: &'a [u8]) -> Result<Self> {
        let fits = wide > 0
            && high > 0
            && wide.checked_mul(high).and_then(|all| all.checked_mul(4)) == Some(dots.len());

        fits.then_some(Self { wide, high, dots })
            .ok_or(Fault::Picture)
    }

    /// Between four dots.
    fn at(&self, x: f32, y: f32, color: usize) -> f32 {
        let x = x.clamp(0.0, (self.wide - 1) as f32);
        let y = y.clamp(0.0, (self.high - 1) as f32);
        let (left, top) = (x as usize, y as usize);
        let (right, under) = ((left + 1).min(self.wide - 1), (top + 1).min(self.high - 1));
        let (along, down) = (x.fract(), y.fract());
        let dot = |x: usize, y: usize| f32::from(self.dots[(y * self.wide + x) * 4 + color]);
        let row = |y: usize| dot(left, y).mul_add(1.0 - along, dot(right, y) * along);

        row(top).mul_add(1.0 - down, row(under) * down)
    }

    /// A part of it in another size, as the networks want it: blue, green, then red, all of one after the other.
    fn part(
        &self,
        place: &Place,
        (wide, high): (usize, usize),
        value: impl Fn(f32, usize) -> f32,
    ) -> Vec<f32> {
        let [left, top, right, bottom] = place.at;
        let across = (right - left) / wide as f32;
        let down = (bottom - top) / high as f32;
        // Smaller: the middle of several, so that thin strokes stay.
        let many = (across.max(down).ceil() as usize).clamp(1, 3);
        let step = |at: usize, part: usize| at as f32 + (part as f32 + 0.5) / many as f32;
        let mut out = Vec::with_capacity(3 * wide * high);
        let bends: Vec<f32> = (0..wide)
            .map(|x| place.down(step(x, 0).mul_add(across, left)))
            .collect();

        for color in 0..3 {
            for y in 0..high {
                for (x, bend) in bends.iter().enumerate() {
                    let mut sum = 0.0;

                    for by in 0..many {
                        for beside in 0..many {
                            sum += self.at(
                                step(x, beside).mul_add(across, left) - 0.5,
                                step(y, by).mul_add(down, top) - 0.5 + bend,
                                2 - color,
                            );
                        }
                    }

                    out.push(value(sum / (many * many) as f32, color));
                }
            }
        }

        out
    }
}

fn load(model: Vec<u8>) -> Result<Model> {
    let mut options = ModelOptions::with_all_ops();

    options.prepack_weights(true);
    options.load(model).map_err(engine)
}

/// The files of `models/`, as they are. They are not in here: the page and the program share them.
#[derive(Debug)]
pub struct Models {
    pub find: Vec<u8>,
    pub quick: Vec<u8>,
    pub sure: Vec<u8>,
    pub numerals: Vec<u8>,
}

/// How many places along a line say how far it is bent there.
pub const BENDS: usize = 8;
const FLAT: [f32; BENDS] = [0.0; BENDS];

/// Where a line is. The pages of a book are never quite flat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Left, top, right, bottom, as if it were straight.
    pub at: [f32; 4],
    /// So much further down it is, from the left to the right.
    pub bend: [f32; BENDS],
}

impl Place {
    /// How much further down it is at `x`.
    fn down(&self, x: f32) -> f32 {
        let part = (x - self.at[0]) / (self.at[2] - self.at[0]).max(1.0) * BENDS as f32 - 0.5;
        let part = part.clamp(0.0, (BENDS - 1) as f32);
        let one = part as usize;
        let two = (one + 1).min(BENDS - 1);

        self.bend[one].mul_add(1.0 - part.fract(), self.bend[two] * part.fract())
    }
}

/// And whether it goes on with the one before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub place: Place,
    pub start: bool,
}

pub struct Reader {
    find: Model,
    quick: line::Reader,
    sure: line::Reader,
    numerals: line::Reader,
}

/// Nothing but numbers in digits of Devanagari. Two of those look like Latin ones, and say nothing alone.
fn are_numbers(words: &[Word]) -> bool {
    let is_own = |c: char| matches!(c, '\u{967}' | '\u{968}' | '\u{96a}'..='\u{96f}');

    words.iter().any(|word| word.text.contains(is_own))
        && words.iter().all(|word| !word.text.contains(OTHER))
}

impl Reader {
    pub fn new(
        Models {
            find,
            quick,
            sure,
            numerals,
        }: Models,
    ) -> Result<Self> {
        Ok(Self {
            find: load(find)?,
            quick: line::Reader::new(load(quick)?, QUICK_LETTERS),
            sure: line::Reader::new(load(sure)?, SURE_LETTERS),
            numerals: line::Reader::of_numbers(load(numerals)?, NUMERALS_LETTERS),
        })
    }

    /// All words of the page, line after line.
    pub fn read(&self, page: Page) -> Result<Vec<Word>> {
        Ok(self.words(page, &self.find(page)?)?.concat())
    }

    /// Where writing is, in the order in which it is read.
    pub fn find(&self, page: Page) -> Result<Vec<Line>> {
        let lines = order::sorted(find::lines(&self.find, page)?);
        let starts = order::starts(&lines);

        Ok(lines
            .into_iter()
            .zip(starts)
            .map(|(place, start)| Line { place, start })
            .collect())
    }

    /// The words of each of these lines.
    pub fn words(&self, page: Page, lines: &[Line]) -> Result<Vec<Vec<Word>>> {
        let mut all = self.all(page, lines)?;

        for (words, line) in all.iter_mut().zip(lines) {
            if let Some(word) = words.first_mut() {
                word.start = line.start;
            }
        }

        Ok(all)
    }

    fn line(
        &self,
        page: Page,
        place: &Place,
        threads: Option<&line::Threads>,
    ) -> Result<Vec<Word>> {
        let (words, least) = self.quick.read(page, place, threads)?;

        if least < CERTAIN {
            let (numbers, least) = self.numerals.read(page, place, threads)?;

            let digits = numbers
                .iter()
                .flat_map(|word| word.text.chars())
                .filter(|c| c.is_numeric())
                .count();
            let enough = if digits < 4 { SHORT_NUMERAL } else { NUMERAL };

            if least >= enough && are_numbers(&numbers) {
                return Ok(numbers);
            }
        }

        if least >= DOUBT && !words.is_empty() {
            return Ok(words);
        }

        let (words, _) = self.sure.read(page, place, threads)?;

        // Something is written there, in letters that it does not know: as much as fits, and not sure at all.
        Ok(if words.is_empty() {
            let at = place.at;
            let long = (at[2] - at[0]) / (at[3] - at[1]).max(1.0) * 1.5;

            vec![Word {
                text: "?".repeat((long as usize).clamp(1, 100)),
                sure: 0.0,
                at,
                start: false,
            }]
        } else {
            words
        })
    }

    #[cfg(target_family = "wasm")]
    fn all(&self, page: Page, lines: &[Line]) -> Result<Vec<Vec<Word>>> {
        lines
            .iter()
            .map(|line| self.line(page, &line.place, None))
            .collect()
    }

    /// Several lines at the same time: that is faster than several processors for one short line.
    #[cfg(not(target_family = "wasm"))]
    fn all(&self, page: Page, lines: &[Line]) -> Result<Vec<Vec<Word>>> {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let many = std::thread::available_parallelism().map_or(1, usize::from);
        let next = AtomicUsize::new(0);
        let work = || {
            let alone = line::Threads::one();
            let mut out = Vec::new();

            while let Some((index, line)) = {
                let index = next.fetch_add(1, Ordering::Relaxed);

                lines.get(index).map(|line| (index, line))
            } {
                out.push((index, self.line(page, &line.place, Some(&alone))?));
            }

            Ok::<_, Fault>(out)
        };
        let parts = std::thread::scope(|scope| {
            let all: Vec<_> = (0..many.min(lines.len()).max(1))
                .map(|_| scope.spawn(work))
                .collect();

            all.into_iter()
                .map(|one| one.join().map_err(|_| engine("it stopped"))?)
                .collect::<Result<Vec<_>>>()
        })?;
        let mut out: Vec<(usize, Vec<Word>)> = parts.into_iter().flatten().collect();

        out.sort_unstable_by_key(|(index, _)| *index);
        Ok(out.into_iter().map(|(_, words)| words).collect())
    }
}
