//! Lines of writing made level: a page of a book is never flat, and seen from the side its lines slope.

use crate::{Picture, scan::luma};

/// So many dots along the longer side are enough to see the lines.
pub const LOOK: usize = 700;
/// The steepest lines that are looked for, and how fine: down so much for one to the right.
const STEEPEST: f32 = 0.3;
const FINE: f32 = 0.01;
/// Parts of the page beside and under each other. Each reaches into the next.
const ACROSS: usize = 5;
const DOWN: usize = 11;
/// So much clearer than in other directions the lines have to be.
const CLEAR: f32 = 1.5;
/// So many parts have to agree, and so well.
const LEAST: usize = 10;
const AGREE: [f32; 3] = [0.08, 0.05, 0.035];
/// Less slope than that is level enough.
const LEVEL: f32 = 0.015;
/// Places from one to the next that is worked out.
const GRID: usize = 16;
/// `1`, `x`, `y`, `x * y`, `x * x`, `y * y` and `x * x * y`, with the middle of the page at 0 and its ends at -1 and 1.
const TERMS: usize = 7;

/// How the lines slope, all over the page.
pub type Slopes = [f32; TERMS];

fn terms(x: f32, y: f32) -> Slopes {
    [1.0, x, y, x * y, x * x, y * y, x * x * y]
}

fn slope_at(slopes: &Slopes, x: f32, y: f32) -> f32 {
    slopes
        .iter()
        .zip(terms(x, y))
        .map(|(one, two)| one * two)
        .sum::<f32>()
        .clamp(-STEEPEST, STEEPEST)
}

/// How the lines slope. `None` when they are level, and when there are none to go by.
pub fn slopes(page: &Picture) -> Option<Slopes> {
    let slopes = seen(page)?;

    is_sloping(&slopes).then_some(slopes)
}

fn is_sloping(slopes: &Slopes) -> bool {
    [-0.8, 0.0, 0.8]
        .into_iter()
        .flat_map(|x| [-0.8, 0.0, 0.8].map(|y| (x, y)))
        .any(|(x, y)| slope_at(slopes, x, y).abs() > LEVEL)
}

/// Dark dots in the light around them, small: shadows do not matter.
fn ink(page: &Picture) -> (Vec<bool>, usize, usize) {
    let by = page.wide.max(page.high).div_ceil(LOOK).max(1);
    let (wide, high) = (page.wide / by, page.high / by);
    let mut gray = Vec::with_capacity(wide * high);

    for y in 0..high {
        for x in 0..wide {
            let mut sum = 0;

            for row in y * by..(y + 1) * by {
                let from = (row * page.wide + x * by) * 4;

                sum += page.dots[from..from + by * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|dot| luma(dot))
                    .sum::<u32>();
            }

            gray.push(sum / (by * by) as u32);
        }
    }

    // All that is above and to the left of each dot.
    let line = wide + 1;
    let mut sums = vec![0_u32; line * (high + 1)];

    for y in 0..high {
        let mut row = 0;

        for x in 0..wide {
            row += gray[y * wide + x];
            sums[(y + 1) * line + x + 1] = sums[y * line + x + 1] + row;
        }
    }

    let far = (wide.max(high) / 50).max(4);
    let out = (0..wide * high)
        .map(|at| {
            let (x, y) = (at % wide, at / wide);
            let (left, right) = (x.saturating_sub(far), (x + far + 1).min(wide));
            let (top, under) = (y.saturating_sub(far), (y + far + 1).min(high));
            let all = sums[under * line + right] + sums[top * line + left]
                - sums[top * line + right]
                - sums[under * line + left];
            let many = ((right - left) * (under - top)) as u32;

            gray[at] * many * 100 < all * 85
        })
        .collect();

    (out, wide, high)
}

/// The slope of the lines in one part, when there are any: where the writing of a line falls on the fewest
/// rows, and the space between two lines stays free.
fn slope_of(dots: &[(f32, f32)], high: usize, wide: usize) -> Option<f32> {
    let steps = (STEEPEST / FINE).round() as i32;
    // It moves so far up or down at the ends.
    let spare = (STEEPEST * wide as f32 / 2.0) as usize + 2;
    let mut rows = vec![0.0_f32; high + 2 * spare];
    let clear: Vec<f32> = (-steps..=steps)
        .map(|step| {
            let slope = step as f32 * FINE;

            rows.fill(0.0);

            for (x, y) in dots {
                rows[(y - slope * x + spare as f32) as usize] += 1.0;
            }

            rows.windows(2)
                .map(|two| (two[1] - two[0]).powi(2))
                .sum::<f32>()
        })
        .collect();
    let (at, best) = clear
        .iter()
        .copied()
        .enumerate()
        .max_by(|one, two| one.1.total_cmp(&two.1))?;
    let mut sorted = clear.clone();

    sorted.sort_unstable_by(f32::total_cmp);

    if at == 0 || at + 1 == clear.len() || best < CLEAR * sorted[sorted.len() / 2] {
        return None;
    }

    // Between two steps.
    let (before, after) = (clear[at - 1], clear[at + 1]);
    let part = (before - after) / (2.0 * (before - 2.0 * best + after)).min(-1e-3);

    Some((at as i32 - steps) as f32 * FINE + part.clamp(-0.5, 0.5) * FINE)
}

fn seen(page: &Picture) -> Option<Slopes> {
    let (ink, wide, high) = ink(page);
    let (part_wide, part_high) = (wide * 2 / (ACROSS + 1), high * 2 / (DOWN + 1));

    if part_wide < 40 || part_high < 24 {
        return None;
    }

    let mut seen: Vec<(f32, f32, f32)> = Vec::new();

    for row in 0..DOWN {
        for column in 0..ACROSS {
            let (left, top) = (column * part_wide / 2, row * part_high / 2);
            let middle = part_wide as f32 / 2.0;
            let dots: Vec<(f32, f32)> = (0..part_high)
                .flat_map(|y| (0..part_wide).map(move |x| (x, y)))
                .filter(|(x, y)| ink[(top + y) * wide + left + x])
                .map(|(x, y)| (x as f32 + 0.5 - middle, y as f32))
                .collect();
            let share = dots.len() as f32 / (part_wide * part_high) as f32;

            // Nothing there, or a picture.
            if !(0.01..0.4).contains(&share) {
                continue;
            }

            if let Some(slope) = slope_of(&dots, part_high, part_wide) {
                let place = |from: usize, long: usize, all: usize| {
                    (from as f32 + long as f32 / 2.0) / all as f32 * 2.0 - 1.0
                };

                seen.push((
                    place(left, part_wide, wide),
                    place(top, part_high, high),
                    slope,
                ));
            }
        }
    }

    let all = seen.len();

    // First without those that are far from the others.
    let mut sorted: Vec<f32> = seen.iter().map(|(.., slope)| *slope).collect();

    sorted.sort_unstable_by(f32::total_cmp);

    let middle = *sorted.get(all / 2)?;

    seen.retain(|(.., slope)| (slope - middle).abs() < 0.16);

    for round in 0..=AGREE.len() {
        if seen.len() < LEAST || seen.len() * 10 < all * 6 {
            return None;
        }

        let found = fit(&seen)?;

        let Some(agree) = AGREE.get(round) else {
            return Some(found);
        };

        seen.retain(|(x, y, slope)| (slope_at(&found, *x, *y) - slope).abs() < *agree);
    }

    None
}

/// The slopes that go best through all that were seen.
fn fit(seen: &[(f32, f32, f32)]) -> Option<Slopes> {
    let mut rows = [[0.0_f32; TERMS + 1]; TERMS];

    for (x, y, slope) in seen {
        let terms = terms(*x, *y);

        for (row, one) in rows.iter_mut().zip(terms) {
            for (sum, two) in row.iter_mut().zip(terms.into_iter().chain([*slope])) {
                *sum += one * two;
            }
        }
    }

    // Rather a little too flat than bent where nothing was seen.
    for (at, row) in rows.iter_mut().enumerate().skip(1) {
        row[at] += 0.015 * seen.len() as f32;
    }

    for at in 0..TERMS {
        let by = rows[at][at];

        if by.abs() < 1e-6 {
            return None;
        }

        let known = rows[at].map(|value| value / by);

        for (other, row) in rows.iter_mut().enumerate() {
            if other == at {
                *row = known;
            } else {
                let times = row[at];

                for (value, known) in row.iter_mut().zip(known) {
                    *value -= times * known;
                }
            }
        }
    }

    Some(rows.map(|row| row[TERMS]))
}

/// Which places of a sloping page come beside each other on a level one: each line is followed from the
/// middle of the page to both sides.
pub struct Lines {
    columns: usize,
    from: Vec<f32>,
}

impl Lines {
    pub fn new(slopes: &Slopes, wide: usize, high: usize) -> Self {
        let (columns, rows) = (wide.div_ceil(GRID) + 1, high.div_ceil(GRID) + 1);
        let slope = |x: f32, y: f32| {
            slope_at(
                slopes,
                x / wide as f32 * 2.0 - 1.0,
                y / high as f32 * 2.0 - 1.0,
            )
        };
        let middle = columns / 2;
        let mut from = vec![0.0; columns * rows];

        for (row, line) in from.chunks_exact_mut(columns).enumerate() {
            let mut along = |places: &mut dyn Iterator<Item = usize>, step: f32| {
                let mut y = (row * GRID) as f32;

                for column in places {
                    line[column] = y;

                    let x = (column * GRID) as f32;
                    let half = y + slope(x, y) * step / 2.0;

                    y += slope(x + step / 2.0, half) * step;
                }
            };

            along(&mut (middle..columns), GRID as f32);
            along(&mut (0..=middle).rev(), -(GRID as f32));
        }

        Self { columns, from }
    }

    pub fn row(&self, y: usize) -> Row {
        let (row, down) = (y / GRID, (y % GRID) as f32 / GRID as f32);
        let line = &self.from[row * self.columns..(row + 2) * self.columns];
        let (over, under) = line.split_at(self.columns);

        Row(over
            .iter()
            .zip(under)
            .map(|(over, under)| over + (under - over) * down)
            .collect())
    }
}

pub struct Row(Vec<f32>);

impl Row {
    /// How far down it was, what comes to this place of the row.
    pub fn at(&self, x: usize) -> f32 {
        let (column, right) = (x / GRID, (x % GRID) as f32 / GRID as f32);

        self.0[column] + (self.0[column + 1] - self.0[column]) * right
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan;

    const ALL: [scan::Point; 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

    /// Lines of words. `bend` says how far down each place is moved.
    fn page(bend: impl Fn(f32, f32) -> f32) -> Picture {
        let (wide, high) = (900, 1200);
        let mut dots = Vec::new();

        for y in 0..high {
            for x in 0..wide {
                let row = y as f32 - bend(x as f32, y as f32);
                let is_line = (100.0..1100.0).contains(&row) && row % 30.0 < 11.0;
                let is_word = (90..800).contains(&x) && x % 61 < 50 && x % 9 < 5;

                dots.extend([if is_line && is_word { 60 } else { 240 }; 3]);
                dots.push(255);
            }
        }

        Picture::new(wide, high, dots).unwrap()
    }

    fn steepest(page: &Picture) -> f32 {
        let slopes = seen(page).expect("lines");

        [-0.6, 0.0, 0.6]
            .into_iter()
            .flat_map(|x| [-0.6, 0.0, 0.6].map(|y| slope_at(&slopes, x, y).abs()))
            .fold(0.0, f32::max)
    }

    #[test]
    fn sloping_and_bent_lines_become_level() {
        let sloping = page(|x, _| 0.11 * (x - 450.0));
        let bent = page(|x, y| 0.00012 * (x - 200.0).powi(2) - 0.00004 * x * y);

        for page in [sloping, bent] {
            let before = steepest(&page);
            let after = steepest(&scan::flatten(&page, ALL, 1200));

            assert!(before > 0.07, "{before}");
            assert!(after < 0.015, "{before} to {after}");
        }
    }

    #[test]
    fn a_level_page_and_a_picture_stay() {
        assert!(slopes(&page(|_, _| 0.0)).is_none());

        let mut dots = Vec::new();

        for at in 0..600 * 800_usize {
            let (x, y) = (at % 600, at / 600);
            let value = if (x / 37 * 7 + y / 41 * 5) % 3 == 0 {
                70
            } else {
                200
            };

            dots.extend([value, value, value, 255]);
        }

        assert!(slopes(&Picture::new(600, 800, dots).unwrap()).is_none());
    }
}

// endregion: --- Tests
