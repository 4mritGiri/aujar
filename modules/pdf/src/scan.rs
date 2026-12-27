//! Photos of paper: where the paper is, made straight, and made clean.

use crate::{Picture, level};

pub type Point = (f32, f32);

/// The photo is looked at this small: enough for edges, and quick on an old phone.
const LOOK: usize = 256;
/// The same for a photo, which is looked at more than once.
const LOOKS: [usize; 3] = [272, 218, 182];
/// Paper is at least this part of the photo.
const LEAST: f32 = 0.12;
/// What is black and white on a clean page, as parts of the paper's light.
const BLACK: f32 = 0.12;
const WHITE: f32 = 0.9;
const LESS: f32 = 255.0 * BLACK / (WHITE - BLACK) - 0.5;
const INSIDE: f32 = 0.008;
/// So near to the end of the photo a side is not that of the paper.
const EDGE: f32 = 0.02;
/// Worth more than that, it is the paper without a doubt.
const CLEAR: f32 = 0.4;
/// Paper darker than that, as a part of its bright places, is in a shadow. So much of it has to be, and
/// not nearly all.
const DIM: f32 = 0.78;
/// What is left of a shadow after it was taken away once is brighter than that.
const FAINT: f32 = 140.0;
const SHADOW_LEAST: f32 = 0.04;
const SHADOW_MOST: f32 = 0.9;
/// What a shape is worth that has no sharp side.
const SOFT: f32 = 0.35;
/// How bright paper is while it is cleaned, before the last step makes it white.
const PAPER: f32 = 235.0;
/// So much darker than the paper writing becomes, and at most so many times darker than it was.
const DEEP: f32 = 165.0;
const DEEPER: f32 = 5.0;
/// Writing is at least so dark, and so many times darker than the grain of the paper.
const WRITTEN: f32 = 12.0;
const GRAIN: f32 = 4.0;
const BROAD: f32 = 2.2;
/// A thin line, like a minus, is paler in a photo than a letter. So many times what it is darker than around
/// it is added. It is a line when it is that much darker than around it, and not sure to be one below twice that.
const THIN: f32 = 1.6;
const THIN_LEAST: f32 = 6.0;
/// Where paper is darker than that in the photo, the noise counts too.
const LIGHT: f32 = 150.0;
/// Of a part of the page and those around it, so many show a picture where there is one.
const PICTURE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// As it was taken.
    Photo,
    /// White paper without shadows, in color.
    Clean,
    Gray,
    /// Black on white.
    Ink,
}

// region:    --- Finding the paper

/// The corners of the paper, as parts of the width and height: at the top left, then clockwise.
/// When none is seen, a little inside the photo.
pub fn corners(photo: &Picture) -> [Point; 4] {
    if is_page(photo) {
        return [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    }

    // In one size the fold of a book can be lost, and the other page is taken along. What most of them see is right.
    let small = averaged(photo);
    let seen = small.as_ref().unwrap_or(photo);
    let all: Vec<[Point; 4]> = LOOKS
        .into_iter()
        .filter_map(|look| seek(photo, seen, None, look).map(|(four, _)| four))
        .collect();
    let apart = |one: &[Point; 4], two: &[Point; 4]| -> f32 {
        one.iter()
            .zip(two)
            .map(|(one, two)| (one.0 - two.0).hypot(one.1 - two.1))
            .sum()
    };
    let to_others = |four: &[Point; 4]| {
        let mut far: Vec<f32> = all.iter().map(|other| apart(four, other)).collect();

        // The first is itself.
        far.sort_unstable_by(f32::total_cmp);
        far.get(1).copied().unwrap_or(0.0)
    };

    all.iter()
        .min_by(|one, two| to_others(one).total_cmp(&to_others(two)))
        .copied()
        .unwrap_or([(0.05, 0.05), (0.95, 0.05), (0.95, 0.95), (0.05, 0.95)])
}

/// A large photo with about 1000 dots along the longer side, each the middle of all that it stands for: a few of them
/// alone have too much grain to see a fold. `None` when it is small already.
fn averaged(photo: &Picture) -> Option<Picture> {
    let by = photo.wide.max(photo.high) / 1000;

    if by < 2 {
        return None;
    }

    let (wide, high) = (photo.wide / by, photo.high / by);
    let mut dots = Vec::with_capacity(wide * high * 4);
    let mut sums = vec![[0_u32; 3]; wide];

    for rows in photo.dots.chunks_exact(photo.wide * 4 * by).take(high) {
        sums.fill([0; 3]);

        for row in rows.chunks_exact(photo.wide * 4) {
            for (sum, block) in sums.iter_mut().zip(row.chunks_exact(by * 4)) {
                for dot in block.as_chunks::<4>().0 {
                    for (sum, value) in sum.iter_mut().zip(dot) {
                        *sum += u32::from(*value);
                    }
                }
            }
        }

        for sum in &sums {
            dots.extend(sum.map(|sum| (sum / (by * by) as u32) as u8));
            dots.push(255);
        }
    }

    Picture::new(wide, high, dots)
}

/// It is no photo but a page of its own, as from a computer: white, and the same all around. The block of text on it
/// is not the paper.
fn is_page(photo: &Picture) -> bool {
    const WHITE_LEAST: u8 = 235;
    const QUITE_WHITE: u8 = 250;
    const SAME: u8 = 3;

    let (wide, high) = (photo.wide, photo.high);
    let dot = |x: usize, y: usize| {
        let at = (y * wide + x) * 4;

        photo
            .dots
            .get(at..at + 3)
            .map_or(0, |dot| dot.iter().copied().min().unwrap_or(0))
    };

    if wide < 16 || high < 16 {
        return false;
    }

    let mut around: Vec<u8> = (0..wide)
        .flat_map(|x| [dot(x, 1), dot(x, high - 2)])
        .chain((0..high).flat_map(|y| [dot(1, y), dot(wide - 2, y)]))
        .collect();

    around.sort_unstable();

    // A line or two may go over the edge.
    let least = around[around.len() / 50];

    if least >= WHITE_LEAST && around[around.len() - 1] - least <= SAME {
        return true;
    }

    // One that was scanned before has quite white paper, also where something of the table is left at an edge.
    let step = (wide.max(high) / 200).max(1);
    let (mut white, mut all) = (0, 0);

    for y in (0..high).step_by(step) {
        for x in (0..wide).step_by(step) {
            white += usize::from(dot(x, y) >= QUITE_WHITE);
            all += 1;
        }
    }

    let beside = around.iter().filter(|dot| **dot >= WHITE_LEAST).count();

    2 * white > all && beside * 4 > around.len() * 3
}

/// The corners on a photo, when the camera saw them at `hint` just before. The phone may have moved since,
/// and all of them with it. But when only some are elsewhere, another shape was found: then it is as it was seen.
pub fn corners_near(photo: &Picture, hint: Option<[Point; 4]>) -> [Point; 4] {
    const APART: f32 = 0.04;

    let Some(hint) = hint else {
        return corners(photo);
    };
    let Some(found) = find_again(photo, Some(hint)) else {
        return hint;
    };
    let off: [Point; 4] =
        std::array::from_fn(|at| (found[at].0 - hint[at].0, found[at].1 - hint[at].1));
    let middle = off.iter().fold((0.0, 0.0), |sum, by| {
        (sum.0 + by.0 / 4.0, sum.1 + by.1 / 4.0)
    });
    let is_same = off
        .iter()
        .all(|by| (by.0 - middle.0).hypot(by.1 - middle.1) < APART);

    if is_same { found } else { hint }
}

/// The corners of the paper, or `None` when it is not in sight with its edges. Quick enough for a
/// live camera.
pub fn find(photo: &Picture) -> Option<[Point; 4]> {
    find_again(photo, None)
}

/// The same, when it was there a moment `before`: it is still that paper as long as its edges are seen.
pub fn find_again(photo: &Picture, before: Option<[Point; 4]>) -> Option<[Point; 4]> {
    let (four, is_seen) = seek(photo, photo, before, LOOK)?;
    let is_whole = {
        let at = |near: &dyn Fn(&Point) -> bool| four.iter().filter(|point| near(point)).count();
        let cut = [
            at(&|point| point.0 < EDGE),
            at(&|point| point.1 < EDGE),
            at(&|point| point.0 > 1.0 - EDGE),
            at(&|point| point.1 > 1.0 - EDGE),
        ];

        cut.iter().filter(|many| **many >= 2).count() < 2
    };

    (is_seen && is_whole).then_some(four)
}

/// The corners, and whether there is an edge at all sides. `seen` is the same picture, or a smaller one of it.
fn seek(
    photo: &Picture,
    seen: &Picture,
    before: Option<[Point; 4]>,
    look: usize,
) -> Option<([Point; 4], bool)> {
    let step = seen.wide.max(seen.high).div_ceil(look).max(1);
    let (wide, high) = (seen.wide / step, seen.high / step);

    if wide < 16 || high < 16 {
        return None;
    }

    if let Some(known) = before.and_then(|before| still_there(photo, before, step)) {
        return Some((inside(settle(photo, known, false)), true));
    }

    let mut best: Option<(f32, [Point; 4], bool)> = None;
    let better = |best: &mut Option<(f32, [Point; 4], bool)>,
                  found: Option<(f32, [Point; 4])>,
                  gray: &[u8],
                  weakest| {
        let known = best.as_ref().map_or(0.0, |(known, ..)| *known);

        if let Some((worth, four)) = found
            && worth > known
        {
            let worth = worth * (SOFT + (1.0 - SOFT) * sharpness(gray, wide, high, &four));
            // Rather writing on paper than paper. But dark paper can lie on a white table.
            let worth = if is_brighter_outside(gray, wide, high, &four) {
                worth / 2.0
            } else {
                worth
            };

            if worth > known {
                *best = Some((worth, four, weakest));
            }
        }
    };

    // White paper on a colored table is seen best in the weakest color, on a gray one in all.
    for weakest in [false, true] {
        // Seen well already: a live camera has no time to lose.
        if best.as_ref().is_some_and(|(worth, ..)| *worth > CLEAR) {
            break;
        }

        let gray = blur(&shrink(seen, step, wide, high, weakest), wide, high);
        let middle = i32::from(parting(&gray));

        for by in [-24, -12, 0, 12, 24, 40] {
            let from = (middle + by).clamp(1, 254) as u8;

            better(&mut best, paper(&gray, wide, high, from), &gray, weakest);
        }

        // White paper on a white table: only its edge is seen.
        let edges = edges(&gray, wide, high);

        for least in [5, 9, 16] {
            let inside = enclosed(&edges, wide, high, least);

            better(&mut best, paper(&inside, wide, high, 127), &gray, weakest);
        }

        // With a shadow on the paper, only what is sharp is its edge.
        let edges = sharp_edges(&gray, wide, high);

        for most in [14, 21, 30] {
            let calm = calm(&edges, wide, high, most);

            better(&mut best, paper(&calm, wide, high, 127), &gray, weakest);
        }
    }

    let (_, mut four, weakest) = best?;
    let gray = blur(&shrink(seen, step, wide, high, weakest), wide, high);

    // One shadow, or one from each side.
    for _ in 0..2 {
        let Some(more) = past_shadow(&gray, wide, high, &four) else {
            break;
        };

        four = more;
    }

    // Light and dark parts mislead where a shadow lies on the paper. Lines do not.
    let smooth = blur(&blur(&gray, wide, high), wide, high);
    let lines = Lines::of(&smooth, wide, high);

    let is_seen = if let Some((sure, kinds)) = lines.better(&four) {
        four = sure;
        lines.are_clear(&four, kinds) && !lines.end_at_shadow(&four)
    } else {
        let near = lines.moved(&four, SIDES);

        (lines.are_seen(&four) || lines.are_seen(&near)) && !lines.end_at_shadow(&near)
    };

    let four = four.map(|(x, y)| ((x + 0.5) / wide as f32, (y + 0.5) / high as f32));
    let four = settle(photo, four, weakest);

    Some((inside(four), is_seen))
}

/// A little inside, so that nothing of the table is on the page.
fn inside(four: [Point; 4]) -> [Point; 4] {
    let middle = four.iter().fold((0.0, 0.0), |sum, at| {
        (sum.0 + at.0 / 4.0, sum.1 + at.1 / 4.0)
    });

    four.map(|(x, y)| {
        (
            (x + (middle.0 - x) * INSIDE).clamp(0.0, 1.0),
            (y + (middle.1 - y) * INSIDE).clamp(0.0, 1.0),
        )
    })
}

/// Where paper is now that was seen just before, when it is still there.
fn still_there(photo: &Picture, before: [Point; 4], step: usize) -> Option<[Point; 4]> {
    /// A hand does not move it further from one look to the next.
    const NEAR: f32 = 0.05;
    /// Something else has to be so much better.
    const ELSE: f32 = 1.8;

    let (wide, high) = (photo.wide / step, photo.high / step);
    let gray = blur(&shrink(photo, step, wide, high, false), wide, high);
    let lines = Lines::of(&blur(&blur(&gray, wide, high), wide, high), wide, high);
    let old = before.map(|(x, y)| (x * wide as f32 - 0.5, y * high as f32 - 0.5));
    let (worth, now, kinds) = [SIDES, [0, 1, 2, 5], [0, 4, 2, 3]]
        .into_iter()
        .map(|kinds| {
            let now = lines.moved(&lines.moved(&old, kinds), kinds);

            (lines.worth(&now, kinds, Lines::LEAST_SEEN), now, kinds)
        })
        .max_by(|one, two| one.0.total_cmp(&two.0))?;
    let far = NEAR * wide.max(high) as f32;
    let is_near = now
        .iter()
        .zip(old)
        .all(|(now, old)| (now.0 - old.0).hypot(now.1 - old.1) < far);

    if worth <= 0.0 || !is_near || !lines.are_clear(&now, kinds) || lines.end_at_shadow(&now) {
        return None;
    }

    if let Some((other, kinds)) = lines.better(&now)
        && lines.worth(&other, kinds, Lines::LEAST_SEEN) > worth * ELSE
    {
        return None;
    }

    Some(now.map(|(x, y)| ((x + 0.5) / wide as f32, (y + 0.5) / high as f32)))
}

/// How light it is, from 0 to 255.
pub fn light(photo: &Picture) -> f32 {
    let (mut sum, mut count) = (0, 0_u32);

    for dot in photo.dots.as_chunks::<4>().0.iter().step_by(37) {
        sum += luma(dot);
        count += 1;
    }

    sum as f32 / count.max(1) as f32
}

/// How much the light changes at each dot.
fn edges(gray: &[u8], wide: usize, high: usize) -> Vec<u8> {
    // The border of the photo is no edge.
    let mut out = vec![0; gray.len()];

    for y in 1..high - 1 {
        for x in 1..wide - 1 {
            let at = y * wide + x;
            let across = gray[at + 1].abs_diff(gray[at - 1]);
            let down = gray[at + wide].abs_diff(gray[at - wide]);

            out[at] = across.max(down);
        }
    }

    out
}

/// How sharply the light changes at each dot, of 255. A shadow comes little by little: it has no edge.
fn sharp_edges(gray: &[u8], wide: usize, high: usize) -> Vec<u8> {
    const FAR: usize = 5;

    let mut out = vec![0; gray.len()];

    for y in 1..high - 1 {
        for x in 1..wide - 1 {
            let at = y * wide + x;
            let change = |step: usize, back: usize, on: usize| {
                let near = u32::from(gray[at + step].abs_diff(gray[at - step]));
                let far = u32::from(gray[at + step * on].abs_diff(gray[at - step * back]));

                // No shadow is as strong as that.
                let is_strong = near * 4 > u32::from(gray[at]) + 12;

                if is_strong || near * 2 >= far {
                    near
                } else {
                    0
                }
            };
            let most = change(1, x.min(FAR), (wide - 1 - x).min(FAR)).max(change(
                wide,
                y.min(FAR),
                (high - 1 - y).min(FAR),
            ));

            out[at] = (most * 255 / (u32::from(gray[at]) + 12)).min(255) as u8;
        }
    }

    out
}

/// White is what is at least one dot away from edges like these.
fn calm(edges: &[u8], wide: usize, high: usize, most: u8) -> Vec<u8> {
    let mut out = vec![0; edges.len()];

    for y in 1..high - 1 {
        for x in 1..wide - 1 {
            let at = y * wide + x;

            if [at, at - 1, at + 1, at - wide, at + wide]
                .iter()
                .all(|near| edges[*near] <= most)
            {
                out[at] = 255;
            }
        }
    }

    out
}

/// When one side is the edge of a hard shadow on the paper: the paper with what is beyond it. The sides
/// beside it run on there, which they do not where the paper ends.
fn past_shadow(gray: &[u8], wide: usize, high: usize, four: &[Point; 4]) -> Option<[Point; 4]> {
    const PLACES: usize = 9;
    const LEAST_LONG: f32 = 8.0;

    let seen = |x: f32, y: f32| {
        let inside = x >= 0.0 && y >= 0.0 && x < wide as f32 && y < high as f32;

        inside.then(|| f32::from(gray[y as usize * wide + x as usize]))
    };
    let way = |from: Point, to: Point| {
        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);

        ((to.0 - from.0) / long, (to.1 - from.1) / long)
    };
    let known = sharpness(gray, wide, high, four);

    (0..4).find_map(|side| {
        let (from, to) = (four[side], four[(side + 1) % 4]);
        let along = way(from, to);
        // Clockwise: away from the paper.
        let out = (along.1, -along.0);
        let dimmed = (1..=PLACES)
            .filter(|place| {
                let part = *place as f32 / (PLACES + 1) as f32;
                let at = (
                    from.0 + (to.0 - from.0) * part,
                    from.1 + (to.1 - from.1) * part,
                );
                let beside = |far: f32| seen(at.0 + out.0 * far, at.1 + out.1 * far);

                matches!((beside(-7.0), beside(7.0)), (Some(one), Some(two))
                    if one.min(two) > 24.0 && (0.25..0.85).contains(&(one.min(two) / one.max(two))))
            })
            .count();

        if dimmed * 3 < PLACES * 2 {
            return None;
        }

        // Along the edge of the paper from a corner on, as far as there is paper on one side only.
        let run = |corner: Point, before: Point, inward: Point| {
            let ahead = way(before, corner);
            let (mut off, mut level, mut missed) = (0.0_f32, None::<f32>, 0);
            let mut end = None;

            for far in 3.. {
                let far = far as f32;
                let at = |off: f32| {
                    seen(
                        corner.0 + ahead.0 * far + inward.0 * off,
                        corner.1 + ahead.1 * far + inward.1 * off,
                    )
                };
                let step = (-2..=2)
                    .filter_map(|by| {
                        let off = off + by as f32;

                        Some((at(off + 2.0)?, at(off - 2.0)?, at(off + 4.0)?, off))
                    })
                    .max_by(|one, two| (one.0 - one.1).total_cmp(&(two.0 - two.1)));
                let Some((paper, table, inside, now)) = step else {
                    break;
                };
                let is_alike = level.is_none_or(|level| (0.72..1.4).contains(&(inside / level)));

                if paper - table > 4.0 + 0.1 * paper && is_alike {
                    off += (now - off).clamp(-1.0, 1.0);
                    // The first of it is where the shadow begins.
                    if far > 6.0 {
                        level = Some(level.map_or(inside, |level| level * 0.8 + inside * 0.2));
                    }

                    missed = 0;
                    end = Some((
                        far,
                        (
                            corner.0 + ahead.0 * far + inward.0 * off,
                            corner.1 + ahead.1 * far + inward.1 * off,
                        ),
                    ));
                } else {
                    missed += 1;

                    if missed > 4 {
                        break;
                    }
                }
            }

            end.filter(|(far, _)| *far >= LEAST_LONG)
        };
        // The corner at a shadow may be a little too high or too low.
        let longest = |corner: Point, before: Point, inward: Point| {
            [0.0, 5.0, -5.0, 10.0, -10.0, 15.0, -15.0, 20.0]
                .into_iter()
                .filter_map(|by| {
                    let corner = (corner.0 - inward.0 * by, corner.1 - inward.1 * by);

                    run(corner, before, inward)
                })
                .reduce(|best, now| if now.0 > best.0 + 2.0 { now } else { best })
        };
        let (long, one) = longest(from, four[(side + 3) % 4], along)?;
        let (other, two) = longest(to, four[(side + 2) % 4], (-along.0, -along.1))?;

        if long.min(other) < 0.4 * long.max(other) {
            return None;
        }

        let mut more = *four;

        more[side] = one;
        more[(side + 1) % 4] = two;
        (sharpness(gray, wide, high, &more) > known * 0.6).then_some(more)
    })
}

/// Where the light changes, by the side of the paper that it could be: brighter to the inside. How
/// much it changes counts as a part of the light there, so an edge in a shadow is as good as another.
struct Lines {
    wide: usize,
    high: usize,
    gray: Vec<u8>,
    /// At the top, right, bottom and left: whether a dot is beside such an edge.
    /// Then the same for faint ones at the right and left.
    near: [Vec<bool>; 6],
    /// The longest lines of each: the direction to the inside, and how far from the corner of the photo.
    longest: [Vec<(Point, f32)>; 6],
}

/// The sides as they are in `Lines`, and a faint one for each that may be the fold of a book.
const SIDES: [usize; 4] = [0, 1, 2, 3];
const FAINT_OF: [Option<usize>; 4] = [None, Some(4), None, Some(5)];

impl Lines {
    /// The least change, as a part of the light.
    const CHANGE: f32 = 0.07;
    /// The same for a fold.
    const FAINT: f32 = 0.02;
    /// So much less such a side counts.
    const FAINTER: f32 = 0.8;
    /// So much of each side has to be seen.
    const LEAST_SEEN: f32 = 0.42;
    /// So many lines of each side are tried.
    const TRIED: usize = 9;
    const TURNS: usize = 128;
    /// What a side counts that is cut off by the photo.
    const CUT_OFF: f32 = 0.8;
    /// Of the shapes they make, so many are looked at closely.
    const GOOD: usize = 16;
    /// Another way to see the paper has to be so much better.
    const BETTER: f32 = 1.12;
    /// Beside a shadow so much of the sides is seen beyond it.
    const RUNS_ON: f32 = 0.6;

    fn of(gray: &[u8], wide: usize, high: usize) -> Self {
        let far = wide + high;
        let ways: [Point; Self::TURNS] = std::array::from_fn(|turn| {
            let turn = turn as f32 / Self::TURNS as f32 * std::f32::consts::TAU;

            (turn.cos(), turn.sin())
        });
        let mut votes = vec![0_u16; Self::TURNS * far * 2];
        let mut near: [Vec<bool>; 6] = std::array::from_fn(|_| vec![false; gray.len()]);
        let change = |at: usize| {
            let dot = |at: usize| f32::from(gray[at]);
            let light = dot(at) + 16.0;

            (
                (dot(at + 1) - dot(at - 1)) / light,
                (dot(at + wide) - dot(at - wide)) / light,
            )
        };

        for y in 2..high - 2 {
            for x in 2..wide - 2 {
                let at = y * wide + x;
                let (across, down) = change(at);
                let much = across.hypot(down);

                if much < Self::CHANGE {
                    continue;
                }

                // Only the middle of an edge.
                let step = if across.abs() > down.abs() { 1 } else { wide };
                let size = |at: usize| {
                    let (across, down) = change(at);

                    across.hypot(down)
                };

                if size(at - step) > much || size(at + step) > much {
                    continue;
                }

                // Beyond a line of writing it is as bright as before it.
                let (x_far, y_far) = (across / much * 5.0, down / much * 5.0);
                let beyond = |by: f32| {
                    let x = (x as f32 + x_far * by).clamp(0.0, wide as f32 - 1.0) as usize;
                    let y = (y as f32 + y_far * by).clamp(0.0, high as f32 - 1.0) as usize;

                    f32::from(gray[y * wide + x])
                };
                let (inside, outside) = (beyond(1.0), beyond(-1.0));

                if inside - outside < Self::CHANGE * (inside + 16.0) {
                    continue;
                }

                let side = match (across.abs() > down.abs(), across > 0.0, down > 0.0) {
                    (false, _, true) => 0,
                    (true, false, _) => 1,
                    (false, _, false) => 2,
                    (true, true, _) => 3,
                };

                for row in y - 1..=y + 1 {
                    for column in x - 1..=x + 1 {
                        near[side][row * wide + column] = true;
                    }
                }

                let turn = down.atan2(across) / std::f32::consts::TAU * Self::TURNS as f32;

                for by in -3..=3 {
                    let turn = (turn.round() as i32 + by).rem_euclid(Self::TURNS as i32) as usize;
                    let off = x as f32 * ways[turn].0 + y as f32 * ways[turn].1;

                    votes[turn * far * 2 + (off + far as f32) as usize] += 1;
                }
            }
        }

        // The fold of a book is hardly darker than its pages, but it is so from the top to the bottom.
        let mut faint = vec![0_u16; Self::TURNS * far * 2];

        for y in 2..high - 2 {
            for x in 4..wide - 4 {
                let at = y * wide + x;
                let step = |at: usize| {
                    let row = |at: usize| f32::from(gray[at + 3]) - f32::from(gray[at - 3]);

                    row(at - wide) + row(at) + row(at + wide)
                };
                let much = step(at);

                if much.abs() < Self::FAINT * 3.0 * (f32::from(gray[at]) + 16.0)
                    || step(at - 1).abs() > much.abs()
                    || step(at + 1).abs() > much.abs()
                {
                    continue;
                }

                near[if much > 0.0 { 5 } else { 4 }][at - 1..=at + 1].fill(true);

                let middle = if much > 0.0 { 0 } else { Self::TURNS / 2 };

                // As far from upright as a page is held.
                for by in 0..=Self::TURNS / 8 {
                    let turn = (middle + by + Self::TURNS - Self::TURNS / 16) % Self::TURNS;
                    let off = x as f32 * ways[turn].0 + y as f32 * ways[turn].1;

                    faint[turn * far * 2 + (off + far as f32) as usize] += 1;
                }
            }
        }

        let mut longest: [Vec<(Point, f32)>; 6] = Default::default();

        Self::longest_of(
            &votes,
            (wide, high),
            &ways,
            (wide.min(high) / 7) as u16,
            &mut longest,
            0,
        );
        Self::longest_of(
            &faint,
            (wide, high),
            &ways,
            (high / 5) as u16,
            &mut longest,
            3,
        );

        Self {
            wide,
            high,
            gray: gray.to_vec(),
            near,
            longest,
        }
    }

    /// The lines most of the edges are on, by side.
    fn longest_of(
        votes: &[u16],
        (wide, high): (usize, usize),
        ways: &[Point; Self::TURNS],
        least: u16,
        longest: &mut [Vec<(Point, f32)>; 6],
        faint: usize,
    ) {
        let far = wide + high;
        let mut many: Vec<(u16, usize, usize)> = votes
            .iter()
            .enumerate()
            .filter(|(_, many)| **many >= least)
            .map(|(at, many)| (*many, at / (far * 2), at % (far * 2)))
            .collect();

        many.sort_unstable_by(|one, two| two.cmp(one));

        for (_, turn, off) in many {
            let way = ways[turn];
            let off = off as f32 - far as f32 + 0.5;
            let side = match (way.0.abs() > way.1.abs(), way.0 > 0.0, way.1 > 0.0) {
                (false, _, true) => 0,
                (true, false, _) => 1,
                (false, _, false) => 2,
                (true, true, _) => 3,
            };
            // The faint ones are after the others.
            let lines = &mut longest[match (faint, side) {
                (0, side) => side,
                (_, 1) => 4,
                _ => 5,
            }];
            // Where it crosses the middle of the photo.
            let middle = |(way, off): (Point, f32)| {
                off - way.0 * wide as f32 / 2.0 - way.1 * high as f32 / 2.0
            };
            let is_known = lines.iter().any(|known| {
                let turned = (known.0.0 * way.1 - known.0.1 * way.0).abs();

                turned < 0.12 && (middle(*known) - middle((way, off))).abs() < 5.0
            });

            if lines.len() < Self::TRIED && !is_known {
                lines.push((way, off));
            }
        }
    }

    /// How much of the way there is an edge of that side.
    fn along(&self, side: usize, from: Point, to: Point) -> Option<f32> {
        const PLACES: usize = 24;

        let (mut seen, mut all) = (0, 0);

        for place in 0..PLACES {
            let part = (place as f32 + 0.5) / PLACES as f32;
            let x = from.0 + (to.0 - from.0) * part;
            let y = from.1 + (to.1 - from.1) * part;

            if x < 2.0 || y < 2.0 || x >= self.wide as f32 - 2.0 || y >= self.high as f32 - 2.0 {
                continue;
            }

            all += 1;
            seen += usize::from(self.near[side][y as usize * self.wide + x as usize]);
        }

        (all * 3 > PLACES).then(|| seen as f32 / all as f32)
    }

    /// How surely the sides beside this one run on, as they do at a shadow, but not where paper ends.
    fn run_on(&self, four: &[Point; 4], side: usize) -> f32 {
        let (from, to) = (four[side], four[(side + 1) % 4]);
        let (before, after) = (four[(side + 3) % 4], four[(side + 2) % 4]);
        // Paper is never quite flat: it may bend a little.
        let on = |side: usize, corner: Point, back: Point| {
            let long = (corner.0 - back.0).hypot(corner.1 - back.1).max(1.0);
            let ahead = ((corner.0 - back.0) / long, (corner.1 - back.1) / long);
            let by = |far: f32, off: f32| {
                (
                    corner.0 + ahead.0 * far - ahead.1 * off,
                    corner.1 + ahead.1 * far + ahead.0 * off,
                )
            };

            [-4.0, -2.0, 0.0, 2.0, 4.0]
                .into_iter()
                .filter_map(|off| self.along(side, by(4.0, off / 2.0), by(24.0, off)))
                .fold(0.0, f32::max)
        };
        let runs = on((side + 3) % 4, from, before).min(on((side + 1) % 4, to, after));

        if runs > 0.2 && self.is_fold(side, from, to) {
            0.2
        } else {
            runs
        }
    }

    fn end_at_shadow(&self, four: &[Point; 4]) -> bool {
        (0..4).any(|side| self.run_on(four, side) > Self::RUNS_ON)
    }

    /// Whether it is bright again right beyond a side: the fold of a book, with the other page. Beyond
    /// the edge of a shadow it stays dark.
    fn is_fold(&self, side: usize, from: Point, to: Point) -> bool {
        const LEAST_SEEN: f32 = 0.4;

        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let out = ((to.1 - from.1) / long, (from.0 - to.0) / long);
        let by = |at: Point, far: f32| (at.0 + out.0 * far, at.1 + out.1 * far);

        let is_edge = [2.0, 4.0, 6.0].iter().any(|one| {
            [-4.0, -2.0, 0.0, 2.0, 4.0].iter().any(|two| {
                self.along((side + 2) % 4, by(from, *one), by(to, one + two))
                    .is_some_and(|seen| seen > LEAST_SEEN)
            })
        });

        is_edge || side % 2 == 1 && self.is_level(from, to, out)
    }

    /// Whether it is as bright some way beyond a side as inside it. A flat book has a pale fold, and the other page
    /// is as white as this one.
    fn is_level(&self, from: Point, to: Point, out: Point) -> bool {
        const PLACES: usize = 24;
        const SAME: f32 = 0.08;

        // The brightest there, so not the writing.
        let light = |on: Point, way: f32| {
            (6..14)
                .filter_map(|far| {
                    let far = far as f32 * way;
                    let (x, y) = (on.0 + out.0 * far, on.1 + out.1 * far);

                    (x >= 0.0 && y >= 0.0 && x < self.wide as f32 && y < self.high as f32)
                        .then(|| self.gray[y as usize * self.wide + x as usize])
                })
                .max()
                .map(f32::from)
        };
        let (mut same, mut all) = (0, 0);

        for place in 0..PLACES {
            let part = (place as f32 + 0.5) / PLACES as f32;
            let on = (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );

            if let (Some(inside), Some(outside)) = (light(on, -1.0), light(on, 1.0)) {
                all += 1;
                same += usize::from((outside / inside.max(1.0) - 1.0).abs() < SAME);
            }
        }

        all * 2 > PLACES && same * 4 > all * 3
    }

    /// Whether something is seen at each side that is not where the photo ends. White paper on a white
    /// table has no clear side: then nothing speaks against it.
    fn are_seen(&self, four: &[Point; 4]) -> bool {
        const LEAST_SEEN: f32 = 0.35;
        const CLEARLY: f32 = 0.7;

        let near_end = |at: Point| {
            at.0.min(at.1) < 6.0 || at.0 > self.wide as f32 - 6.0 || at.1 > self.high as f32 - 6.0
        };
        let seen: Vec<f32> = (0..4)
            .filter_map(|side| {
                let (from, to) = (four[side], four[(side + 1) % 4]);
                let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);

                if near_end(middle) {
                    return None;
                }

                (0..4)
                    .filter_map(|kind| self.along(kind, from, to))
                    .reduce(f32::max)
            })
            .collect();

        seen.iter().all(|seen| *seen >= LEAST_SEEN) || seen.iter().all(|seen| *seen < CLEARLY)
    }

    /// Whether nearly all of every side is seen: only then a shape made of lines is surely the paper.
    fn are_clear(&self, four: &[Point; 4], kinds: [usize; 4]) -> bool {
        (0..4).all(|side| {
            self.along(kinds[side], four[side], four[(side + 1) % 4])
                .is_some_and(|seen| seen > 0.7)
        })
    }

    /// Whether the photo ends at this side.
    fn is_end(&self, from: Point, to: Point) -> bool {
        const NEAR: f32 = 3.0;

        let (wide, high) = (self.wide as f32 - NEAR, self.high as f32 - NEAR);

        from.0.max(to.0) < NEAR
            || from.1.max(to.1) < NEAR
            || from.0.min(to.0) > wide
            || from.1.min(to.1) > high
    }

    /// How much these four look like the sides of paper, up to 1.
    fn worth(&self, four: &[Point; 4], kinds: [usize; 4], least: f32) -> f32 {
        self.worth_of(four, kinds, least, 0.0, 0.0)
    }

    /// The same, with so much for a side where the photo ends. 0 when it is not more than `known`: a live
    /// camera has no time for what is worse anyway.
    fn worth_of(
        &self,
        four: &[Point; 4],
        kinds: [usize; 4],
        least: f32,
        end: f32,
        known: f32,
    ) -> f32 {
        let mut worth = (area(four) / (self.wide * self.high) as f32).sqrt();

        for side in 0..4 {
            let (from, to) = (four[side], four[(side + 1) % 4]);
            let seen = self.along(kinds[side], from, to).unwrap_or(0.0);
            let seen = if self.is_end(from, to) {
                seen.max(end)
            } else {
                seen
            };

            if seen < least {
                return 0.0;
            }

            // Sides that are seen all of the way say more than how large it is.
            worth *= seen.powi(4) * if kinds[side] > 3 { Self::FAINTER } else { 1.0 };

            // From here on it only becomes less.
            if worth <= known {
                return 0.0;
            }
        }

        for side in 0..4 {
            let runs = self.run_on(four, side);

            if runs > Self::RUNS_ON {
                return 0.0;
            }

            worth *= 1.0 - runs;

            if worth <= known {
                return 0.0;
            }
        }

        worth
    }

    /// Each side moved a little to where most of an edge is.
    fn moved(&self, four: &[Point; 4], kinds: [usize; 4]) -> [Point; 4] {
        let lines: [(Point, f32); 4] = std::array::from_fn(|side| {
            let (from, to) = (four[side], four[(side + 1) % 4]);
            let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
            // To the inside.
            let way = ((from.1 - to.1) / long, (to.0 - from.0) / long);
            let mut best = (-1.0, (from, to));

            for one in -2..=2 {
                for two in -2..=2 {
                    let by = |at: Point, by: i32| {
                        let by = by as f32 * 2.0;

                        (at.0 + way.0 * by, at.1 + way.1 * by)
                    };
                    let (from, to) = (by(from, one), by(to, two));
                    // The nearest of those that are as good.
                    let seen = self.along(kinds[side], from, to).unwrap_or(0.0)
                        - 0.004 * (one.abs() + two.abs()) as f32;

                    if seen > best.0 {
                        best = (seen, (from, to));
                    }
                }
            }

            let (from, to) = best.1;
            let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
            let way = ((from.1 - to.1) / long, (to.0 - from.0) / long);

            (way, from.0 * way.0 + from.1 * way.1)
        });

        std::array::from_fn(|corner| {
            crossing(&lines[(corner + 3) % 4], &lines[corner]).unwrap_or(four[corner])
        })
    }

    /// Four lines that are the paper more surely than those.
    fn better(&self, than: &[Point; 4]) -> Option<([Point; 4], [usize; 4])> {
        const OUT: f32 = 3.0;

        let meet = |one: &(Point, f32), two: &(Point, f32)| {
            let at = crossing(one, two)?;
            let is_in = at.0 > -OUT
                && at.1 > -OUT
                && at.0 < self.wide as f32 + OUT
                && at.1 < self.high as f32 + OUT;

            is_in.then_some(at)
        };
        let least = LEAST * (self.wide * self.high) as f32;
        // A side that is cut off by the photo cannot be seen: that says nothing against it.
        let known = self
            .worth_of(
                &self.moved(than, SIDES),
                SIDES,
                Self::LEAST_SEEN,
                Self::CUT_OFF,
                0.0,
            )
            .max(self.worth_of(than, SIDES, Self::LEAST_SEEN, Self::CUT_OFF, 0.0));
        // The best ones as they are, before each is moved to where its edges are.
        let mut good: Vec<(f32, [Point; 4], [usize; 4])> = Vec::with_capacity(Self::GOOD + 1);

        let both = |side: usize| {
            [Some(side), FAINT_OF[side]]
                .into_iter()
                .flatten()
                .flat_map(|kind| self.longest[kind].iter().map(move |line| (kind, line)))
        };

        for top in &self.longest[0] {
            for (left_kind, left) in both(3) {
                let Some(one) = meet(left, top) else { continue };

                for (right_kind, right) in both(1) {
                    // One of them is the outer side of the book.
                    if left_kind > 3 && right_kind > 3 {
                        continue;
                    }

                    let Some(two) = meet(top, right).filter(|two| two.0 > one.0) else {
                        continue;
                    };

                    // Without an edge between them no fourth side helps.
                    if self
                        .along(0, one, two)
                        .is_none_or(|seen| seen < Self::LEAST_SEEN * 0.6)
                    {
                        continue;
                    }

                    for bottom in &self.longest[2] {
                        let (Some(three), Some(four)) = (meet(right, bottom), meet(bottom, left))
                        else {
                            continue;
                        };
                        let four = [one, two, three, four];

                        if three.1 <= two.1 || four[3].1 <= one.1 || area(&four) < least {
                            continue;
                        }

                        let kinds = [0, right_kind, 2, left_kind];
                        let known = if good.len() < Self::GOOD {
                            0.0
                        } else {
                            good[good.len() - 1].0
                        };
                        let worth = self.worth_of(&four, kinds, Self::LEAST_SEEN * 0.6, 0.0, known);

                        if worth > known {
                            let at = good.partition_point(|known| known.0 >= worth);

                            good.insert(at, (worth, four, kinds));
                            good.truncate(Self::GOOD);
                        }
                    }
                }
            }
        }

        good.into_iter()
            .map(|(_, four, kinds)| {
                let four = self.moved(&self.moved(&four, kinds), kinds);

                (self.worth(&four, kinds, Self::LEAST_SEEN), four, kinds)
            })
            .max_by(|one, two| one.0.total_cmp(&two.0))
            .filter(|(worth, ..)| *worth > known * Self::BETTER)
            .map(|(_, four, kinds)| (four, kinds))
    }
}

/// Where two lines cross that are nearly at right angles, as the sides of paper are.
fn crossing(one: &(Point, f32), two: &(Point, f32)) -> Option<Point> {
    let across = one.0.0 * two.0.1 - one.0.1 * two.0.0;

    (across.abs() > 0.75).then(|| {
        (
            (one.1 * two.0.1 - two.1 * one.0.1) / across,
            (two.1 * one.0.0 - one.1 * two.0.0) / across,
        )
    })
}

/// Whether it is brighter around the shape than in it, at every side that can be seen.
fn is_brighter_outside(gray: &[u8], wide: usize, high: usize, four: &[Point; 4]) -> bool {
    const PLACES: usize = 24;

    let more = |side: usize| {
        let (from, to) = (four[side], four[(side + 1) % 4]);
        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let out = ((to.1 - from.1) / long, (from.0 - to.0) / long);
        let (mut inside, mut outside, mut many) = (0.0, 0.0, 0);

        for place in 1..PLACES {
            let part = place as f32 / PLACES as f32;
            let on = (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            let light = |by: f32| {
                let (x, y) = (on.0 + out.0 * by, on.1 + out.1 * by);

                (x >= 0.0 && y >= 0.0 && x < wide as f32 && y < high as f32)
                    .then(|| f32::from(gray[y as usize * wide + x as usize]))
            };

            for by in [3.0, 5.0] {
                if let (Some(one), Some(two)) = (light(-by), light(by)) {
                    inside += one;
                    outside += two;
                    many += 1;
                }
            }
        }

        (many > PLACES / 2).then(|| outside / f32::max(inside, 1.0))
    };

    let all: Vec<f32> = (0..4).filter_map(more).collect();

    all.len() >= 3 && all.iter().all(|more| *more > 1.01) && all.iter().product::<f32>() > 1.2
}

/// How much of the sides is as sharp as the edge of paper. That of a shadow is soft.
fn sharpness(gray: &[u8], wide: usize, high: usize, four: &[Point; 4]) -> f32 {
    const PLACES: usize = 8;
    const BESIDE: i32 = 5;
    const FAR: usize = 5;
    const REACH: i32 = 9;

    let seen = |x: f32, y: f32| {
        let inside = x >= 0.0 && y >= 0.0 && x < wide as f32 && y < high as f32;

        inside.then(|| f32::from(gray[y as usize * wide + x as usize]))
    };
    let mut sharp = 0;

    for (side, from) in four.iter().enumerate() {
        let to = four[(side + 1) % 4];
        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let along = ((to.0 - from.0) / long, (to.1 - from.1) / long);

        for place in 0..PLACES {
            let at = long * (0.08 + 0.84 * place as f32 / (PLACES - 1) as f32);
            let line: Option<Vec<f32>> = (-REACH..=REACH)
                .map(|off| {
                    let mut sum = 0.0;

                    for beside in -BESIDE..=BESIDE {
                        let at = at + beside as f32;
                        let off = off as f32;

                        sum += seen(
                            from.0 + along.0 * at + along.1 * off + 0.5,
                            from.1 + along.1 * at - along.0 * off + 0.5,
                        )?;
                    }

                    Some(sum / (2 * BESIDE + 1) as f32)
                })
                .collect();
            // At the end of the photo nothing is known.
            let Some(line) = line else {
                continue;
            };
            let steepest = (FAR..line.len() - FAR)
                .map(|at| ((line[at + 1] - line[at - 1]).abs(), at))
                .max_by(|one, two| one.0.total_cmp(&two.0));

            if let Some((step, at)) = steepest
                && step > 3.0 + 0.03 * line[at]
                && step > 0.5 * (line[at + FAR] - line[at - FAR]).abs()
            {
                sharp += 1;
            }
        }
    }

    sharp as f32 / (4 * PLACES) as f32
}

/// White is what has edges all around it: what cannot be reached from the border of the photo.
fn enclosed(edges: &[u8], wide: usize, high: usize, least: u8) -> Vec<u8> {
    let mut out = vec![255; edges.len()];
    let mut next: Vec<usize> = (0..wide)
        .flat_map(|x| [x, (high - 1) * wide + x])
        .chain((0..high).flat_map(|y| [y * wide, y * wide + wide - 1]))
        .collect();

    while let Some(dot) = next.pop() {
        if out[dot] == 0 || edges[dot] >= least {
            continue;
        }

        out[dot] = 0;

        let (x, y) = (dot % wide, dot / wide);

        next.extend(
            [
                (x > 0).then(|| dot - 1),
                (x + 1 < wide).then(|| dot + 1),
                (y > 0).then(|| dot - wide),
                (y + 1 < high).then(|| dot + wide),
            ]
            .into_iter()
            .flatten(),
        );
    }

    out
}

/// Move each side to where the light changes most near it, and the corners to where they meet.
fn settle(photo: &Picture, four: [Point; 4], weakest: bool) -> [Point; 4] {
    const POINTS: usize = 32;

    let (wide, high) = (photo.wide as f32, photo.high as f32);
    let step = (wide.max(high) / 900.0).max(1.0);
    let reach = (wide.max(high) / LOOK as f32 * 2.5 / step).ceil().max(3.0) as i32;
    let dots = four.map(|(x, y)| (x * wide, y * high));
    let seen = |at: Point| {
        let inside = at.0 >= 0.0 && at.1 >= 0.0 && at.0 < wide && at.1 < high;

        inside.then(|| {
            let at = (at.1 as usize * photo.wide + at.0 as usize) * 4;
            let dot = &photo.dots[at..at + 3];

            if weakest {
                f32::from(dot[0].min(dot[1]).min(dot[2]))
            } else {
                luma(dot) as f32
            }
        })
    };
    // A side as a place on it and where it goes.
    let sides: [(Point, Point); 4] = std::array::from_fn(|side| {
        let (from, to) = (dots[side], dots[(side + 1) % 4]);
        let long = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let along = ((to.0 - from.0) / long, (to.1 - from.1) / long);
        let out = (along.1, -along.0);
        let mut found = Vec::with_capacity(POINTS);

        for point in 0..POINTS {
            let share = 0.06 + 0.88 * point as f32 / (POINTS - 1) as f32;
            let on = (
                from.0 + (to.0 - from.0) * share,
                from.1 + (to.1 - from.1) * share,
            );
            // Three beside each other, against noise.
            let line: Option<Vec<f32>> = (-reach - 2..=reach + 2)
                .map(|off| {
                    let mut sum = 0.0;

                    for beside in [-1.5, 0.0, 1.5] {
                        sum += seen((
                            on.0 + (out.0 * off as f32 + along.0 * beside) * step,
                            on.1 + (out.1 * off as f32 + along.1 * beside) * step,
                        ))?;
                    }

                    Some(sum / 3.0)
                })
                .collect();
            let Some(line) = line else {
                continue;
            };
            let best = (2..line.len() - 2)
                .map(|at| {
                    let change = (line[at - 2] + line[at - 1] - line[at + 1] - line[at + 2]).abs();

                    (change / 2.0, at)
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));

            if let Some((change, at)) = best
                && change > 6.0
            {
                let off = (at as i32 - reach - 2) as f32 * step;

                found.push((on.0 + out.0 * off, on.1 + out.1 * off));
            }
        }

        // Writing and shadows are on some of them: those far from the others do not count.
        for _ in 0..4 {
            if found.len() < POINTS / 2 {
                return (from, along);
            }

            let line = through(&found);
            let mut off: Vec<f32> = found.iter().map(|at| away(line, *at)).collect();

            off.sort_by(f32::total_cmp);

            let most = (off[off.len() / 2] * 2.5).max(step);
            let many = found.len();

            found.retain(|at| away(line, *at) <= most);

            if found.len() == many {
                return line;
            }
        }

        if found.len() < POINTS / 2 {
            (from, along)
        } else {
            through(&found)
        }
    });
    let most = reach as f32 * step * 2.0;

    std::array::from_fn(|corner| {
        let old = dots[corner];
        let (a, b) = (sides[(corner + 3) % 4], sides[corner]);
        let across = a.1.0 * b.1.1 - a.1.1 * b.1.0;

        if across.abs() < 0.1 {
            return four[corner];
        }

        let far = ((b.0.0 - a.0.0) * b.1.1 - (b.0.1 - a.0.1) * b.1.0) / across;
        let new = (a.0.0 + a.1.0 * far, a.0.1 + a.1.1 * far);

        if (new.0 - old.0).hypot(new.1 - old.1) > most {
            four[corner]
        } else {
            (new.0 / wide, new.1 / high)
        }
    })
}

/// The line nearest to all points: one on it, and where it goes.
fn through(points: &[Point]) -> (Point, Point) {
    let many = points.len().max(1) as f32;
    let middle = points.iter().fold((0.0, 0.0), |sum, at| {
        (sum.0 + at.0 / many, sum.1 + at.1 / many)
    });
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);

    for at in points {
        let (x, y) = (at.0 - middle.0, at.1 - middle.1);

        xx += x * x;
        xy += x * y;
        yy += y * y;
    }

    let turn = (2.0 * xy).atan2(xx - yy) / 2.0;

    (middle, (turn.cos(), turn.sin()))
}

fn away(line: (Point, Point), at: Point) -> f32 {
    ((at.0 - line.0.0) * line.1.1 - (at.1 - line.0.1) * line.1.0).abs()
}

/// `step` dots become one.
fn shrink(photo: &Picture, step: usize, wide: usize, high: usize, weakest: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(wide * high);

    for y in 0..high {
        for x in 0..wide {
            let (mut sum, mut count) = (0, 0);

            for row in (y * step..(y + 1) * step).step_by(step.div_ceil(4)) {
                for column in (x * step..(x + 1) * step).step_by(step.div_ceil(4)) {
                    let at = (row * photo.wide + column) * 4;
                    let dot = &photo.dots[at..at + 3];

                    sum += if weakest {
                        u32::from(dot[0].min(dot[1]).min(dot[2]))
                    } else {
                        luma(dot)
                    };
                    count += 1;
                }
            }

            out.push((sum / count) as u8);
        }
    }

    out
}

pub(crate) fn luma(dot: &[u8]) -> u32 {
    (u32::from(dot[0]) * 77 + u32::from(dot[1]) * 151 + u32::from(dot[2]) * 28) >> 8
}

/// Writing on the paper should not cut it.
fn blur(gray: &[u8], wide: usize, high: usize) -> Vec<u8> {
    let mut out = gray.to_vec();

    for y in 1..high - 1 {
        for x in 1..wide - 1 {
            let sum: u32 = (y - 1..=y + 1)
                .flat_map(|row| gray[row * wide + x - 1..=row * wide + x + 1].iter())
                .map(|dot| u32::from(*dot))
                .sum();

            out[y * wide + x] = (sum / 9) as u8;
        }
    }

    out
}

/// The brightness that parts the dots best into dark and bright ones (Otsu).
fn parting(gray: &[u8]) -> u8 {
    let mut many = [0_u32; 256];

    for dot in gray {
        many[usize::from(*dot)] += 1;
    }

    let all = gray.len() as f64;
    let sum: f64 = (0_u32..).zip(many).map(|(at, n)| f64::from(at * n)).sum();
    let (mut under, mut under_sum) = (0.0, 0.0);
    let (mut best, mut found) = (0.0, 127);

    for (at, n) in (0_u8..=255).zip(many) {
        under += f64::from(n);
        under_sum += f64::from(at) * f64::from(n);

        let over = all - under;

        if under == 0.0 || over == 0.0 {
            continue;
        }

        let apart = under_sum / under - (sum - under_sum) / over;
        let worth = under * over * apart * apart;

        if worth > best {
            best = worth;
            found = at;
        }
    }

    found
}

/// The largest bright part as a shape of four corners, and how much it looks like paper.
fn paper(gray: &[u8], wide: usize, high: usize, from: u8) -> Option<(f32, [Point; 4])> {
    let mut seen = vec![false; gray.len()];
    let mut largest: Vec<usize> = Vec::new();

    for start in 0..gray.len() {
        if seen[start] || gray[start] <= from {
            continue;
        }

        let mut part = vec![start];
        let mut at = 0;

        seen[start] = true;

        while let Some(&dot) = part.get(at) {
            let (x, y) = (dot % wide, dot / wide);

            at += 1;

            for next in [
                (x > 0).then(|| dot - 1),
                (x + 1 < wide).then(|| dot + 1),
                (y > 0).then(|| dot - wide),
                (y + 1 < high).then(|| dot + wide),
            ]
            .into_iter()
            .flatten()
            {
                if !seen[next] && gray[next] > from {
                    seen[next] = true;
                    part.push(next);
                }
            }
        }

        if part.len() > largest.len() {
            largest = part;
        }
    }

    // The outline has all that matters.
    let mut ends = vec![(usize::MAX, 0); high];

    for dot in &largest {
        let (x, y) = (dot % wide, dot / wide);

        ends[y] = (ends[y].0.min(x), ends[y].1.max(x));
    }

    let points = ends
        .iter()
        .enumerate()
        .filter(|(_, (left, _))| *left != usize::MAX)
        .flat_map(|(y, (left, right))| [(*left as f32, y as f32), (*right as f32, y as f32)])
        .collect();
    let four = to_four(hull(points))?;
    let whole = (wide * high) as f32;
    let share = area(&four) / whole;

    if share < LEAST {
        return None;
    }

    // Writing leaves holes in it. The rest should fill its four corners, and not much more.
    let row_filled: f32 = ends
        .iter()
        .filter(|(left, _)| *left != usize::MAX)
        .map(|(left, right)| (right - left + 1) as f32)
        .sum();
    let filled = (row_filled / area(&four).max(1.0)).min(1.0);
    let solid = largest.len() as f32 / row_filled.max(1.0);
    let margin = 1.5;
    let sides = [
        four.iter().filter(|p| p.0 < margin).count(),
        four.iter().filter(|p| p.1 < margin).count(),
        four.iter()
            .filter(|p| p.0 > wide as f32 - 1.0 - margin)
            .count(),
        four.iter()
            .filter(|p| p.1 > high as f32 - 1.0 - margin)
            .count(),
    ]
    .iter()
    .filter(|count| **count >= 2)
    .count();
    // One that ends where the photo ends is more likely the table.
    let whole_photo = 0.6_f32.powi(i32::try_from(sides).unwrap_or(4));

    (filled > 0.75).then(|| {
        (
            filled.powi(4) * solid * share.sqrt() * whole_photo,
            in_order(four),
        )
    })
}

fn cross(a: Point, b: Point, c: Point) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();

    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut out: Vec<Point> = Vec::new();

        for point in points {
            while out.len() > 1 && cross(out[out.len() - 2], out[out.len() - 1], point) <= 0.0 {
                out.pop();
            }

            out.push(point);
        }

        out.pop();
        out
    };
    let mut out = half(&mut points.iter().copied());

    out.extend(half(&mut points.iter().rev().copied()));
    out
}

fn area(shape: &[Point]) -> f32 {
    let mut sum = 0.0;

    for (at, a) in shape.iter().enumerate() {
        let b = shape[(at + 1) % shape.len()];

        sum += a.0 * b.1 - b.0 * a.1;
    }

    sum.abs() / 2.0
}

/// Take sides away, each time the one that adds the least, until four are left. So a round or
/// folded corner becomes the corner it was.
fn to_four(mut shape: Vec<Point>) -> Option<[Point; 4]> {
    while shape.len() > 4 {
        let many = shape.len();
        let mut best: Option<(f32, usize, Point)> = None;

        for at in 0..many {
            let (before, a) = (shape[(at + many - 1) % many], shape[at]);
            let (b, after) = (shape[(at + 1) % many], shape[(at + 2) % many]);

            // Where its neighbors meet.
            let (one, two) = (
                (a.0 - before.0, a.1 - before.1),
                (b.0 - after.0, b.1 - after.1),
            );
            let across = one.0 * two.1 - one.1 * two.0;

            if across.abs() < 1e-4 {
                continue;
            }

            let along = ((b.0 - a.0) * two.1 - (b.1 - a.1) * two.0) / across;
            let back = ((b.0 - a.0) * one.1 - (b.1 - a.1) * one.0) / across;

            if along < 0.0 || back < 0.0 {
                continue;
            }

            let meet = (a.0 + along * one.0, a.1 + along * one.1);
            let more = cross(a, b, meet).abs() / 2.0;

            if best.as_ref().is_none_or(|(least, ..)| more < *least) {
                best = Some((more, at, meet));
            }
        }

        let (_, at, meet) = best?;

        shape[at] = meet;
        shape.remove((at + 1) % many);
    }

    shape.try_into().ok()
}

/// At the top left first, then clockwise.
fn in_order(mut four: [Point; 4]) -> [Point; 4] {
    let middle = (
        four.iter().map(|p| p.0).sum::<f32>() / 4.0,
        four.iter().map(|p| p.1).sum::<f32>() / 4.0,
    );
    let turn = |p: &Point| (p.1 - middle.1).atan2(p.0 - middle.0);

    four.sort_by(|a, b| turn(a).total_cmp(&turn(b)));

    let first = (0..4)
        .min_by(|a, b| (four[*a].0 + four[*a].1).total_cmp(&(four[*b].0 + four[*b].1)))
        .unwrap_or(0);

    four.rotate_left(first);
    four
}

// endregion: --- Finding the paper

// region:    --- Making it straight and clean

/// What is between `corners` as a straight page. Its longer side has at most `largest` dots.
pub fn straighten(photo: &Picture, corners: [Point; 4], largest: usize) -> Picture {
    drawn(photo, corners, largest, None)
}

/// The same with its lines level, if they are not.
pub fn flatten(photo: &Picture, corners: [Point; 4], largest: usize) -> Picture {
    // A small one is enough to see how they slope. Then it is drawn once: twice would make it soft.
    let slopes = level::slopes(&straighten(photo, corners, level::LOOK));

    drawn(photo, corners, largest, slopes.as_ref())
}

fn drawn(
    photo: &Picture,
    corners: [Point; 4],
    largest: usize,
    slopes: Option<&level::Slopes>,
) -> Picture {
    let (wide, high) = (photo.wide as f32, photo.high as f32);
    let [a, b, c, d] = corners.map(|(x, y)| (x * wide, y * high));
    let far = |one: Point, two: Point| (one.0 - two.0).hypot(one.1 - two.1);
    let mut width = far(a, b).max(far(d, c)).max(8.0);
    let mut height = far(a, d).max(far(b, c)).max(8.0);

    // Seen from the side a sheet looks shorter: when it is nearly one of the usual, it is one.
    for sheet in [2_f32.sqrt(), 11.0 / 8.5, 85.6 / 54.0] {
        if (height / width / sheet - 1.0).abs() < 0.06 {
            height = width * sheet;
            break;
        }

        if (width / height / sheet - 1.0).abs() < 0.06 {
            width = height * sheet;
            break;
        }
    }

    let less = (largest as f32 / width.max(height)).min(1.0);
    let out_wide = (width * less).round().max(1.0) as usize;
    let out_high = (height * less).round().max(1.0) as usize;

    // From the page to the photo, seen in perspective.
    let (one, two) = ((b.0 - c.0, b.1 - c.1), (d.0 - c.0, d.1 - c.1));
    let sum = (a.0 - b.0 + c.0 - d.0, a.1 - b.1 + c.1 - d.1);
    let across = one.0 * two.1 - two.0 * one.1;
    let (g, h) = if across.abs() < 1e-3 {
        (0.0, 0.0)
    } else {
        (
            (sum.0 * two.1 - two.0 * sum.1) / across,
            (one.0 * sum.1 - sum.0 * one.1) / across,
        )
    };
    let right = (b.0 - a.0 + g * b.0, b.1 - a.1 + g * b.1);
    let down = (d.0 - a.0 + h * d.0, d.1 - a.1 + h * d.1);
    let lines = slopes.map(|slopes| level::Lines::new(slopes, out_wide, out_high));
    let mut dots = vec![255; out_wide * out_high * 4];

    for (row, line) in dots.chunks_exact_mut(out_wide * 4).enumerate() {
        let start = |v: f32| (down.0 * v + a.0, down.1 * v + a.1, h * v + 1.0);
        let level = lines.as_ref().map(|lines| lines.row(row));
        let mut start_here = start((row as f32 + 0.5) / out_high as f32);

        for (column, dot) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let u = (column as f32 + 0.5) / out_wide as f32;

            if let Some(level) = &level {
                let y = level.at(column);

                // Nothing of the photo comes here: it stays white.
                if !(-1.0..out_high as f32).contains(&y) {
                    continue;
                }

                start_here = start((y + 0.5) / out_high as f32);
            }

            let start = start_here;
            let less = 1.0 / (g * u + start.2);
            let x = (right.0 * u + start.0) * less - 0.5;
            let y = (right.1 * u + start.1) * less - 0.5;

            between_dots(photo, x, y, dot);
        }
    }

    Picture {
        wide: out_wide,
        high: out_high,
        dots,
    }
}

/// The color at a place between dots.
pub(crate) fn between_dots(photo: &Picture, x: f32, y: f32, into: &mut [u8]) {
    let x = x.clamp(0.0, (photo.wide - 1) as f32);
    let y = y.clamp(0.0, (photo.high - 1) as f32);
    let (left, top) = (x as usize, y as usize);
    let (right, under) = (
        (left + 1).min(photo.wide - 1),
        (top + 1).min(photo.high - 1),
    );
    // Whole numbers, of 256 parts: a phone has millions of these to do.
    let part_x = ((x - left as f32) * 256.0) as u32;
    let part_y = ((y - top as f32) * 256.0) as u32;
    let dot = |x: usize, y: usize| {
        let at = (y * photo.wide + x) * 4;

        &photo.dots[at..at + 4]
    };
    let (one, two) = (dot(left, top), dot(right, top));
    let (three, four) = (dot(left, under), dot(right, under));

    for (color, value) in into[..3].iter_mut().enumerate() {
        let over = u32::from(one[color]) * (256 - part_x) + u32::from(two[color]) * part_x;
        let below = u32::from(three[color]) * (256 - part_x) + u32::from(four[color]) * part_x;

        *value = ((over * (256 - part_y) + below * part_y + 32_768) >> 16) as u8;
    }
}

/// Give the page the look. Shadows go, as the paper is made white everywhere.
pub fn clean(page: &mut Picture, look: Look) {
    if look == Look::Photo {
        return;
    }

    let cell = (page.wide.max(page.high) / 64).max(8);
    let (across, down) = (page.wide.div_ceil(cell), page.high.div_ceil(cell));
    let light = paper_light(page, cell, across, down);

    divide(page, cell, &light, PAPER, 0.0);

    // Where a shadow ends the light changes inside of a cell too: what is left goes the second time.
    if (SHADOW_LEAST..SHADOW_MOST).contains(&shadow(&light, across, |_| true).0) {
        let fine = (cell / 2).max(6);
        let (across, down) = (page.wide.div_ceil(fine), page.high.div_ceil(fine));
        // Only a little darker: what is darker than that now is a picture and no shadow.
        let left = cells_light(page, fine, across, down)
            .into_iter()
            .map(|cell| cell.map(|value| value.max(FAINT)))
            .collect();

        divide(
            page,
            fine,
            &step(left, across, down, Near::Middle),
            PAPER,
            0.0,
        );
    }

    even(page);
    deepen(page, cell, &light);

    for dot in page.dots.as_chunks_mut::<4>().0 {
        for value in &mut dot[..3] {
            *value = (f32::from(*value) * (255.0 / PAPER / (WHITE - BLACK)) - LESS) as u8;
        }
    }

    trim(page);
    crate::ruled::lift_fold(page);
    crate::ruled::straighten(page);

    if look != Look::Clean {
        for dot in page.dots.as_chunks_mut::<4>().0 {
            let mut gray = luma(dot) as f32 / 255.0;

            if look == Look::Ink {
                gray = f32::from(curve(gray, 0.42, 0.72)) / 255.0;
            }

            dot[..3].fill((gray * 255.0) as u8);
        }
    }
}

/// So many dots at the longer side are enough to see what is light and what is not.
const COARSE: usize = 500;

/// The page small, and how many of its dots became one.
fn coarse(page: &Picture) -> Option<(Picture, usize)> {
    let step = page.wide.max(page.high).div_ceil(COARSE).max(1);
    let (wide, high) = (page.wide / step, page.high / step);

    if wide < 32 || high < 32 {
        return None;
    }

    let mut dots = vec![255; wide * high * 4];

    for (at, dot) in dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (left, top) = (at % wide * step, at / wide * step);

        for (color, value) in dot[..3].iter_mut().enumerate() {
            let sum: usize = (top..top + step)
                .flat_map(|y| (left..left + step).map(move |x| (y, x)))
                .map(|(y, x)| usize::from(page.dots[(y * page.wide + x) * 4 + color]))
                .sum();

            *value = (sum / (step * step)) as u8;
        }
    }

    Some((Picture::new(wide, high, dots)?, step))
}

/// What is left of a shadow is a soft gray, most of all where a book bends to its fold. It becomes white. A
/// picture is darker or has a color, and stays.
fn even(page: &mut Picture) {
    /// Writing is thinner than twice that, as a part of the longer side.
    const THIN: usize = 80;
    /// So near to a side it is the fold or the shade of the edge, and not a picture.
    const BESIDE: f32 = 0.12;

    let Some((small, step)) = coarse(page) else {
        return;
    };
    let (wide, high) = (small.wide, small.high);
    let thin = (wide.max(high) / THIN).max(2);
    let light = near_by(&small.dots, (wide, high), thin, u8::max);
    let light = near_by(&light, (wide, high), thin, u8::min);
    let by: Vec<[f32; 3]> = light
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(|(at, dot)| {
            let bright = luma(dot) as f32 / PAPER;
            let most = f32::from(dot[0].max(dot[1]).max(dot[2]));
            let least = f32::from(dot[0].min(dot[1]).min(dot[2]));
            let color = (most - least) / most.max(1.0);
            let across = (at % wide) as f32 / wide as f32;
            let beside = 1.0 - (across.min(1.0 - across) / BESIDE).min(1.0);
            let dark = 0.8 - 0.25 * beside;
            let sure = ((bright - dark) / 0.1).clamp(0.0, 1.0)
                * ((0.2 + 0.4 * beside - color) / 0.1).clamp(0.0, 1.0);

            std::array::from_fn(|which| {
                let more = PAPER / f32::from(dot[which]).max(1.0);

                1.0 + (more.max(1.0) - 1.0) * sure
            })
        })
        .collect();

    for (y, row) in page.dots.chunks_exact_mut(page.wide * 4).enumerate() {
        let (top, under, part_y) = place(y, step, high);

        for (x, dot) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (left, right, part_x) = place(x, step, wide);

            for (color, value) in dot[..3].iter_mut().enumerate() {
                let along = |row: usize| {
                    let (from, to) = (by[row * wide + left][color], by[row * wide + right][color]);

                    from + (to - from) * part_x
                };

                *value = (f32::from(*value) * (along(top) * (1.0 - part_y) + along(under) * part_y))
                    as u8;
            }
        }
    }
}

/// Paper has round corners and is never quite straight: what is dark at the very edge of the page, and only
/// there, is the table under it, and becomes white. Words that touch the edge stay.
fn trim(page: &mut Picture) {
    /// So far it goes in at most, as a part of the longer side.
    const DEEP_IN: f32 = 0.06;
    const DARK: usize = 215;

    let Some((small, step)) = coarse(page) else {
        return;
    };
    let (wide, high) = (small.wide, small.high);
    let far = (wide.max(high) as f32 * DEEP_IN) as usize;
    let is_dark: Vec<bool> = small
        .dots
        .as_chunks::<4>()
        .0
        .iter()
        .map(|dot| (luma(dot) as usize) < DARK)
        .collect();
    let in_from = |at: usize| {
        let (x, y) = (at % wide, at / wide);

        x.min(y).min(wide - 1 - x).min(high - 1 - y)
    };
    let mut known = vec![false; wide * high];
    let mut away = vec![false; wide * high];

    for from in 0..wide * high {
        if in_from(from) > 0 || !is_dark[from] || known[from] {
            continue;
        }

        let mut all = vec![from];
        let mut next = 0;

        known[from] = true;

        while let Some(&at) = all.get(next) {
            next += 1;

            for near in around(at, wide, high) {
                if is_dark[near] && !known[near] {
                    known[near] = true;
                    all.push(near);
                }
            }
        }

        // A drawing or a line that goes on into the page belongs to it. A word is short along the edge.
        let at_edge = all.iter().filter(|at| in_from(**at) == 0);
        let is_corner = at_edge.clone().any(|at| {
            (at % wide).min(wide - 1 - at % wide) + (at / wide).min(high - 1 - at / wide) < 3
        });

        if at_edge.clone().count() < if is_corner { far / 8 } else { far } {
            continue;
        }

        // Straight in from the edge, as long as it is dark: not what lies behind.
        for &at in at_edge {
            let (x, y) = (at % wide, at / wide);
            let ways = [
                (x == 0, 1_isize),
                (x == wide - 1, -1),
                (y == 0, wide as isize),
                (y == high - 1, -(wide as isize)),
            ];

            for (_, way) in ways.into_iter().filter(|(is_here, _)| *is_here) {
                let dark: Vec<usize> = (0..=far as isize)
                    .map(|by| (at as isize + way * by) as usize)
                    .take_while(|at| is_dark.get(*at).is_some_and(|dark| *dark))
                    .collect();

                // It goes on into the page: a picture.
                if dark.len() > far {
                    continue;
                }

                for near in dark.into_iter().flat_map(|at| around(at, wide, high)) {
                    away[near] = true;
                }
            }
        }
    }

    for (y, row) in page.dots.chunks_exact_mut(page.wide * 4).enumerate() {
        for (x, dot) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if away[(y / step).min(high - 1) * wide + (x / step).min(wide - 1)] {
                dot[..3].fill(255);
            }
        }
    }
}

/// What a cell has on it.
#[derive(Clone, Copy)]
enum On {
    Paper,
    Picture,
    /// How much darker than the paper, and how much of that is only grain.
    Writing(f32, f32),
}

/// Writing that much light or a soft photo made pale becomes dark, as it is elsewhere on the page. Only
/// where nearly all is paper: a gray picture stays gray.
/// `light` is how bright the paper was in each part: where it was dark, the noise of the camera is stronger too.
fn deepen(page: &mut Picture, cell: usize, light: &[[f32; 3]]) {
    let (across, down) = (page.wide.div_ceil(cell), page.high.div_ceil(cell));
    let cells: Vec<On> = (0..across * down)
        .map(|at| what_is_on(page, cell, at % across, at / across))
        .collect();
    // How many times darker, and from where on. The darkest writing near says how pale it is here: a thin
    // line beside a word is no other light.
    let mut by: Vec<Option<[f32; 3]>> = (0..cells.len())
        .map(|at| {
            let (mut deep, mut grain, mut pictures) = (0.0_f32, 0.0_f32, 0);

            for near in around(at, across, down) {
                match cells[near] {
                    On::Paper => {}
                    On::Picture => pictures += 1,
                    On::Writing(dark, rough) => {
                        deep = deep.max(dark);
                        grain = grain.max(rough);
                    }
                }
            }

            if pictures >= PICTURE {
                // Nothing in a picture is a line.
                Some([1.0, WRITTEN, 0.0])
            } else {
                (deep > 0.0).then(|| {
                    let noise = (LIGHT / light[at][1]).clamp(1.0, 4.0);

                    [
                        (DEEP / deep).clamp(1.0, DEEPER),
                        grain,
                        1.0 / (THIN_LEAST * noise),
                    ]
                })
            }
        })
        .collect();

    // Between the words it is as it is around them: light does not change from one word to the next.
    for _ in 0..2 {
        by = (0..by.len())
            .map(|at| {
                by[at].or_else(|| {
                    let near: Vec<[f32; 3]> = around(at, across, down)
                        .filter_map(|near| by[near])
                        .collect();

                    (!near.is_empty()).then(|| {
                        std::array::from_fn(|which| {
                            near.iter().map(|one| one[which]).sum::<f32>() / near.len() as f32
                        })
                    })
                })
            })
            .collect();
    }

    let by = by
        .into_iter()
        .map(|one| one.unwrap_or([1.0, WRITTEN, 0.0]))
        .collect();
    let by = step(by, across, down, Near::Middle);
    let gray: Vec<u8> = page
        .dots
        .as_chunks::<4>()
        .0
        .iter()
        .map(|dot| luma(dot) as u8)
        .collect();
    let near = middle_near(&gray, page.wide, page.high, (cell / 4).max(2));

    for (y, row) in page.dots.chunks_exact_mut(page.wide * 4).enumerate() {
        let (top, under, part_y) = place(y, cell, down);

        for (x, dot) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let dark = PAPER - luma(dot) as f32;

            // Most of a page is paper.
            if dark < WRITTEN / 3.0 {
                continue;
            }

            let (left, right, part_x) = place(x, cell, across);
            let [more, grain, thin] = std::array::from_fn(|which| {
                let along = |row: usize| {
                    let (from, to) = (
                        by[row * across + left][which],
                        by[row * across + right][which],
                    );

                    from + (to - from) * part_x
                };

                along(top) * (1.0 - part_y) + along(under) * part_y
            });
            // The grain of the paper stays as pale as it is.
            let over = f32::from(near[y * page.wide + x]) - (PAPER - dark);
            let line = (over * thin - 1.0).clamp(0.0, 1.0);
            let drawn = dark + over.max(0.0) * THIN * line;
            let sure = ((drawn / grain - 0.4) / 0.6).clamp(0.0, 1.0).max(line);
            let more = (1.0 + (more - 1.0) * sure) * drawn / dark;

            for value in &mut dot[..3] {
                *value = (PAPER - (PAPER - f32::from(*value)) * more) as u8;
            }
        }
    }
}

/// The middle of all dots up to `far` away from each, along both sides.
fn middle_near(gray: &[u8], wide: usize, high: usize, far: usize) -> Vec<u8> {
    let mut along = vec![0; gray.len()];

    for (row, into) in gray.chunks_exact(wide).zip(along.chunks_exact_mut(wide)) {
        let mut sum: u32 = row.iter().take(far).map(|value| u32::from(*value)).sum();
        let mut many = far.min(wide) as u32;

        for x in 0..wide {
            if let Some(value) = row.get(x + far) {
                sum += u32::from(*value);
                many += 1;
            }

            if x > far {
                sum -= u32::from(row[x - far - 1]);
                many -= 1;
            }

            into[x] = (sum / many) as u8;
        }
    }

    let mut both = vec![0; gray.len()];
    let mut sums = vec![0_u32; wide];
    let mut many = 0;

    for y in 0..far.min(high) {
        many += 1;

        for (sum, value) in sums.iter_mut().zip(&along[y * wide..]) {
            *sum += u32::from(*value);
        }
    }

    for (y, into) in both.chunks_exact_mut(wide).enumerate() {
        if y + far < high {
            many += 1;

            for (sum, value) in sums.iter_mut().zip(&along[(y + far) * wide..]) {
                *sum += u32::from(*value);
            }
        }

        if y > far {
            many -= 1;

            for (sum, value) in sums.iter_mut().zip(&along[(y - far - 1) * wide..]) {
                *sum -= u32::from(*value);
            }
        }

        for (value, sum) in into.iter_mut().zip(&sums) {
            *value = (sum / many) as u8;
        }
    }

    both
}

fn what_is_on(page: &Picture, cell: usize, column: usize, row: usize) -> On {
    let mut many = [0_u32; 256];
    let mut all = 0;

    for y in (row * cell..((row + 1) * cell).min(page.high)).step_by(2) {
        for x in (column * cell..((column + 1) * cell).min(page.wide)).step_by(2) {
            let at = (y * page.wide + x) * 4;

            many[luma(&page.dots[at..at + 4]) as usize] += 1;
            all += 1;
        }
    }

    // As dark as the darkest `share` of it.
    let darkest = |share: u32| {
        let mut left = all * share / 100;

        for (at, n) in many.iter().enumerate() {
            if *n > left {
                return (PAPER - at as f32).max(0.0);
            }

            left -= n;
        }

        0.0
    };
    let (deep, half) = (darkest(3), darkest(45));
    // Writing leaves most of the paper free. What is left of a shadow's edge is broad and soft.
    let grain = (half * GRAIN).max(darkest(22) * BROAD).max(WRITTEN);

    if deep < grain.min(WRITTEN * 3.0) {
        On::Paper
    } else if half > deep * 0.5 && darkest(88) > deep * 0.3 {
        // Between small letters that are not sharp there is still some paper; in a picture there is none.
        On::Picture
    } else if deep < grain.min(DEEP / 3.0) {
        On::Paper
    } else {
        // Letters that are not sharp are broad too: all of them has to become dark, not only their middle.
        On::Writing(deep, grain.min((deep * 0.4).max(WRITTEN)))
    }
}

/// Between which two cells of `many` a dot lies, and how far on the way to the second.
fn place(at: usize, cell: usize, many: usize) -> (usize, usize, f32) {
    let at = ((at as f32 + 0.5) / cell as f32 - 0.5).clamp(0.0, (many - 1) as f32);
    let low = at as usize;

    (low, (low + 1).min(many - 1), at - low as f32)
}

/// Each dot by the light there, which is known for the middle of each cell. Paper becomes `white`, and
/// then all is darker by `less`.
fn divide(page: &mut Picture, cell: usize, light: &[[f32; 3]], white: f32, less: f32) {
    let (across, down) = (page.wide.div_ceil(cell), page.high.div_ceil(cell));
    let columns: Vec<_> = (0..page.wide).map(|x| place(x, cell, across)).collect();

    for (y, row) in page.dots.chunks_exact_mut(page.wide * 4).enumerate() {
        let (top, under, part_y) = place(y, cell, down);
        // How much brighter it has to be along this row, once for all of its dots.
        let along: Vec<[f32; 3]> = (0..across)
            .map(|x| {
                let (over, below) = (light[top * across + x], light[under * across + x]);

                std::array::from_fn(|color| {
                    white / (over[color] * (1.0 - part_y) + below[color] * part_y)
                })
            })
            .collect();

        for (dot, (left, right, part_x)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            let (from, to) = (along[*left], along[*right]);

            for (color, value) in dot[..3].iter_mut().enumerate() {
                let by = from[color] + (to[color] - from[color]) * part_x;

                // Ends at 0 and 255 by itself.
                *value = (f32::from(*value) * by - less) as u8;
            }
        }
    }
}

/// How much of the paper is in a shadow, from 0 to 1, and how bright the paper is outside of it.
fn shadow(
    light: &[[f32; 3]],
    across: usize,
    is_paper: impl Fn((usize, usize)) -> bool,
) -> (f32, [f32; 3]) {
    let mut cells: Vec<[f32; 3]> = light
        .iter()
        .enumerate()
        .filter(|(at, _)| is_paper((at % across, at / across)))
        .map(|(_, cell)| *cell)
        .collect();

    if cells.is_empty() {
        return (0.0, [255.0; 3]);
    }

    let sum = |cell: &[f32; 3]| cell.iter().sum::<f32>();

    cells.sort_unstable_by(|one, two| sum(one).total_cmp(&sum(two)));

    let bright = cells[cells.len() * 9 / 10];
    let dark = cells.partition_point(|cell| sum(cell) < DIM * sum(&bright));

    (dark as f32 / cells.len() as f32, bright)
}

/// What makes the paper white that a camera sees now: a picture as large as `photo` that does it when it is laid
/// over the other as `color-dodge`, and how much of the paper is in a shadow. `None` when no paper is there.
pub fn shade(photo: &Picture, corners: &[Point; 4]) -> Option<(Picture, f32)> {
    /// Writing is thinner than twice that, as a part of the longer side.
    const THIN: usize = 80;
    /// What is so much darker than the paper around it is no shadow, but printed.
    const PRINTED: f32 = 0.17;
    /// Paper that is nearly white becomes white, with its grain.
    const WHITE: f32 = 0.9;

    let (wide, high) = (photo.wide, photo.high);
    let cell = (wide.max(high) / 48).max(4);
    let (across, down) = (wide.div_ceil(cell), high.div_ceil(cell));
    let is_paper = |x: f32, y: f32| {
        (0..4).all(|side| cross(corners[side], corners[(side + 1) % 4], (x, y)) > 0.0)
    };
    let rough = smooth(cells_light(photo, cell, across, down), across, down);
    let (share, _) = shadow(&rough, across, |(x, y)| {
        is_paper(
            (x as f32 + 0.5) / across as f32,
            (y as f32 + 0.5) / down as f32,
        )
    });

    // Brightest near by, then darkest near by: thin writing is gone, and the edge of a shadow stays where it is.
    // One dot further to the dark: no line is left there.
    let thin = (wide.max(high) / THIN).max(2);
    let light = near_by(&photo.dots, (wide, high), thin, u8::max);
    let light = near_by(&light, (wide, high), thin + 1, u8::min);
    let mut dots = vec![0; photo.dots.len()];

    for (at, (dot, light)) in dots
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(light.as_chunks::<4>().0)
        .enumerate()
    {
        let (x, y) = (at % wide, at / wide);

        dot[3] = 255;

        let rough = &rough[y / cell * across + x / cell];
        let is_printed =
            (luma(light) as f32) < PRINTED * luma(&rough.map(|value| value as u8)) as f32;

        for color in 0..3 {
            let light = if is_printed {
                rough[color]
            } else {
                f32::from(light[color])
            };

            dot[color] = ((1.0 - light * WHITE / 255.0).clamp(0.0, 0.85) * 255.0) as u8;
        }
    }

    Some((
        Picture::new(wide, high, dots)?,
        if share < SHADOW_MOST { share } else { 0.0 },
    ))
}

/// Each dot becomes the brightest or darkest of those at most `far` beside it.
fn near_by(
    dots: &[u8],
    (wide, high): (usize, usize),
    far: usize,
    best: impl Fn(u8, u8) -> u8 + Copy,
) -> Vec<u8> {
    // Three beside each other, then three of those: few steps for many dots.
    let steps = |long: usize| {
        let far = far.min(long - 1);
        let mut reach = 0;

        std::iter::from_fn(move || {
            let by = (2 * reach + 1).min(far - reach);

            reach += by;
            (by > 0).then_some(by)
        })
    };
    let spread = |from: &[u8], into: &mut [u8], by: usize| {
        into.copy_from_slice(from);

        for (one, two) in into.iter_mut().zip(&from[by..]) {
            *one = best(*one, *two);
        }

        for (one, two) in into[by..].iter_mut().zip(from) {
            *one = best(*one, *two);
        }
    };
    let mut now = dots.to_vec();
    let mut next = vec![0; dots.len()];

    for by in steps(wide) {
        for (from, into) in now
            .chunks_exact(wide * 4)
            .zip(next.chunks_exact_mut(wide * 4))
        {
            spread(from, into, by * 4);
        }

        std::mem::swap(&mut now, &mut next);
    }

    for by in steps(high) {
        spread(&now, &mut next, by * wide * 4);
        std::mem::swap(&mut now, &mut next);
    }

    now
}

/// `from` and less is black, `to` and more is white.
fn curve(value: f32, from: f32, to: f32) -> u8 {
    (((value - from) / (to - from)).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[derive(Clone, Copy)]
enum Near {
    Brightest,
    Darkest,
    Middle,
}

/// How bright the bare paper is in each part of the page.
fn paper_light(page: &Picture, cell: usize, across: usize, down: usize) -> Vec<[f32; 3]> {
    smooth(cells_light(page, cell, across, down), across, down)
}

/// The cell itself and those beside it.
fn around(at: usize, across: usize, down: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (at % across, at / across);

    (y.saturating_sub(1)..=(y + 1).min(down - 1)).flat_map(move |y| {
        (x.saturating_sub(1)..=(x + 1).min(across - 1)).map(move |x| y * across + x)
    })
}

/// How bright the brighter dots of each part are.
fn cells_light(page: &Picture, cell: usize, across: usize, down: usize) -> Vec<[f32; 3]> {
    let mut light = Vec::with_capacity(across * down);

    for row in 0..down {
        for column in 0..across {
            let mut many = [[0_u32; 32]; 3];
            let mut all = 0;

            for y in (row * cell..((row + 1) * cell).min(page.high)).step_by(2) {
                for x in (column * cell..((column + 1) * cell).min(page.wide)).step_by(2) {
                    let at = (y * page.wide + x) * 4;

                    for (count, value) in many.iter_mut().zip(&page.dots[at..at + 3]) {
                        count[usize::from(*value >> 3)] += 1;
                    }

                    all += 1;
                }
            }

            // Brighter than most of it: not the writing, and not a single bright dot.
            light.push(many.map(|count| {
                let mut left = all / 8;

                for (at, n) in count.iter().enumerate().rev() {
                    if *n > left {
                        return at as f32 * 8.0 + 4.0;
                    }

                    left -= n;
                }

                255.0
            }));
        }
    }

    light
}

/// Each cell becomes that of those near it.
fn step(light: Vec<[f32; 3]>, across: usize, down: usize, what: Near) -> Vec<[f32; 3]> {
    (0..light.len())
        .map(|at| {
            std::array::from_fn(|color| {
                let near = around(at, across, down).map(|near| light[near][color]);

                match what {
                    Near::Brightest => near.fold(0.0, f32::max),
                    Near::Darkest => near.fold(255.0, f32::min),
                    Near::Middle => {
                        let (sum, many) =
                            near.fold((0.0, 0.0), |(sum, many), one| (sum + one, many + 1.0));

                        sum / many
                    }
                }
            })
        })
        .collect()
}

/// Without what is no light: writing, and dark pictures on the page. Paper around them says how bright it
/// would be there. What was made brighter only because something bright is near becomes dark again: the
/// edge of a shadow.
fn smooth(mut light: Vec<[f32; 3]>, across: usize, down: usize) -> Vec<[f32; 3]> {
    let steps = [Near::Brightest; 3]
        .into_iter()
        .chain([Near::Darkest; 3])
        .chain([Near::Middle]);

    for what in steps {
        light = step(light, across, down, what);
    }

    for value in light.iter_mut().flatten() {
        *value = value.max(48.0);
    }

    light
}

// endregion: --- Making it straight and clean

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// Is the point inside the shape, which goes clockwise?
    fn is_in(shape: &[Point; 4], point: Point) -> bool {
        (0..4).all(|at| cross(shape[at], shape[(at + 1) % 4], point) >= 0.0)
    }

    /// Paper with lines of writing on a table, darker to one side.
    fn photo(paper: [Point; 4], table: [u8; 3]) -> Picture {
        let (wide, high) = (600, 800);
        let mut dots = Vec::new();

        for y in 0..high {
            for x in 0..wide {
                let (x, y) = (x as f32, y as f32);
                let shade = 1.0 - 0.45 * x / wide as f32;
                let writing =
                    (y as usize / 9).is_multiple_of(4) && !(x as usize / 5).is_multiple_of(3);
                let noise = ((x as usize * 7 + y as usize * 13) % 9) as f32;
                let color = if !is_in(&paper, (x, y)) {
                    table.map(f32::from)
                } else if writing && is_in(&paper, (x - 40.0, y - 40.0)) {
                    [50.0; 3]
                } else {
                    [236.0, 232.0, 224.0]
                };

                dots.extend(color.map(|value| (value * shade + noise) as u8));
                dots.push(255);
            }
        }

        Picture::new(wide, high, dots).unwrap()
    }

    #[test]
    fn paper_is_found() {
        let paper = [(110.0, 90.0), (520.0, 130.0), (560.0, 700.0), (60.0, 660.0)];

        for table in [[70, 60, 50], [30, 60, 120], [120, 120, 118]] {
            let found = corners(&photo(paper, table));

            for (found, real) in found.iter().zip(paper) {
                let off = (found.0 * 600.0 - real.0).hypot(found.1 * 800.0 - real.1);

                assert!(
                    off < 7.0,
                    "{found:?} is {off} away from {real:?} on {table:?}"
                );
            }
        }
    }

    #[test]
    fn a_page_from_a_computer_is_whole() {
        let (wide, high) = (300, 400);
        let mut dots = vec![255; wide * high * 4];

        // Lines of text at its top.
        for y in (40..160).filter(|y| y % 20 < 8) {
            for x in (30..250).filter(|x| x % 7 < 4) {
                dots[(y * wide + x) * 4..][..3].fill(20);
            }
        }

        let whole = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let page = Picture::new(wide, high, dots.clone()).unwrap();

        assert_eq!(corners(&page), whole);

        // One that was scanned before, with some of the table left in two of its corners.
        for y in 0..12 {
            dots[y * wide * 4..][..80 * 4].fill(90);
            dots[((high - 1 - y) * wide + 220) * 4..][..60 * 4].fill(60);
        }

        let page = Picture::new(wide, high, dots).unwrap();

        assert_eq!(corners(&page), whole);
    }

    #[test]
    fn white_paper_on_a_white_table_is_found() {
        let paper = [
            (130.0, 120.0),
            (500.0, 100.0),
            (530.0, 690.0),
            (90.0, 680.0),
        ];
        let found = find(&photo(paper, [205, 203, 198])).unwrap();

        for (found, real) in found.iter().zip(paper) {
            let off = (found.0 * 600.0 - real.0).hypot(found.1 * 800.0 - real.1);

            assert!(off < 7.0, "{found:?} is {off} away from {real:?}");
        }
    }

    /// The phone itself often stands in the light.
    fn shaded(mut photo: Picture) -> Picture {
        for (at, dot) in photo.dots.chunks_mut(4).enumerate() {
            let (x, y) = ((at % photo.wide) as f32, (at / photo.wide) as f32);
            // It ends softly, at the right and at the top.
            let depth = ((330.0 - x) / 24.0).min((y - 260.0) / 24.0).clamp(0.0, 1.0);

            for value in &mut dot[..3] {
                *value = (f32::from(*value) * (1.0 - 0.45 * depth)) as u8;
            }
        }

        photo
    }

    #[test]
    fn a_shadow_is_not_the_edge_of_the_paper() {
        let paper = [(110.0, 90.0), (520.0, 130.0), (560.0, 700.0), (60.0, 660.0)];
        let photo = shaded(photo(paper, [70, 60, 50]));
        let found = find(&photo).unwrap();

        for (found, real) in found.iter().zip(paper) {
            let off = (found.0 * 600.0 - real.0).hypot(found.1 * 800.0 - real.1);

            assert!(off < 9.0, "{found:?} is {off} away from {real:?}");
        }
    }

    #[test]
    fn a_hard_shadow_is_not_the_edge_of_the_paper() {
        // -- Setup & Fixtures
        let paper = [(0.2, 0.1), (0.8, 0.12), (0.82, 0.9), (0.18, 0.88)];

        for (from, to) in [(0.0, 0.4), (0.0, 0.62), (0.55, 1.0)] {
            let mut photo = photo(paper.map(|(x, y)| (x * 600.0, y * 800.0)), [70, 48, 30]);
            let wide = photo.wide;

            for (at, dot) in photo.dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (at % wide) as f32 / wide as f32;

                if (from..to).contains(&x) {
                    for value in &mut dot[..3] {
                        *value /= 2;
                    }
                }
            }

            // -- Exec
            let found = find(&photo).expect("the paper");

            // -- Check
            for (one, two) in found.iter().zip(paper) {
                assert!(
                    (one.0 - two.0).hypot(one.1 - two.1) < 0.035,
                    "{from} to {to}: {found:?}"
                );
            }
        }
    }

    const PAGE: [Point; 4] = [(150.0, 80.0), (510.0, 90.0), (540.0, 700.0), (120.0, 720.0)];

    /// The page of a book: beyond its fold is the other page, and a shadow lies over both.
    fn book() -> Picture {
        const GAP: f32 = 16.0;

        let mut photo = photo(PAGE, [70, 48, 30]);
        let wide = photo.wide;

        for (at, dot) in photo.dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((at % wide) as f32, (at / wide) as f32);
            let fold = 150.0 - (y - 80.0) * 30.0 / 640.0;

            if x < fold - GAP && (70.0..725.0).contains(&y) {
                dot[..3].copy_from_slice(&[215, 210, 205]);
            }

            if x < 300.0 && y > 200.0 {
                for value in &mut dot[..3] {
                    *value = (f32::from(*value) * 0.3) as u8;
                }
            }
        }

        photo
    }

    #[test]
    fn a_page_ends_at_the_fold_and_not_at_the_shadow() {
        let found = find(&book()).expect("the page");

        for (one, two) in found.iter().zip(PAGE) {
            assert!(
                (one.0 - two.0 / 600.0).hypot(one.1 - two.1 / 800.0) < 0.04,
                "{found:?}"
            );
        }
    }

    #[test]
    fn it_is_brighter_around_writing_and_darker_around_paper() {
        // -- Setup & Fixtures
        // A page on a dark table, with lines of writing in a neat block.
        const SIZE: usize = 200;

        let page = [(30.0, 20.0), (170.0, 20.0), (170.0, 180.0), (30.0, 180.0)];
        let block = [(60.0, 40.0), (130.0, 40.0), (130.0, 160.0), (60.0, 160.0)];
        let gray: Vec<u8> = (0..SIZE * SIZE)
            .map(|at| {
                let (x, y) = (at % SIZE, at / SIZE);

                if !is_in(&page, (x as f32, y as f32)) {
                    70
                } else if is_in(&block, (x as f32, y as f32)) && y % 6 < 3 && x % 5 < 3 {
                    40
                } else {
                    245
                }
            })
            .collect();

        // -- Check
        assert!(is_brighter_outside(&gray, SIZE, SIZE, &block));
        assert!(!is_brighter_outside(&gray, SIZE, SIZE, &page));
    }

    /// A fold with no gap: the other page is only a little darker, and bends up.
    #[test]
    fn a_faint_fold_ends_the_page() {
        // -- Setup & Fixtures
        let mut photo = photo(PAGE, [70, 48, 30]);
        let wide = photo.wide;

        for (at, dot) in photo.dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((at % wide) as f32, (at / wide) as f32);
            let fold = 150.0 - (y - 80.0) * 30.0 / 640.0;

            let bend = (fold - x) * 0.35;

            if x < fold && (80.0 - bend..720.0 - bend).contains(&y) {
                // In the same light as this one.
                let light = 1.0 - 0.45 * x / wide as f32;

                dot[..3].copy_from_slice(&[222.0, 218.0, 212.0].map(|value| (value * light) as u8));
            }
        }

        // -- Exec
        let found = find(&photo).expect("the page");

        // -- Check
        for (one, two) in found.iter().zip(PAGE) {
            assert!(
                (one.0 - two.0 / 600.0).hypot(one.1 - two.1 / 800.0) < 0.04,
                "{found:?}"
            );
        }
    }

    #[test]
    fn a_shadow_is_seen_and_a_smooth_light_is_none() {
        let paper = [(110.0, 90.0), (520.0, 130.0), (560.0, 700.0), (60.0, 660.0)];
        let part = paper.map(|(x, y)| (x / 600.0, y / 800.0));
        let plain = Picture::new(
            600,
            800,
            (0..600 * 800)
                .flat_map(|at| [(200 + at % 600 / 40) as u8; 4])
                .collect(),
        )
        .unwrap();

        assert_eq!(shade(&plain, &part).unwrap().1, 0.0);

        let photo = shaded(plain);
        let (map, share) = shade(&photo, &part).unwrap();

        assert!((0.1..0.6).contains(&share), "{share}");

        // Laid over the other, all of the paper is white: in the shadow, beside it, and at its edge.
        for y in (150..640).step_by(7) {
            for x in 130..500 {
                let at = (y * 600 + x) * 4;
                let left = 255.0 - f32::from(map.dots[at]);
                let seen = f32::from(photo.dots[at]) * 255.0 / left;

                assert!(seen >= 250.0, "{x} {y}: {seen}");
            }
        }

        // It goes on beside the paper: a hand moves the picture under it until the next look.
        assert!(map.dots[(400 * 600 + 50) * 4] > 0);
    }

    #[test]
    fn a_shadow_becomes_white_too() {
        let paper = [(110.0, 90.0), (520.0, 130.0), (560.0, 700.0), (60.0, 660.0)];
        let mut page = shaded(photo(paper, [70, 60, 50]));

        clean(&mut page, Look::Clean);

        // The bare paper between the lines of writing.
        let bare: Vec<u8> = (0..page.wide * page.high)
            .filter(|at| {
                let (x, y) = (at % page.wide, at / page.wide);
                let is_in = [(-20.0, -20.0), (20.0, 20.0), (-20.0, 20.0), (20.0, -20.0)]
                    .iter()
                    .all(|by| is_in(&paper, (x as f32 + by.0, y as f32 + by.1)));

                is_in && (y / 9) % 4 == 2
            })
            .map(|at| page.dots[at * 4 + 1])
            .collect();
        let gray = bare.iter().filter(|value| **value < 225).count();

        assert!(gray * 100 < bare.len() * 3, "{gray} of {}", bare.len());
    }

    #[test]
    fn pale_writing_becomes_dark_and_a_gray_picture_stays() {
        // -- Setup & Fixtures
        let (wide, high) = (640, 640);
        let mut page = Picture {
            wide,
            high,
            dots: vec![250; wide * high * 4],
        };

        for y in 0..high {
            for x in 0..wide {
                // Lines of writing, dark on the left and pale on the right; below a gray picture.
                let value = if y >= 400 {
                    if (205..440).contains(&x) { 190 } else { 250 }
                } else if y % 20 < 2 && x % 12 < 4 {
                    if x < 320 { 40 } else { 228 }
                } else {
                    250
                };

                page.dots[(y * wide + x) * 4..][..3].fill(value);
            }
        }

        // -- Exec
        clean(&mut page, Look::Clean);

        // -- Check
        let at = |x: usize, y: usize| page.dots[(y * wide + x) * 4];

        assert!(at(98, 201) < 40, "{}", at(98, 201));
        assert!(at(578, 201) < 150, "{}", at(578, 201));
        assert!(at(578, 210) > 245, "{}", at(578, 210));
        assert!((207..438).all(|x| at(x, 520) > 140), "{}", at(210, 520));
    }

    #[test]
    fn the_table_at_the_edge_goes_and_words_there_stay() {
        let (wide, high) = (800, 1000);
        let mut page = Picture::new(wide, high, vec![235; wide * high * 4]).unwrap();

        for y in 0..high {
            for x in 0..wide {
                // A strip at the right, a round corner at the top left, and a word that touches the left edge.
                let is_table = x > 785 || x + y < 60;
                let is_word = (500..524).contains(&y) && x < 90 && x % 12 < 7;

                if is_table || is_word {
                    page.dots[(y * wide + x) * 4..][..3].fill(30);
                }
            }
        }

        clean(&mut page, Look::Clean);

        let at = |x: usize, y: usize| page.dots[(y * wide + x) * 4];

        assert!(at(795, 400) > 245, "the strip is {}", at(795, 400));
        assert!(at(5, 5) > 245, "the corner is {}", at(5, 5));
        assert!(at(3, 510) < 90, "the word is {}", at(3, 510));
        assert!(at(27, 510) < 90, "the word is {}", at(27, 510));
    }

    #[test]
    fn a_minus_does_not_get_lost_beside_letters() {
        let (wide, high) = (800, 1000);
        let mut page = Picture::new(wide, high, vec![200; wide * high * 4]).unwrap();
        let mut draw = |from: (usize, usize), size: (usize, usize), value: u8| {
            for y in from.1..from.1 + size.1 {
                for x in from.0..from.0 + size.0 {
                    let at = (y * wide + x) * 4;

                    page.dots[at..at + 3].fill(value);
                }
            }
        };

        // Dark letters, and between them a line that is hardly darker than the paper.
        for row in 0..12 {
            for x in [300, 308, 340, 348] {
                draw((x, 200 + row * 40), (4, 16), 90);
            }

            draw((320, 207 + row * 40), (12, 2), 180);
        }

        clean(&mut page, Look::Clean);

        let at = |x: usize, y: usize| page.dots[(y * wide + x) * 4];

        assert!(at(326, 407) < 200, "the minus is {}", at(326, 407));
        assert!(at(301, 407) < 60, "the letter is {}", at(301, 407));
        assert!(at(326, 398) > 250, "the paper is {}", at(326, 398));
        assert!(at(600, 800) > 250);
    }

    #[test]
    fn nothing_to_find_is_nearly_everything() {
        let gray = Picture::new(300, 300, [120, 120, 120, 255].repeat(300 * 300)).unwrap();
        let [first, _, third, _] = corners(&gray);

        assert_eq!(find(&gray), None);
        assert!((light(&gray) - 120.0).abs() < 1.0);
        assert!(first.0 <= 0.06 && first.1 <= 0.06, "{first:?}");
        assert!(third.0 >= 0.94 && third.1 >= 0.94, "{third:?}");
        assert_eq!(
            corners(&Picture::new(2, 2, vec![0; 16]).unwrap())[0],
            (0.05, 0.05)
        );
    }

    #[test]
    fn pages_become_straight_and_white() {
        let paper = [(110.0, 90.0), (520.0, 130.0), (560.0, 700.0), (60.0, 660.0)];
        let photo = photo(paper, [70, 60, 50]);
        let part = paper.map(|(x, y)| (x / 600.0, y / 800.0));
        let mut page = straighten(&photo, part, 400);

        assert_eq!(page.wide.max(page.high), 400);
        clean(&mut page, Look::Ink);

        // The margin has no writing: it is white from the bright side to the dark one.
        let row = &page.dots[page.wide * 6 * 4..page.wide * 7 * 4];
        let white = row.chunks(4).filter(|dot| dot[0] > 240).count();

        assert!(white * 100 > page.wide * 95, "{white} of {}", page.wide);

        let black = page.dots.chunks(4).filter(|dot| dot[0] < 60).count();

        assert!(black * 20 > page.wide * page.high, "the writing is there");
    }

    #[test]
    fn a_whole_photo_stays() {
        let dots: Vec<u8> = (0..20 * 10 * 4).map(|at| (at % 251) as u8 | 1).collect();
        let photo = Picture::new(20, 10, dots).unwrap();
        let whole = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let same = straighten(&photo, whole, 1000);

        assert_eq!((same.wide, same.high), (20, 10));
        assert!(
            same.dots
                .chunks(4)
                .zip(photo.dots.chunks(4))
                .all(|(a, b)| a[..3] == b[..3])
        );
    }

    #[test]
    fn corners_the_other_way_turn_the_page() {
        let page =
            Picture::new(200, 360, (0..288_000).map(|at| (at / 1600) as u8).collect()).unwrap();
        let mut corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

        corners.rotate_right(1);

        let once = straighten(&page, corners, 360);

        assert_eq!((once.wide, once.high), (360, 200));
        // What was at the bottom left is at the top left.
        assert!(once.dots[0].abs_diff(page.dots[359 * 800]) < 2);
        assert!(once.dots[359 * 4] < 2);
    }
}

// endregion: --- Tests
