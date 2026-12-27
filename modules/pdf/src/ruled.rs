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
    fn writing_alone_has_no_lines() {
        let mut found = page(800, 1000, letters);
        let before = found.clone();

        assert_eq!(lift(&mut found), Vec::<[f32; 4]>::new());
        assert_eq!(found, before);
        assert_eq!(for_reading(before.clone(), 2600).0, before);
    }
}

// endregion: --- Tests
