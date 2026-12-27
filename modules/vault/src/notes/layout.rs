//! How the blocks of a page stand beside each other: pictures in a grid, words beside a picture,
//! and columns as in a newspaper. Markdown knows none of it, so each block says for itself where
//! it belongs (see [`super::shape`]), and what is next to each other is put together here.

use super::{
    blocks::{Block, Kind},
    shape::{Place, Shape},
};
use std::ops::Range;

/// The most pictures in a row, and the most columns.
pub const MOST_IN_ROW: u8 = 4;
pub const MOST_COLUMNS: u8 = 3;
/// How much of the page a picture with words beside it takes, in percent, without a width of its own.
pub const BESIDE_SHARE: u8 = 45;
/// The same for one over or under the words.
pub const LOOSE_SHARE: u8 = 40;
/// How many blocks may stand beside a picture. Those that begin below it have the whole page.
const MOST_BESIDE: usize = 16;

/// Blocks that are laid out together, by their places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    One(usize),
    /// Pictures of the same size, so many in a row.
    Grid(u8, Vec<usize>),
    /// They fill so many columns, one after the other.
    Columns(u8, Vec<usize>),
    /// A picture, and the blocks that go beside it.
    Beside(usize, Vec<usize>),
}

pub fn is_picture(kind: &Kind) -> bool {
    matches!(kind, Kind::File { picture: true, .. })
}

/// Put the blocks together that belong so. `blocks` are those seen, each with its place.
/// `narrow` is for a page with no room beside each other: only grids are left then.
pub fn parts<'a>(
    blocks: impl IntoIterator<Item = (usize, &'a Kind, &'a Shape)>,
    narrow: bool,
) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    // Pictures over or under the words are not among them, and part nothing.
    let mut loose: Vec<Part> = Vec::new();

    for (at, kind, shape) in blocks {
        let picture = is_picture(kind);

        if picture && !narrow && shape.place.is_loose() {
            loose.push(Part::One(at));
            continue;
        }

        let columns = if narrow { 0 } else { shape.columns };

        match parts.last_mut() {
            Some(Part::Columns(count, all)) if columns == *count => {
                all.push(at);
                continue;
            }
            Some(Part::Grid(count, all))
                if columns == 0 && picture && shape.in_row == *count && shape.place.is_line() =>
            {
                all.push(at);
                continue;
            }
            Some(Part::Beside(_, all))
                if columns == 0 && kind.has_text() && all.len() < MOST_BESIDE =>
            {
                all.push(at);
                continue;
            }
            _ => {}
        }

        parts.append(&mut loose);
        parts.push(if columns > 1 {
            Part::Columns(columns, vec![at])
        } else if picture && shape.in_row > 1 && shape.place.is_line() {
            Part::Grid(shape.in_row, vec![at])
        } else if picture && !narrow && !shape.place.is_line() {
            Part::Beside(at, Vec::new())
        } else {
            Part::One(at)
        });
    }

    parts.append(&mut loose);

    // One alone is as any other.
    for part in &mut parts {
        match part {
            Part::Grid(_, all) if all.len() == 1 => *part = Part::One(all[0]),
            Part::Beside(at, all) if all.is_empty() => *part = Part::One(*at),
            _ => {}
        }
    }

    parts
}

/// Where each of `count` columns ends, so that the highest is as low as it can be. The order
/// stays: down the first column, then the next.
pub fn balance(heights: &[f32], count: usize) -> Vec<usize> {
    let ends = |limit: f32| {
        let mut ends = Vec::with_capacity(count);
        let mut high = 0.;

        for (at, height) in heights.iter().enumerate() {
            if high > 0. && high + height > limit {
                ends.push(at);
                high = 0.;
            }

            high += height;
        }

        ends.push(heights.len());
        ends
    };
    let mut low = heights.iter().copied().fold(0., f32::max);
    let mut high = heights.iter().sum::<f32>().max(low);

    // Half a pixel is near enough.
    while high - low > 0.5 {
        let middle = f32::midpoint(low, high);

        if ends(middle).len() <= count {
            high = middle;
        } else {
            low = middle;
        }
    }

    let mut ends = ends(high);

    ends.resize(count.max(ends.len()), heights.len());
    ends
}

/// The pictures next to the one at `at`, and itself.
pub fn neighbours<'a>(kinds: impl IntoIterator<Item = &'a Kind>, at: usize) -> Range<usize> {
    let mut start = 0;
    let mut end = 0;

    for (place, kind) in kinds.into_iter().enumerate() {
        if is_picture(kind) {
            end = place + 1;
        } else if place > at {
            break;
        } else {
            start = place + 1;
            end = start;
        }
    }

    start..end
}

/// Put so many of these pictures in a row; 0 or 1 for one under the other.
pub fn set_row(block: (&Kind, &mut Shape), count: u8) {
    let (kind, shape) = block;

    if is_picture(kind) {
        shape.in_row = if count > 1 { count.min(MOST_IN_ROW) } else { 0 };
        shape.place = Place::Line;
        shape.columns = 0;
        shape.share = 0;
    }
}

/// How pictures that were pasted together are shown: two or four two by two, else three in a row.
pub(super) fn gather(pictures: &mut [Block]) {
    let count = match pictures.len() {
        0 | 1 => return,
        2 | 4 => 2,
        _ => 3,
    };

    for picture in pictures {
        set_row((&picture.kind, &mut picture.shape), count);
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// `p` a picture, `t` words, `h` a heading; then how it stands.
    fn all(words: &str) -> Vec<(Kind, Shape)> {
        words
            .split(' ')
            .map(|word| {
                let (kind, how) = word.split_at(1);
                let kind = match kind {
                    "p" => Kind::File {
                        picture: true,
                        path: "files/a.png".to_owned(),
                    },
                    "h" => Kind::Heading(2),
                    "r" => Kind::Rule,
                    _ => Kind::Text,
                };
                let mut shape = Shape::default();

                match how {
                    "<" => shape.place = Place::Left,
                    ">" => shape.place = Place::Right,
                    "^" => shape.place = Place::Front,
                    "|" => shape.columns = 2,
                    "" => {}
                    count => shape.in_row = count.parse().unwrap(),
                }

                (kind, shape)
            })
            .collect()
    }

    fn laid(words: &str, narrow: bool) -> Vec<Part> {
        parts(
            all(words)
                .iter()
                .enumerate()
                .map(|(at, (kind, shape))| (at, kind, shape)),
            narrow,
        )
    }

    #[test]
    fn what_belongs_together_is_put_together() {
        assert_eq!(
            laid("t p3 p3 p3 p2 p2 t", false),
            [
                Part::One(0),
                Part::Grid(3, vec![1, 2, 3]),
                Part::Grid(2, vec![4, 5]),
                Part::One(6)
            ]
        );
        assert_eq!(
            laid("p< h t r t", false),
            [Part::Beside(0, vec![1, 2]), Part::One(3), Part::One(4)]
        );
        assert_eq!(
            laid("h h| t| p| t", false),
            [Part::One(0), Part::Columns(2, vec![1, 2, 3]), Part::One(4)]
        );
        // Alone, there is nothing to stand beside.
        assert_eq!(laid("p3 t p>", false).len(), 3);
        assert!(matches!(laid("p3 t p>", false)[2], Part::One(2)));
    }

    #[test]
    fn a_picture_over_the_words_parts_nothing() {
        assert_eq!(
            laid("t| p^ t|", false),
            [Part::Columns(2, vec![0, 2]), Part::One(1)]
        );
    }

    #[test]
    fn a_narrow_page_has_only_grids() {
        assert_eq!(
            laid("p2 p2 p< t t| t| p^", true),
            [
                Part::Grid(2, vec![0, 1]),
                Part::One(2),
                Part::One(3),
                Part::One(4),
                Part::One(5),
                Part::One(6)
            ]
        );
    }

    #[test]
    fn columns_are_about_as_high() {
        assert_eq!(balance(&[10., 10., 10., 10.], 2), [2, 4]);
        assert_eq!(balance(&[90., 10., 10., 10.], 2), [1, 4]);
        assert_eq!(balance(&[10., 10., 10., 90.], 3), [3, 4, 4]);
        assert_eq!(balance(&[10.], 3), [1, 1, 1]);
        assert_eq!(balance(&[], 2), [0, 0]);
        assert_eq!(balance(&[5., 5., 5., 5., 5., 5.], 3), [2, 4, 6]);
    }

    #[test]
    fn pictures_next_to_each_other_are_found() {
        let found = |words: &str, at: usize| {
            let all = all(words);

            neighbours(all.iter().map(|(kind, _)| kind), at)
        };

        assert_eq!(found("t p p t p", 1), 1..3);
        assert_eq!(found("t p p t p", 2), 1..3);
        assert_eq!(found("t p p t p", 4), 4..5);
        assert_eq!(found("p p", 0), 0..2);
    }
}

// endregion: --- Tests
