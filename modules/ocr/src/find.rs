//! Where writing is: a network says for each dot how likely it is part of a line, and those together are one.

use crate::{BENDS, FLAT, Page, Place, Result, engine};
use rten::{Model, ValueOrView};
use rten_tensor::{NdTensor, prelude::*};

/// The longer side of what it looks at. With less, small print is lost.
const LONGER: f32 = 1280.0;
/// A small picture is not made larger than this.
const LARGER: f32 = 1.5;
/// The network wants whole steps of this.
const STEP: usize = 32;
const LIKELY: f32 = 0.2;
/// So likely is a line on the whole.
const SURE: f32 = 0.45;
/// It finds the middle of a line, which is larger by this part of area to edge.
const MORE: f32 = 1.4;
/// A line that goes up or down by more than this part of its height is followed.
const BENT: f32 = 0.3;
/// What each color has on the whole, and how far it goes from that: as the network has learned.
const MIDDLE: [f32; 3] = [0.485, 0.456, 0.406];
const WIDTH: [f32; 3] = [0.229, 0.224, 0.225];

/// Where each line is.
pub fn lines(model: &Model, page: Page) -> Result<Vec<Place>> {
    let by = (LONGER / page.wide.max(page.high) as f32).min(LARGER);
    let size = |long: usize| ((long as f32 * by / STEP as f32).round() as usize).max(1) * STEP;
    let (wide, high) = (size(page.wide), size(page.high));
    let whole = Place {
        at: [0.0, 0.0, page.wide as f32, page.high as f32],
        bend: FLAT,
    };
    let dots = page.part(&whole, (wide, high), |value, color| {
        (value / 255.0 - MIDDLE[color]) / WIDTH[color]
    });
    let input = NdTensor::from_data([1, 3, high, wide], dots);
    let found: NdTensor<f32, 4> = model
        .run_one(ValueOrView::from(input.view()), None)
        .map_err(engine)?
        .try_into()
        .map_err(engine)?;
    let found = found.to_vec();

    if found.len() != wide * high {
        return Err(engine("the finder gave something else"));
    }

    let (across, down) = (
        page.wide as f32 / wide as f32,
        page.high as f32 / high as f32,
    );

    Ok(together(&found, wide)
        .into_iter()
        .map(
            |Place {
                 at: [left, top, right, bottom],
                 bend,
             }| Place {
                at: [
                    (left * across).max(0.0),
                    (top * down).max(0.0),
                    (right * across).min(page.wide as f32),
                    (bottom * down).min(page.high as f32),
                ],
                bend: bend.map(|by| by * down),
            },
        )
        .collect())
}

/// Dots that touch each other, as a box around them.
fn together(likely: &[f32], wide: usize) -> Vec<Place> {
    let mut known: Vec<bool> = likely.iter().map(|value| *value < LIKELY).collect();
    let mut out = Vec::new();

    for from in 0..likely.len() {
        if !known[from] {
            split(
                likely,
                wide,
                flood(&mut known, wide, from),
                LIKELY,
                &mut out,
            );
        }
    }

    out
}

fn flood(known: &mut [bool], wide: usize, from: usize) -> Vec<usize> {
    let mut all = vec![from];
    let mut next = 0;

    known[from] = true;

    while let Some(&dot) = all.get(next) {
        let x = dot % wide;

        next += 1;

        let beside = [
            (x > 0).then(|| dot - 1),
            (x + 1 < wide).then_some(dot + 1),
            dot.checked_sub(wide),
            Some(dot + wide).filter(|dot| *dot < known.len()),
        ];

        for dot in beside.into_iter().flatten() {
            if !std::mem::replace(&mut known[dot], true) {
                all.push(dot);
            }
        }
    }

    all
}

/// Lines close to each other touch at a few places: with only the surer dots they are apart.
fn split(likely: &[f32], wide: usize, all: Vec<usize>, least: f32, out: &mut Vec<Place>) {
    let shape = Shape::of(&all, wide);

    if least > 0.7 || !shape.is_double() {
        out.extend(shape.place(all.iter().map(|&dot| likely[dot]).sum::<f32>() / all.len() as f32));
        return;
    }

    let least = least + 0.2;
    let mut known = vec![true; likely.len()];

    for &dot in all.iter().filter(|&&dot| likely[dot] >= least) {
        known[dot] = false;
    }

    for dot in all {
        if !known[dot] {
            split(likely, wide, flood(&mut known, wide, dot), least, out);
        }
    }
}

/// The dots of a line, by column.
struct Shape {
    left: usize,
    top: usize,
    bottom: usize,
    /// How many dots each has, the sum of their rows, the first and the last.
    columns: Vec<(usize, usize, usize, usize)>,
}

impl Shape {
    fn of(all: &[usize], wide: usize) -> Self {
        let sides = |low: fn(usize, usize) -> usize| {
            let (mut least, mut most) = (usize::MAX, 0);

            for &dot in all {
                least = least.min(low(dot, wide));
                most = most.max(low(dot, wide));
            }

            (least, most + 1)
        };
        let (left, right) = sides(|dot, wide| dot % wide);
        let (top, bottom) = sides(|dot, wide| dot / wide);
        let mut columns = vec![(0, 0, usize::MAX, 0); right - left];

        for dot in all {
            let y = dot / wide;
            let column = &mut columns[dot % wide - left];

            column.0 += 1;
            column.1 += y;
            column.2 = column.2.min(y);
            column.3 = column.3.max(y);
        }

        Self {
            left,
            top,
            bottom,
            columns,
        }
    }

    /// Something is free between the dots of many columns.
    fn is_double(&self) -> bool {
        let gaps = self
            .columns
            .iter()
            .filter(|(many, _, first, last)| last - first + 1 > many + 1)
            .count();

        gaps * 5 > self.columns.len()
    }

    fn place(&self, sure: f32) -> Option<Place> {
        let long = self.columns.len() as f32;
        let (top, bottom) = (self.top as f32, self.bottom as f32);

        if sure < SURE || long < 3.0 || bottom - top < 3.0 {
            return None;
        }

        let mut sizes: Vec<usize> = self.columns.iter().map(|column| column.0).collect();

        sizes.sort_unstable();

        // The ends are round.
        let size = sizes[sizes.len() * 2 / 3] as f32;
        let middles: [f32; BENDS] = std::array::from_fn(|part| {
            let from = part * self.columns.len() / BENDS;
            let to = ((part + 1) * self.columns.len() / BENDS).max(from + 1);
            let (many, sum) = self.columns[from..to]
                .iter()
                .fold((0, 0), |(many, sum), column| {
                    (many + column.0, sum + column.1)
                });

            sum as f32 / many.max(1) as f32 + 0.5
        });
        let most = middles.iter().copied().fold(f32::MIN, f32::max);
        let least = middles.iter().copied().fold(f32::MAX, f32::min);
        let is_bent = most - least > BENT * size && long > 6.0 * size;
        let (top, bottom, bend) = if is_bent {
            let middle = middles.iter().sum::<f32>() / BENDS as f32;

            (
                middle - size / 2.0,
                middle + size / 2.0,
                middles.map(|at| at - middle),
            )
        } else {
            (top, bottom, FLAT)
        };
        let high = bottom - top;
        let more = long * high * MORE / (2.0 * (long + high));
        let left = self.left as f32;

        Some(Place {
            at: [left - more, top - more, left + long + more, bottom + more],
            bend,
        })
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_that_touch_are_one_line() {
        let wide = 40;
        let mut likely = vec![0.0; wide * 20];

        for x in 5..25 {
            for y in 4..8 {
                likely[y * wide + x] = 0.9;
            }

            // Not sure enough.
            likely[14 * wide + x] = 0.3;
            likely[15 * wide + x] = 0.3;
            likely[16 * wide + x] = 0.3;
        }

        let found = together(&likely, wide);

        assert_eq!(found.len(), 1);
        let [left, top, right, bottom] = found[0].at;

        assert!(left < 5.0 && top < 4.0 && right > 25.0 && bottom > 8.0);
        assert_eq!(found[0].bend, FLAT);
    }

    #[test]
    fn bent_lines_that_touch_are_two() {
        let wide = 200;
        let mut likely = vec![0.0_f32; wide * 60];

        for x in 10..190 {
            // As at the fold of a book.
            let down = (40_usize.saturating_sub(x)) / 4;

            for y in 0..6 {
                likely[(10 + down + y) * wide + x] = 0.9;
                likely[(24 + down + y) * wide + x] = 0.9;
            }
        }

        // Here they touch.
        for y in 10..30 {
            likely[y * wide + 100] = likely[y * wide + 100].max(0.3);
        }

        let found = together(&likely, wide);

        assert_eq!(found.len(), 2, "{found:?}");

        for line in found {
            assert!(line.at[3] - line.at[1] < 16.0, "{line:?}");
            assert!(line.bend[0] > 3.0 && line.bend[7] < 0.0, "{line:?}");
        }
    }
}

// endregion: --- Tests
