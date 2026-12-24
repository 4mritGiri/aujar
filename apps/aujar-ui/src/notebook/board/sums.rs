//! Sums on a board. Every text on it is a part of one sheet, so a name given in one can be used
//! in all others; what they come to is drawn behind the words, and is not in them.

use super::{BoardUi, family, measure, words_of};
use crate::text_area::{Ghost, GhostLook, RichInk, TextArea};
use aujar_math::names_given;
use aujar_vault::notes::{
    arrange::{Area, Side},
    board::{Element, Tint},
};
use gpui::{App, Entity, Hsla, SharedString, Window, rgb};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// Around an answer in words that are broken into lines.
const OPENS: char = '\u{e000}';
const CLOSES: char = '\u{e001}';

/// A text on the board.
pub(in crate::notebook) struct Piece {
    pub(in crate::notebook) id: String,
    pub(in crate::notebook) words: String,
    /// Where it is typed in now.
    pub(in crate::notebook) field: Option<Entity<TextArea>>,
}

/// An answer, where it is drawn in the words as they are broken into lines.
#[derive(Clone)]
pub(super) struct Said {
    at: usize,
    text: String,
    color: Hsla,
}

/// The order people read in: rows from top to bottom, each from left to right.
fn reading(areas: &[Area]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..areas.len()).collect();
    let mut order: Vec<usize> = Vec::new();

    left.sort_by(|a, b| areas[*a].1.total_cmp(&areas[*b].1));

    let mut left = left.as_slice();

    while let Some(first) = left.first() {
        let (_, top, _, bottom) = areas[*first];
        let row = left
            .iter()
            .take_while(|at| areas[**at].1 <= f64::midpoint(top, bottom))
            .count()
            .max(1);
        let from = order.len();

        order.extend(&left[..row]);
        order[from..].sort_by(|a, b| areas[*a].0.total_cmp(&areas[*b].0));
        left = &left[row..];
    }

    order
}

/// Whether the name is a word, or some, of a text in small letters.
fn has_name(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';

    text.match_indices(name)
        .any(|(at, _)| !text[..at].ends_with(part) && !text[at + name.len()..].starts_with(part))
}

/// The order to work texts out in, given in the order they are read. A board has no strict top
/// and bottom: a text that needs a name given only in a later one comes after that.
fn working(texts: &[&str]) -> Vec<usize> {
    let gives: Vec<HashSet<String>> = texts
        .iter()
        .map(|text| names_given(text).into_iter().collect())
        .collect();
    let mut first: HashMap<&str, usize> = HashMap::new();

    for (at, names) in gives.iter().enumerate() {
        for name in names {
            first.entry(name).or_insert(at);
        }
    }

    let needs: Vec<Vec<usize>> = texts
        .iter()
        .enumerate()
        .map(|(at, text)| {
            if !text.contains('=') {
                return Vec::new();
            }

            let text = text.to_lowercase();
            let mut needs: Vec<usize> = first
                .iter()
                .filter(|(name, given)| {
                    **given > at && !gives[at].contains(**name) && has_name(&text, name)
                })
                .map(|(_, given)| *given)
                .collect();

            needs.sort_unstable();
            needs
        })
        .collect();
    let mut order = Vec::new();
    let mut met = vec![false; texts.len()];
    // What is gone through, and whether all it needs is there.
    let mut path: Vec<(usize, bool)> = (0..texts.len()).rev().map(|at| (at, false)).collect();

    while let Some((at, ready)) = path.pop() {
        if ready {
            order.push(at);
        } else if !std::mem::replace(&mut met[at], true) {
            path.push((at, true));
            path.extend(needs[at].iter().rev().map(|need| (*need, false)));
        }
    }

    order
}

/// The place in `shown`, which is `words` broken into lines, for one in `words`.
fn placed(words: &str, at: usize, shown: &str) -> usize {
    if words.len() == shown.len() {
        return at;
    }

    // Broken by another program, which may leave out spaces.
    let letters = words
        .get(..at)
        .unwrap_or(words)
        .chars()
        .filter(|c| !c.is_whitespace())
        .count();

    shown
        .char_indices()
        .filter(|(_, c)| !c.is_whitespace())
        .take(letters)
        .last()
        .map_or(0, |(at, c)| at + c.len_utf8())
}

/// `words` with the answers in them, each kept with the word before it.
pub(super) fn woven(words: &str, ghosts: &[Ghost]) -> String {
    let mut out = String::with_capacity(words.len());
    let mut from = 0;

    for ghost in ghosts {
        let Some(before) = words.get(from..ghost.at) else {
            continue;
        };

        out.push_str(before);
        out.push(OPENS);
        out.push_str(&ghost.text.replace(' ', "\u{a0}"));
        out.push(CLOSES);
        from = ghost.at;
    }

    out.push_str(words.get(from..).unwrap_or_default());
    out
}

/// As it is drawn: without the signs around the answers.
pub(super) fn unmarked(text: &str) -> String {
    text.replace([OPENS, CLOSES], "")
}

/// Without the answers.
pub(super) fn unwoven(text: &str) -> String {
    let mut inside = false;

    text.chars()
        .filter(|c| {
            let was = inside;

            inside = match *c {
                OPENS => true,
                CLOSES => false,
                _ => inside,
            };
            !was && !inside
        })
        .collect()
}

impl BoardUi {
    /// The texts in the order they are worked out.
    pub(in crate::notebook) fn pieces(&self, cx: &App) -> Vec<Piece> {
        let mut texts: Vec<&Element> = self
            .board
            .elements
            .iter()
            .filter(|element| element.kind == "text")
            .collect();
        let areas: Vec<Area> = texts.iter().map(|text| text.bounds()).collect();
        let sorted: Vec<&Element> = reading(&areas).into_iter().map(|at| texts[at]).collect();

        texts = sorted;

        let mut pieces: Vec<Option<Piece>> = texts
            .into_iter()
            .map(|element| {
                let field = self
                    .typing
                    .as_ref()
                    .filter(|(id, _)| *id == element.id)
                    .map(|(_, area)| area.clone());

                Some(Piece {
                    id: element.id.clone(),
                    words: match &field {
                        Some(area) => area.read(cx).text().to_owned(),
                        None => words_of(element).to_owned(),
                    },
                    field,
                })
            })
            .collect();
        let words: Vec<&str> = pieces
            .iter()
            .flatten()
            .map(|piece| piece.words.as_str())
            .collect();

        working(&words)
            .into_iter()
            .filter_map(|at| pieces[at].take())
            .collect()
    }

    pub(in crate::notebook) fn typing_field(&self) -> Option<&Entity<TextArea>> {
        self.typing.as_ref().map(|(_, area)| area)
    }

    pub(in crate::notebook) fn texts(&self) -> usize {
        self.board.elements.len()
    }

    /// Change an answer written in a text that is not typed in. `false` when that is locked.
    pub(in crate::notebook) fn follow(&mut self, id: &str, range: Range<usize>, to: &str) -> bool {
        let Some(element) = self
            .board
            .get_mut(id)
            .filter(|element| !element.is_locked())
        else {
            return false;
        };
        let mut words = words_of(element).to_owned();

        if words.get(range.clone()).is_none() {
            return false;
        }

        words.replace_range(range, to);
        element.text.clone_from(&words);
        element.rest.insert("originalText".to_owned(), words.into());
        self.refit.push(id.to_owned());
        true
    }

    /// What is shown behind the words from now on. Labels are broken into lines again when
    /// that is something else than before.
    pub(in crate::notebook) fn take_answers(&mut self, answers: HashMap<String, Vec<Ghost>>) {
        let before = std::mem::replace(&mut self.answers, answers);
        let changed: Vec<String> = self
            .board
            .elements
            .iter()
            .filter(|element| element.container_id.is_some())
            .filter(|element| before.get(&element.id) != self.answers.get(&element.id))
            .map(|element| element.id.clone())
            .collect();

        self.refit.extend(changed);
    }

    /// Measure again what the sums changed: this needs the window.
    pub(in crate::notebook) fn refit(&mut self, window: &Window, cx: &App) {
        let ids = std::mem::take(&mut self.refit);

        if !ids.is_empty() {
            self.fit_words(&ids, window, cx);
        }
    }

    /// The colors of answers and names. On a ground of its own, which can have any color, they
    /// have that of the words.
    pub(super) fn sum_ink(&self, element: &Element, ink: RichInk, tint: Tint) -> RichInk {
        let filled = element
            .container_id
            .as_deref()
            .and_then(|id| self.board.get(id))
            .is_some_and(|shape| shape.ground(tint.dark).is_some());

        match self.board.ink_of(element, tint).filter(|_| filled) {
            Some(color) => {
                let soft = Hsla::from(rgb(color)).opacity(0.7);

                RichInk {
                    link: soft,
                    code: [rgb(color).into(), rgb(color).into(), soft, soft],
                    ..ink
                }
            }
            None => ink,
        }
    }

    /// What is drawn behind the words of a text.
    pub(super) fn said(&self, element: &Element, ink: RichInk, tint: Tint) -> Vec<Said> {
        let Some(ghosts) = self.answers.get(&element.id) else {
            return Vec::new();
        };
        let ink = self.sum_ink(element, ink, tint);
        let words = words_of(element);

        ghosts
            .iter()
            .map(|ghost| Said {
                at: placed(words, ghost.at, &element.text),
                text: ghost.text.clone(),
                color: match ghost.look {
                    GhostLook::Answer => ink.link,
                    GhostLook::Stale => ink.code[3],
                    GhostLook::Trouble => ink.code[2],
                },
            })
            .collect()
    }
}

/// A line of a text, from the byte `start` on, in pieces: with the color of each that is an
/// answer.
pub(super) fn pieces_of<'a>(
    line: &'a str,
    start: usize,
    said: &'a [Said],
) -> Vec<(&'a str, Option<Hsla>)> {
    let mut pieces = Vec::new();
    let mut from = 0;

    for said in said {
        let Some(before) = said
            .at
            .checked_sub(start)
            .and_then(|at| line.get(from..at).map(|before| (before, at)))
        else {
            continue;
        };

        pieces.push((before.0, None));
        pieces.push((said.text.as_str(), Some(said.color)));
        from = before.1;
    }

    pieces.push((&line[from..], None));
    pieces.retain(|(text, _)| !text.is_empty());
    pieces
}

/// A turned text with its answers in it: it is drawn as one picture. It gets wider where its
/// lines end, and the words stay where they are.
pub(super) fn turned_with(
    element: &Element,
    said: &[Said],
    font: &SharedString,
    window: &Window,
) -> Element {
    let mut element = element.clone();
    let mut start = 0;
    let lines: Vec<String> = element
        .text
        .split('\n')
        .map(|line| {
            let pieces = pieces_of(line, start, said);

            start += line.len() + 1;
            pieces.into_iter().map(|(text, _)| text).collect()
        })
        .collect();
    let text = lines.join("\n");
    let more = (measure(&text, element.font_size, font, window).0 - element.width).max(0.);
    let aside = match element.text_side() {
        Side::Start => more / 2.,
        Side::Middle => 0.,
        Side::End => -more / 2.,
    };

    // It is turned around its middle, which moves along the line.
    element.x += aside * element.angle.cos() - more / 2.;
    element.y += aside * element.angle.sin();
    element.width += more;
    element.text = text;
    element
}

/// How large the field is that a text is typed in, with its answers.
pub(super) fn field_size(
    area: &TextArea,
    element: &Element,
    window: &Window,
    cx: &App,
) -> (f64, f64) {
    measure(
        &area.text_with_ghosts(),
        element.font_size,
        &family(&element.face(), cx),
        window,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ghost(at: usize, text: &str) -> Ghost {
        Ghost {
            at,
            stands: false,
            text: text.to_owned(),
            look: GhostLook::Answer,
            tip: None,
            commits: None,
        }
    }

    #[test]
    fn a_board_is_read_in_rows() {
        let at = |x: f64, y: f64| (x, y, x + 100., y + 20.);

        // The second is right of the first and a little higher; the third is below.
        assert_eq!(
            reading(&[at(0., 104.), at(300., 100.), at(0., 200.), at(0., 0.)]),
            [3, 0, 1, 2]
        );
        assert!(reading(&[]).is_empty());
        // Without any height.
        assert_eq!(reading(&[(0., 5., 0., 5.), (0., 1., 0., 1.)]), [1, 0]);
    }

    #[test]
    fn a_name_can_be_given_further_down() {
        assert_eq!(working(&["rent * 12 =", "plan", "rent = 500"]), [2, 0, 1]);
        // One above is used before one below.
        assert_eq!(
            working(&["rent = 400", "rent * 12 =", "rent = 500"]),
            [0, 1, 2]
        );
        // One after the other.
        assert_eq!(working(&["c = b * 2", "b = a * 2", "a = 1"]), [2, 1, 0]);
        // Only whole words.
        assert_eq!(working(&["current * 2 =", "rent = 500"]), [0, 1]);
    }

    #[test]
    fn names_that_need_each_other_do_not_go_round() {
        let mut order = working(&["a = b + 1", "b = a + 1"]);

        order.sort_unstable();
        assert_eq!(order, [0, 1]);
    }

    #[test]
    fn an_answer_goes_in_and_out_of_the_words() {
        let ghosts = [ghost(7, " 10 km"), ghost(15, " 3")];
        let with = woven("5 * 2 =\n1 + 2 =", &ghosts);

        assert_eq!(unmarked(&with), "5 * 2 =\u{a0}10\u{a0}km\n1 + 2 =\u{a0}3");
        assert_eq!(unwoven(&with), "5 * 2 =\n1 + 2 =");
    }

    #[test]
    fn an_answer_finds_its_line() {
        // Broken here, and by another program that leaves out the space.
        assert_eq!(placed("tea 5 * 2 = now", 11, "tea\n5 * 2 = now"), 11);
        assert_eq!(placed("tea  5 * 2 = now", 12, "tea\n5 * 2 = now"), 11);

        let said = [Said {
            at: 11,
            text: " 10".to_owned(),
            color: gpui::black(),
        }];
        let of = |line, start| -> Vec<&str> {
            pieces_of(line, start, &said)
                .into_iter()
                .map(|(text, _)| text)
                .collect()
        };

        assert_eq!(of("tea", 0), ["tea"]);
        assert_eq!(of("5 * 2 = now", 4), ["5 * 2 =", " 10", " now"]);
        assert_eq!(of("later", 16), ["later"]);
    }
}
