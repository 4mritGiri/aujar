//! The lines of a table on a page. What reads the words takes them for letters, and loses numbers beside
//! them: they are taken away before, and kept as where the cells end.

use crate::{Picture, tables};

/// Darker than this belongs to a line.
const DARK: u8 = 175;
/// Thinner than such a part of the longer side: a line.
const THIN: f32 = 0.0045;
/// Where writing or another line crosses, a line is lost for so much of the longer side.
const LOST: f32 = 0.008;
/// So much of a line is seen. Writing that stands in a row by chance has more gaps.
const SEEN: f32 = 0.8;
/// How far a line may lean, as a part of its length.
const LEANS: f32 = 0.04;

/// The letters of a page are about such a part of its longer side.
const LETTER: f32 = 90.0;

/// Not more than this is made of a small picture.
const LARGER: f32 = 1.7;

/// The fold of a book is so near to the edge of the page, as a part of how wide that is.
const FOLD: f32 = 0.06;

/// A line as it is followed from one row of dots to the next.
struct Track {
    /// Row, first dot and the one after the last.
    hits: Vec<(usize, usize, usize)>,
}

/// Dots that are lighter or darker, turned over when the lines are looked for from side to side.
struct Gray {
    wide: usize,
    high: usize,
    dots: Vec<u8>,
}

impl Gray {
    fn of(page: &Picture, is_turned: bool) -> Self {
        let at = |index: usize| page.dots[index * 4 + 1];
        let (wide, high) = (page.wide, page.high);

        if is_turned {
            Self {
                wide: high,
                high: wide,
                dots: (0..wide)
                    .flat_map(|x| (0..high).map(move |y| at(y * wide + x)))
                    .collect(),
            }
        } else {
            Self {
                wide,
                high,
                dots: (0..wide * high).map(at).collect(),
            }
        }
    }

    /// Lines that go down, at least `least` long.
    fn lines(&self, least: usize) -> Vec<Track> {
        let longer = self.wide.max(self.high) as f32;
        let thin = (longer * THIN).round().max(3.0) as usize;
        let lost = (longer * LOST).round().max(4.0) as usize;
        let mut open: Vec<Track> = Vec::new();
        let mut out = Vec::new();

        for (y, row) in self.dots.chunks_exact(self.wide).enumerate() {
            let mut x = 0;
            // The tracks are in order from the left, as are the runs.
            let mut first = 0;
            let mut fresh = Vec::new();

            while x < self.wide {
                if row[x] >= DARK {
                    x += 1;
                    continue;
                }

                let from = x;

                while x < self.wide && row[x] < DARK {
                    x += 1;
                }

                if x - from > thin {
                    continue;
                }

                while open.get(first).is_some_and(|track| track.last().2 < from) {
                    first += 1;
                }

                let near = open[first..]
                    .iter_mut()
                    .take_while(|track| track.last().1 <= x)
                    .filter(|track| track.last().0 < y)
                    .max_by_key(|track| track.hits.len());

                match near {
                    Some(track) => track.hits.push((y, from, x)),
                    None => fresh.push(Track {
                        hits: vec![(y, from, x)],
                    }),
                }
            }

            let mut index = 0;

            while index < open.len() {
                if y - open[index].last().0 > lost {
                    out.extend(Some(open.remove(index)).filter(|track| track.is_line(least)));
                } else {
                    index += 1;
                }
            }

            open.extend(fresh);
            open.sort_unstable_by_key(|track| track.last().1);
        }

        out.extend(open.into_iter().filter(|track| track.is_line(least)));
        out
    }
}

impl Track {
    fn last(&self) -> (usize, usize, usize) {
        self.hits.last().copied().unwrap_or_default()
    }

    fn is_line(&self, least: usize) -> bool {
        let (Some(first), last) = (self.hits.first(), self.last()) else {
            return false;
        };
        let long = last.0 - first.0 + 1;

        long >= least
            && self.hits.len() as f32 >= SEEN * long as f32
            && first.1.abs_diff(last.1) as f32 <= LEANS * long as f32 + 4.0
    }

    /// Each row of it with where it is there, also where something crosses it.
    fn rows(&self) -> impl Iterator<Item = (usize, usize, usize)> {
        self.hits
            .iter()
            .zip(self.hits.iter().skip(1).chain(self.hits.last()))
            .flat_map(|(&(y, from, to), &(next, next_from, next_to))| {
                std::iter::once((y, from.saturating_sub(2), to + 2)).chain(
                    (y + 1..next).map(move |row| (row, from.min(next_from), to.max(next_to))),
                )
            })
    }
}

/// The fold of a book is a dark line beside the page: it goes when it is near the edge and long, and no line of
/// a table or a frame comes to it.
pub(crate) fn lift_fold(page: &mut Picture) {
    let (wide, high) = (page.wide as f32, page.high as f32);
    let near = FOLD * wide;
    let is_beside = |track: &Track| {
        track
            .hits
            .iter()
            .all(|&(_, from, to)| (to as f32) < near || from as f32 > wide - near)
    };
    let folds: Vec<Track> = Gray::of(page, false)
        .lines((0.4 * high) as usize)
        .into_iter()
        .filter(is_beside)
        .collect();

    if folds.is_empty() {
        return;
    }

    // Where it begins, where it ends, and how high it is.
    let across: Vec<(f32, f32, f32)> = Gray::of(page, true)
        .lines(page.wide / 8)
        .iter()
        .filter_map(|track| {
            let (first, last) = (track.hits.first()?, track.last());

            Some((first.0 as f32, last.0 as f32, first.1 as f32))
        })
        .collect();

    for fold in folds {
        let is_frame = across.iter().any(|&(left, right, down)| {
            fold.hits.iter().any(|&(y, from, to)| {
                (y as f32 - down).abs() < 0.03 * high
                    && from as f32 - 0.02 * wide < right
                    && left < to as f32 + 0.02 * wide
            })
        });

        if !is_frame {
            for (y, from, to) in fold.rows() {
                let row = &mut page.dots[y * page.wide * 4..][..page.wide * 4];

                for dot in row[from.saturating_sub(2) * 4..((to + 2) * 4).min(page.wide * 4)]
                    .as_chunks_mut::<4>()
                    .0
                {
                    dot[..3].fill(255);
                }
            }
        }
    }
}

/// Places along a line where it is measured how far it is bent.
const PLACES: usize = 48;

/// Table lines that go from side to side show how the page is bent: near the fold of a book, writing goes up or
/// down with them. All of it is moved until they are straight. Without such lines nothing is changed.
pub(crate) fn straighten(page: &mut Picture) {
    let (wide, high) = (page.wide, page.high);
    let mut bends: Vec<Bend> = Gray::of(page, true)
        .lines(wide / 2)
        .iter()
        .filter_map(|track| Bend::of(track, wide))
        .filter(|bend| bend.most() < MOST_BENT * high as f32)
        .collect();

    bends.sort_unstable_by(|one, two| one.middle.total_cmp(&two.middle));

    // The bottom of a picture is no such line: those beside each other are bent alike.
    let is_alike = |one: &Bend, two: &Bend| {
        one.by
            .iter()
            .zip(&two.by)
            .all(|(one, two)| (one - two).abs() < ALIKE * high as f32)
    };
    let kept: Vec<bool> = (0..bends.len())
        .map(|at| {
            at.checked_sub(1)
                .into_iter()
                .chain([at + 1])
                .filter_map(|beside| bends.get(beside))
                .any(|beside| is_alike(&bends[at], beside))
        })
        .collect();
    let mut kept = kept.into_iter();

    bends.retain(|_| kept.next().unwrap_or_default());

    // A line that was followed into a letter: the middle one of three knows better.
    let steady: Vec<[f32; PLACES]> = bends
        .windows(3)
        .map(|three| {
            std::array::from_fn(|at| {
                let [one, two, three] = [three[0].by[at], three[1].by[at], three[2].by[at]];

                one.min(two).max(one.max(two).min(three))
            })
        })
        .collect();

    for (bend, by) in bends.iter_mut().skip(1).zip(steady) {
        bend.by = by;
    }

    let most = bends.iter().map(Bend::most).fold(0.0, f32::max);
    let (Some(first), Some(last)) = (bends.first(), bends.last()) else {
        return;
    };

    if bends.len() < 3 || most < LEAST_BENT * high as f32 {
        return;
    }

    let fades = FADES * high as f32;
    // How far the line of each row of dots is bent at every place.
    let bend_at = |y: f32| -> [f32; PLACES] {
        let after = bends.partition_point(|bend| bend.middle <= y);

        match (after.checked_sub(1).map(|at| &bends[at]), bends.get(after)) {
            (Some(one), Some(two)) => {
                let part = (y - one.middle) / (two.middle - one.middle).max(1.0);

                std::array::from_fn(|at| one.by[at].mul_add(1.0 - part, two.by[at] * part))
            }
            // Far from the table nobody knows.
            (None, _) => {
                let part = (1.0 - (first.middle - y) / fades).max(0.0);

                first.by.map(|by| by * part)
            }
            (_, None) => {
                let part = (1.0 - (y - last.middle) / fades).max(0.0);

                last.by.map(|by| by * part)
            }
        }
    };
    let mut dots = page.dots.clone();

    for (y, row) in dots.chunks_exact_mut(wide * 4).enumerate() {
        let bend = bend_at(y as f32);

        for (x, dot) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let place = ((x as f32 + 0.5) / wide as f32 * PLACES as f32 - 0.5)
                .clamp(0.0, (PLACES - 1) as f32);
            let (one, part) = (place as usize, place.fract());
            let by = bend[one].mul_add(1.0 - part, bend[(one + 1).min(PLACES - 1)] * part);
            let from = (y as f32 + by).clamp(0.0, (high - 1) as f32);
            let (above, part) = (from as usize, from.fract());
            let above_dot = (above * wide + x) * 4;
            let under_dot = ((above + 1).min(high - 1) * wide + x) * 4;

            for (color, value) in dot[..3].iter_mut().enumerate() {
                let above = f32::from(page.dots[above_dot + color]);
                let under = f32::from(page.dots[under_dot + color]);

                *value = above.mul_add(1.0 - part, under * part).round() as u8;
            }
        }
    }

    page.dots = dots;
}

/// Bent less than such a part of the height a page is straight, and more it is something else.
const LEAST_BENT: f32 = 0.003;
const MOST_BENT: f32 = 0.05;
/// Lines beside each other differ less than that.
const ALIKE: f32 = 0.012;
/// So far above and below a table it still counts.
const FADES: f32 = 0.2;

/// How far a line is from where it would be if it were straight.
struct Bend {
    /// How high it is then.
    middle: f32,
    by: [f32; PLACES],
}

impl Bend {
    /// Of a line of the turned picture: its rows are the places from side to side.
    fn of(track: &Track, wide: usize) -> Option<Self> {
        let mut sums = [(0.0, 0.0); PLACES];

        for &(x, from, to) in &track.hits {
            let sum = &mut sums[(x * PLACES / wide).min(PLACES - 1)];

            sum.0 += (from + to - 1) as f32 / 2.0;
            sum.1 += 1.0;
        }

        let seen: Vec<(usize, f32)> = sums
            .iter()
            .enumerate()
            .filter(|(_, sum)| sum.1 > 0.0)
            .map(|(at, sum)| (at, sum.0 / sum.1))
            .collect();
        let middle = seen.iter().map(|(_, y)| y).sum::<f32>() / seen.len().max(1) as f32;
        let (first, last) = (seen.first()?, seen.last()?);
        // Where it is not seen it goes on as beside.
        let by = std::array::from_fn(|at| {
            let after = seen.partition_point(|(place, _)| *place < at);
            let two = seen.get(after).unwrap_or(last);
            let one = after.checked_sub(1).map_or(first, |before| &seen[before]);
            let part = if two.0 > one.0 {
                (at - one.0) as f32 / (two.0 - one.0) as f32
            } else {
                0.0
            };

            one.1.mul_add(1.0 - part, two.1 * part) - middle
        });

        Some(Self { middle, by })
    }

    fn most(&self) -> f32 {
        self.by.iter().fold(0.0, |most, by| most.max(by.abs()))
    }
}

/// Top and bottom of each table with lines.
pub fn tables(page: &Picture, lines: &[[f32; 4]]) -> Vec<f32> {
    let longer = page.wide.max(page.high) as f32;

    tables::frames(lines, longer / LETTER)
        .iter()
        .flat_map(|at| [at[1], at[3]])
        .collect()
}

/// The page as it is read best: without lines, and one with a table larger, so that the longer side has `least`
/// dots, as the numbers there are small. With the places of the lines on it.
pub fn for_reading(mut page: Picture, least: usize) -> (Picture, Vec<[f32; 4]>) {
    let mut lines = lift(&mut page);
    let longer = page.wide.max(page.high) as f32;
    let by = (least as f32 / longer).min(LARGER);

    if by > 1.1 && !tables::frames(&lines, longer / LETTER).is_empty() {
        page = page.enlarged(by);

        for side in lines.iter_mut().flatten() {
            *side *= by;
        }
    }

    (page, lines)
}

/// Take the lines away. What is left are their places: left, top, right and bottom, first those that go down.
pub fn lift(page: &mut Picture) -> Vec<[f32; 4]> {
    let (wide, high) = (page.wide, page.high);
    let longer = wide.max(high);
    let mut out = Vec::new();
    let found: Vec<(bool, Vec<Track>)> = [false, true]
        .into_iter()
        // A letter is not as high as that, and a word seldom as wide.
        .map(|is_turned| {
            let least = if is_turned { longer / 14 } else { longer / 25 };

            (is_turned, Gray::of(page, is_turned).lines(least))
        })
        .collect();

    for (is_turned, tracks) in found {
        for track in tracks {
            let mut at = [usize::MAX, usize::MAX, 0, 0];

            for (row, from, to) in track.rows() {
                for beside in from..to.min(if is_turned { high } else { wide }) {
                    let (x, y) = if is_turned {
                        (row, beside)
                    } else {
                        (beside, row)
                    };
                    let dot = (y * wide + x) * 4;

                    page.dots[dot..dot + 3].fill(255);
                    at = [at[0].min(x), at[1].min(y), at[2].max(x), at[3].max(y)];
                }
            }

            out.push(at.map(|side| side as f32));
        }
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// White paper, and dark where `is_dark` says so.
    fn page(wide: usize, high: usize, is_dark: impl Fn(usize, usize) -> bool) -> Picture {
        let dots = (0..wide * high)
            .flat_map(|at| {
                let dot = if is_dark(at % wide, at / wide) {
                    20
                } else {
                    255
                };

                [dot, dot, dot, 255]
            })
            .collect();

        Picture::new(wide, high, dots).unwrap()
    }

    fn is_dark(page: &Picture, x: usize, y: usize) -> bool {
        page.dots[(y * page.wide + x) * 4] < 128
    }

    /// Letters: strokes of 20 dots, high and wide, on lines of writing.
    fn letters(x: usize, y: usize) -> bool {
        y % 40 >= 20
            && ((100..385).contains(&x) || (432..700).contains(&x))
            && (x % 14 < 3 || y % 40 < 23 && x % 14 < 11)
    }

    #[test]
    fn lines_go_and_letters_stay() {
        // They lean a little, as on a photo.
        let down =
            |x: usize, y: usize| [60, 400, 740].iter().any(|&at| x.abs_diff(at + y / 50) < 2);
        let across = |x: usize, y: usize| {
            (60..750).contains(&x)
                && [50, 290, 890]
                    .iter()
                    .any(|&at| y.abs_diff(at + x / 100) < 2)
        };
        let mut found = page(800, 1000, |x, y| {
            letters(x, y) || (50..895).contains(&y) && down(x, y) || across(x, y)
        });
        let lines = lift(&mut found);

        assert_eq!(lines.len(), 6, "{lines:?}");
        assert_eq!(
            lines
                .iter()
                .filter(|line| line[3] - line[1] > 500.0)
                .count(),
            3
        );
        assert!(
            !is_dark(&found, 60, 60) && !is_dark(&found, 76, 850) && !is_dark(&found, 412, 610)
        );
        // A letter that is not beside one of them.
        assert!((421..440).all(|y| is_dark(&found, 141, y)));
    }

    #[test]
    fn the_fold_of_a_book_goes_and_a_frame_stays() {
        let fold = |x: usize, y: usize| (100..990).contains(&y) && x.abs_diff(18 + y / 100) < 2;
        let mut book = page(800, 1000, |x, y| letters(x, y) || fold(x, y));

        lift_fold(&mut book);
        assert!((0..1000).all(|y| !is_dark(&book, 18 + y / 100, y)));
        assert!(is_dark(&book, 141, 430));

        // With a line at its top.
        let mut framed = page(800, 1000, |x, y| {
            letters(x, y) || fold(x, y) || (17..780).contains(&x) && y.abs_diff(100) < 2
        });
        let before = framed.clone();

        lift_fold(&mut framed);
        assert_eq!(framed, before);
    }

    #[test]
    fn a_page_that_is_bent_becomes_straight() {
        // It goes down to the fold at the left.
        let bent = |x: usize| {
            let far = 300_usize.saturating_sub(x);

            far * far / 5_000
        };
        let mut book = page(800, 1000, |x, y| {
            let y = y.saturating_sub(bent(x));

            (30..780).contains(&x) && (200..700).contains(&y) && y % 100 < 3
                || (40..120).contains(&x) && (450..470).contains(&y)
        });

        straighten(&mut book);

        // Each line is at one height, and so is the writing between them.
        let first = |book: &Picture, x: usize, from: usize| {
            (from..from + 90).find(|&y| is_dark(book, x, y)).unwrap()
        };

        for from in [280, 380, 580] {
            let heights: Vec<usize> = (35..775).map(|x| first(&book, x, from)).collect();

            assert!(
                heights.iter().max().unwrap() - heights.iter().min().unwrap() < 3,
                "{from}"
            );
        }

        assert!(first(&book, 45, 425).abs_diff(first(&book, 115, 425)) < 3);

        // One without a table stays.
        let mut plain = page(800, 1000, letters);
        let before = plain.clone();

        straighten(&mut plain);
        assert_eq!(plain, before);
    }

    #[test]
    fn writing_alone_has_no_lines() {
        let mut found = page(800, 1000, letters);
        let before = found.clone();

        assert_eq!(lift(&mut found), Vec::<[f32; 4]>::new());
        assert_eq!(found, before);
        assert_eq!(for_reading(before.clone(), 2600).0, before);
    }
}

// endregion: --- Tests
