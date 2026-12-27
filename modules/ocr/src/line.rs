//! The words of one line. The network goes along it in small steps and says for each which letter it sees, or
//! none.

use crate::{Page, Place, Result, Word, engine};
use rten::{Model, RunOptions, ThreadPool, ValueOrView};
use rten_tensor::{NdTensor, prelude::*};
use std::sync::Arc;

/// How high a line is for the network.
const HIGH: usize = 48;
const LONGEST: usize = 3200;
/// The box around a line is higher than its letters by this part, above and below.
const AROUND: f32 = 0.14;

pub struct Threads(Arc<ThreadPool>);

impl Threads {
    /// Only the one that asks.
    #[cfg_attr(target_family = "wasm", expect(dead_code))]
    pub fn one() -> Self {
        Self(Arc::new(ThreadPool::with_num_threads(1)))
    }
}

pub struct Reader {
    model: Model,
    /// What the steps after "none" mean. The last one is a space, and is not in it.
    letters: Vec<char>,
    /// It is sure when it is sure of the digits: a comma or a dot is known from the rest of a table.
    only_digits: bool,
}

impl Reader {
    pub fn new(model: Model, letters: &str) -> Self {
        Self {
            model,
            letters: letters
                .lines()
                .filter_map(|line| line.chars().next())
                .collect(),
            only_digits: false,
        }
    }

    /// One that reads numbers.
    pub fn of_numbers(model: Model, letters: &str) -> Self {
        Self {
            only_digits: true,
            ..Self::new(model, letters)
        }
    }

    /// Its words, and how sure the least sure letter is.
    pub fn read(
        &self,
        page: Page,
        place: &Place,
        threads: Option<&Threads>,
    ) -> Result<(Vec<Word>, f32)> {
        let [left, top, right, bottom] = place.at;
        let long = ((right - left) / (bottom - top).max(1.0) * HIGH as f32).ceil() as usize;
        let wide = long.clamp(16, LONGEST).next_multiple_of(8);
        let dots = page.part(place, (wide, HIGH), |value, _| value / 127.5 - 1.0);
        let input = NdTensor::from_data([1, 3, HIGH, wide], dots);
        let options = threads.map(|threads| {
            let mut options = RunOptions::default();

            options.thread_pool = Some(threads.0.clone());
            options
        });
        let found: NdTensor<f32, 3> = self
            .model
            .run_one(ValueOrView::from(input.view()), options)
            .map_err(engine)?
            .try_into()
            .map_err(engine)?;
        let [_, steps, kinds] = found.shape();

        if kinds != self.letters.len() + 2 {
            return Err(engine("the reader knows other letters"));
        }

        let best: Vec<(usize, f32)> = found
            .to_vec()
            .chunks_exact(kinds)
            .map(|step| {
                step.iter()
                    .copied()
                    .enumerate()
                    .fold(
                        (0, f32::MIN),
                        |best, next| if next.1 > best.1 { next } else { best },
                    )
            })
            .collect();
        let step = (right - left) / steps.max(1) as f32;
        let edge = (bottom - top) * AROUND;

        Ok(self.words(&best, |from, to| {
            let (from, to) = (
                (from as f32 - 0.3).mul_add(step, left),
                (to as f32 + 1.3).mul_add(step, left),
            );
            let down = place.down(f32::midpoint(from, to));

            [from, top + edge + down, to, bottom - edge + down]
        }))
    }

    /// The same letter in steps after each other is one, unless there is none between them.
    fn words(
        &self,
        steps: &[(usize, f32)],
        place: impl Fn(usize, usize) -> [f32; 4],
    ) -> (Vec<Word>, f32) {
        struct Open {
            text: String,
            sum: f32,
            from: usize,
            to: usize,
        }

        let mut out = Vec::new();
        let mut least: f32 = 1.0;
        let mut open: Option<Open> = None;
        let mut last = 0;
        let close = |open: Option<Open>, out: &mut Vec<Word>| {
            if let Some(Open {
                text,
                sum,
                from,
                to,
            }) = open
            {
                out.push(Word {
                    sure: sum / text.chars().count() as f32,
                    text,
                    at: place(from, to),
                    start: false,
                });
            }
        };

        for (at, &(kind, sure)) in steps.iter().enumerate() {
            if kind == 0 {
                last = 0;
                continue;
            }

            let is_same = std::mem::replace(&mut last, kind) == kind;
            let Some(&letter) = self.letters.get(kind - 1).filter(|c| !c.is_whitespace()) else {
                close(open.take(), &mut out);
                continue;
            };

            if is_same {
                if let Some(open) = &mut open {
                    open.to = at;
                }

                continue;
            }

            if !self.only_digits || letter.is_numeric() {
                least = least.min(sure);
            }

            let word = open.get_or_insert_with(|| Open {
                text: String::new(),
                sum: 0.0,
                from: at,
                to: at,
            });

            word.text.push(letter);
            word.sum += sure;
            word.to = at;
        }

        close(open, &mut out);

        // Among letters that it does not know some still look like known ones: no word is surer than its line.
        let (sum, all) = out.iter().fold((0.0, 0.0), |(sum, all), word| {
            let long = word.text.chars().count() as f32;

            (word.sure.mul_add(long, sum), all + long)
        });

        for word in &mut out {
            word.sure = word.sure.min(sum / all);
        }

        (out, least)
    }
}
