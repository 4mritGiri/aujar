//! What was not read in a table, or badly: it is put on a small sheet of its own and read once more.
//! Numbers alone between two lines are often passed over the first time.

use crate::Picture;
use crate::tables;
use crate::words::{Word, clear, median, size_of};
use serde::{Deserialize, Serialize};

const DARK: u8 = 140;
/// A word in a table that is less sure is read again.
const DOUBT: f32 = 0.6;
/// What was not there before is taken when it is as sure as that.
const SURE: f32 = 0.5;
/// Not more at once: a drawing in a frame has many places without words.
const MOST: usize = 240;
/// How large the letters on the sheet are, where they are smaller on the page.
const LETTERS: f32 = 32.0;

/// Where something of the page is on the sheet: its left and top there, and its place on the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    on: [f32; 2],
    at: [f32; 4],
    /// The sheet is larger than the page by so much.
    by: f32,
}

/// White paper around each. Alone under each other, some of them are passed over again.
const EDGE: usize = 28;

/// The sheet with all such places under each other. `None` when there are none.
pub fn sheet(page: &Picture, words: &[Word], lines: &[[f32; 4]]) -> Option<(Picture, Vec<Place>)> {
    let words = clear(words);
    let body = median(words.iter().filter_map(size_of).collect())?;
    let places: Vec<[f32; 4]> = tables::frames(lines, body)
        .iter()
        .flat_map(|frame| places(page, &words, frame, body))
        .collect();

    if places.is_empty() || places.len() > MOST {
        return None;
    }

    let widest = places
        .iter()
        .map(|at| (at[2] - at[0]) as usize)
        .max()
        .unwrap_or_default();
    let wide = (widest + 2 * EDGE).max(page.wide * 3 / 4);
    let by = (LETTERS / body).clamp(1.0, 2.0);
    let (mut left, mut top, mut lowest) = (EDGE, EDGE, 0);
    let mut list = Vec::new();

    for at in places {
        let (across, down) = ((at[2] - at[0]) as usize, (at[3] - at[1]) as usize);

        if left + across + EDGE > wide {
            left = EDGE;
            top += lowest + EDGE;
            lowest = 0;
        }

        list.push(Place {
            on: [left as f32, top as f32],
            at,
            by,
        });
        left += across + 2 * EDGE;
        lowest = lowest.max(down);
    }

    let high = top + lowest + EDGE;
    let mut out = Picture::new(wide, high, vec![255; wide * high * 4])?;

    for Place { on, at, .. } in &list {
        let [left, top, right, bottom] = at.map(|side| side as usize);
        let [x, down] = on.map(|side| side as usize);

        for (index, y) in (top..bottom).enumerate() {
            let from = (y * page.wide + left) * 4;
            let to = ((down + index) * wide + x) * 4;
            let long = (right - left) * 4;

            out.dots[to..to + long].copy_from_slice(&page.dots[from..from + long]);
        }
    }

    Some((out.enlarged(by), list))
}

/// Dark dots in a frame that are in no word, those of one word together.
fn places(page: &Picture, words: &[Word], frame: &[f32; 4], body: f32) -> Vec<[f32; 4]> {
    let left = frame[0].max(0.0) as usize;
    let top = frame[1].max(0.0) as usize;
    let right = (frame[2] as usize).min(page.wide);
    let bottom = (frame[3] as usize).min(page.high);

    if left >= right || top >= bottom {
        return Vec::new();
    }

    let (wide, high) = (right - left, bottom - top);
    let mut dark: Vec<bool> = (0..wide * high)
        .map(|at| page.dots[((top + at / wide) * page.wide + left + at % wide) * 4 + 1] < DARK)
        .collect();

    for word in words.iter().filter(|word| word.sure >= DOUBT) {
        let [from, above, to, under] = word.at;
        let sides = |low: f32, high: f32, start: usize, most: usize| {
            let low = (low.max(0.0) as usize).saturating_sub(start + 1).min(most);

            low..((high.max(0.0) as usize + 2).saturating_sub(start)).clamp(low, most)
        };
        // Some places are higher than the word, and would hide the next one.
        let more = ((under - above) - body).max(0.0) / 2.0;

        for y in sides(above + more, under - more, top, high) {
            dark[y * wide..][sides(from, to, left, wide)].fill(false);
        }
    }

    let across = (0.45 * body) as usize;
    let mut out: Vec<[usize; 4]> = Vec::new();

    // Runs of dots with small gaps, joined with those right above them.
    for y in 0..high {
        let row = &dark[y * wide..][..wide];
        let mut x = 0;

        while x < wide {
            if !row[x] {
                x += 1;
                continue;
            }

            let from = x;
            let mut last = x;

            while x < wide && x - last <= across {
                if row[x] {
                    last = x;
                }

                x += 1;
            }

            let mut run = [from, y, last + 1, y + 1];

            // It may join two of them.
            out.retain(|at| {
                let touches =
                    at[3] + 2 >= y && at[0] <= run[2] + across && run[0] <= at[2] + across;

                if touches {
                    run = [
                        at[0].min(run[0]),
                        at[1].min(run[1]),
                        at[2].max(run[2]),
                        at[3].max(run[3]),
                    ];
                }

                !touches
            });
            out.push(run);
        }
    }

    out.into_iter()
        .filter(|at| {
            let (across, down) = ((at[2] - at[0]) as f32, (at[3] - at[1]) as f32);

            across > 0.35 * body && (0.45 * body..2.2 * body).contains(&down)
        })
        .map(|at| {
            [
                (at[0] + left).saturating_sub(3) as f32,
                (at[1] + top).saturating_sub(3) as f32,
                (at[2] + left + 3).min(page.wide) as f32,
                (at[3] + top + 3).min(page.high) as f32,
            ]
        })
        .collect()
}

/// The words with those that were read on the sheet, at their places on the page.
pub fn with(mut words: Vec<Word>, more: Vec<Word>, places: &[Place]) -> Vec<Word> {
    let mut last = None;

    for mut word in more {
        let by = places.first().map_or(1.0, |place| place.by);

        word.at = word.at.map(|side| side / by);

        let middle = [
            f32::midpoint(word.at[0], word.at[2]),
            f32::midpoint(word.at[1], word.at[3]),
        ];
        let Some(index) = places.iter().position(|place| {
            (0..2).all(|low| {
                let long = place.at[low + 2] - place.at[low];

                (place.on[low] - 6.0..place.on[low] + long + 6.0).contains(&middle[low])
            })
        }) else {
            continue;
        };
        let place = &places[index];
        let (left, up) = (place.at[0] - place.on[0], place.at[1] - place.on[1]);

        word.at = [
            word.at[0] + left,
            word.at[1] + up,
            word.at[2] + left,
            word.at[3] + up,
        ];

        if !word.text.chars().any(char::is_alphanumeric) || word.sure < SURE {
            continue;
        }

        let is_known = |old: &Word| old.is_at(&word) && !old.text.trim().is_empty();

        if words
            .iter()
            .any(|old| is_known(old) && old.sure >= word.sure)
        {
            continue;
        }

        // The rest of its line begins with the next word.
        let mut starts = false;

        words.retain_mut(|old| {
            let is_gone = is_known(old);

            starts |= is_gone && old.start;

            if !is_gone && std::mem::take(&mut starts) {
                old.start = true;
            }

            !is_gone
        });
        word.start = last.replace(index) != Some(index);
        words.push(word);
    }

    words
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, at: [f32; 4], sure: f32) -> Word {
        Word {
            text: text.into(),
            sure,
            at,
            start: true,
        }
    }

    #[test]
    fn a_number_that_was_passed_over_is_read_again() {
        let (wide, high) = (400, 200);
        let mut page = Picture::new(wide, high, vec![255; wide * high * 4]).unwrap();

        // Three words: the last one was not read.
        for (left, top) in [(30, 40), (30, 80), (250, 80)] {
            for y in top..top + 18 {
                for x in (left..left + 60).filter(|x| x % 6 < 3) {
                    page.dots[(y * wide + x) * 4..][..3].fill(0);
                }
            }
        }

        let words = vec![
            word("Rent", [30.0, 40.0, 90.0, 58.0], 0.9),
            word("Water", [30.0, 80.0, 90.0, 98.0], 0.9),
        ];
        let lines = [
            [10.0, 20.0, 390.0, 24.0],
            [10.0, 120.0, 390.0, 124.0],
            [10.0, 20.0, 14.0, 124.0],
            [200.0, 20.0, 204.0, 124.0],
            [386.0, 20.0, 390.0, 124.0],
        ];
        let (sheet, places) = sheet(&page, &words, &lines).unwrap();

        assert_eq!(places.len(), 1, "{places:?}");
        assert!(sheet.high < 150);

        let by = places[0].by;
        let more = vec![word(
            "1,200",
            [31.0, 31.0, 91.0, 49.0].map(|side| side * by),
            0.9,
        )];
        let all = with(words, more, &places);

        assert_eq!(all[2].text, "1,200");
        assert!((all[2].at[0] - 250.0).abs() < 4.0 && (all[2].at[1] - 80.0).abs() < 4.0);
    }

    #[test]
    fn the_surer_one_stays() {
        let old = vec![
            word("LOKI", [30.0, 40.0, 90.0, 58.0], 0.3),
            word("100", [230.0, 40.0, 290.0, 58.0], 0.55),
        ];
        let places = [
            Place {
                on: [28.0, 28.0],
                at: [27.0, 37.0, 93.0, 61.0],
                by: 1.0,
            },
            Place {
                on: [150.0, 28.0],
                at: [227.0, 37.0, 293.0, 61.0],
                by: 1.0,
            },
        ];
        let more = vec![
            word("10,000", [31.0, 31.0, 91.0, 49.0], 0.9),
            word("700", [153.0, 31.0, 213.0, 49.0], 0.5),
        ];
        let all = with(old, more, &places);
        let texts: Vec<&str> = all.iter().map(|word| word.text.as_str()).collect();

        assert_eq!(texts, ["100", "10,000"]);
    }
}

// endregion: --- Tests
