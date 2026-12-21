//! The results card fits its contents: a folder with one row of tiles, or a few results, gets a
//! short card instead of the full height with empty space under them (like Spotlight). The
//! height setting (`appearance.height`, dragged at the card's bottom edge) is the most it grows.
//!
//! The list is measured after layout: its scroll handle knows the frame's own height and its
//! rows' bounds. When they change, the window is redrawn and the next frame sizes the card from
//! them. A card with a preview pane keeps the full height: the preview needs the room.
//!
//! The height settles once for each set of results (a "key": the rows, the chips, the notices)
//! and then holds: moving the pointer over the rows (hover buttons, sub-pixel rounding) must
//! not make the card grow and shrink under it.

use super::launcher_view::ROW_GAP;
use gpui::{Div, ScrollHandle};
use std::{cell::Cell, rc::Rc};

/// The shortest a fitted card gets (one row and the footer still fit).
pub const FIT_MIN_H: f32 = 100.0;

/// One frame's layout of the results list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    /// What the card showed (see [`CardFit::height`]).
    pub key: u64,
    /// The card's inner height that frame.
    pub inner: f32,
    /// The list's own height (its visible part, padding included).
    pub viewport: f32,
    /// The height its rows take, top of the first to bottom of the last.
    pub content: f32,
    /// The list's top and bottom padding together.
    pub padding: f32,
}

impl Measure {
    /// The card height that shows every row without empty space, within `FIT_MIN_H..=max`.
    pub fn card_height(&self, max: f32) -> f32 {
        // What the card holds besides the list (headers, chips, footer) stays as it is.
        let inner = self.inner - self.viewport + self.content + self.padding;

        // `inner` is the card height plus the gap the search row leaves (see `render`).
        (inner - ROW_GAP + 1.0).clamp(FIT_MIN_H.min(max), max)
    }
}

#[derive(Default)]
pub struct CardFit {
    /// The last frame's measure, written after layout.
    measure: Rc<Cell<Option<Measure>>>,
    /// The fitted card height drawn now, `None` when the card is at its full height.
    pub card_h: Option<f32>,
    /// While the bottom edge of a fitted card is dragged: the height setting from before the
    /// drag, and the drawn height it started from.
    pub drag_from: Option<(u32, u32)>,
    /// What the card shows, and the height it settled at for it.
    key: u64,
    settled: Option<f32>,
}

impl CardFit {
    /// The card height for this frame: fitted to the list showing `key`, at most `max`.
    pub fn height(&mut self, max: f32, fit: bool, key: u64) -> f32 {
        if !fit {
            self.card_h = None;
            return max;
        }

        if key != self.key {
            self.key = key;
            self.settled = None;
        }

        let height = match (self.settled, self.measure.get()) {
            (Some(height), _) => height,
            (None, Some(measure)) if measure.key == key => {
                let height = measure.card_height(max);
                let drawn = self.card_h.unwrap_or(max);

                // The list was laid out at this height and fits it: settled.
                if (height - drawn).abs() < 1.0 {
                    self.settled = Some(height);
                }

                height
            }
            // Not measured with these results yet: keep the height drawn until it is.
            _ => self.card_h.unwrap_or(max),
        }
        .min(max);

        self.card_h = (height < max - 0.5).then_some(height);
        height
    }

    /// Measure the results list `list` (scrolled by `scroll`) once it is laid out in a card of
    /// inner height `inner` showing `key`; a change redraws the window.
    pub fn measure(&self, list: Div, scroll: &ScrollHandle, inner: f32, key: u64) -> Div {
        let measure = Rc::clone(&self.measure);
        let scroll = scroll.clone();

        list.on_children_prepainted(move |_, window, _cx| {
            let rows = scroll.children_count();

            let (Some(first), Some(last)) = (
                scroll.bounds_for_item(0),
                rows.checked_sub(1)
                    .and_then(|last| scroll.bounds_for_item(last)),
            ) else {
                return;
            };

            let viewport = scroll.bounds();
            let rem = f32::from(window.rem_size());
            let now = Measure {
                key,
                inner,
                viewport: f32::from(viewport.size.height),
                content: f32::from(last.bottom() - first.top()),
                // `pt_1` and `pb_2` on the list (see `render`).
                padding: rem * (0.25 + 0.5),
            };

            if measure.get() != Some(now) {
                measure.set(Some(now));
                window.refresh();
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(inner: f32, viewport: f32, content: f32) -> Measure {
        Measure {
            key: 1,
            inner,
            viewport,
            content,
            padding: 12.0,
        }
    }

    #[test]
    fn a_few_rows_get_a_short_card() {
        // 520 high: 80 of chips and footer, a 440 list with one 110 row of folders.
        let card = measure(520.0 + ROW_GAP - 1.0, 440.0, 110.0).card_height(520.0);

        assert_eq!(card, 520.0 - 440.0 + 110.0 + 12.0);
    }

    #[test]
    fn many_rows_keep_the_height_setting() {
        assert_eq!(
            measure(520.0 + ROW_GAP - 1.0, 440.0, 2_000.0).card_height(520.0),
            520.0
        );
    }

    #[test]
    fn never_shorter_than_the_minimum_nor_taller_than_the_setting() {
        assert_eq!(measure(300.0, 280.0, 0.0).card_height(520.0), FIT_MIN_H);
        assert_eq!(measure(300.0, 280.0, 0.0).card_height(60.0), 60.0);
    }

    /// One frame: the card is drawn at the height `fit` gives, and the list is measured in it
    /// with `content` high rows (an overhead of 80 besides the list).
    fn frame(fit: &mut CardFit, key: u64, content: f32) -> f32 {
        let height = fit.height(520.0, true, key);

        fit.measure.set(Some(Measure {
            key,
            inner: height + ROW_GAP - 1.0,
            viewport: height - 80.0,
            content,
            padding: 12.0,
        }));
        height
    }

    #[test]
    fn nothing_measured_or_fitting_off_means_the_full_height() {
        let mut fit = CardFit::default();

        assert_eq!(fit.height(520.0, true, 1), 520.0);
        assert_eq!(fit.card_h, None);

        frame(&mut fit, 1, 110.0);

        assert!(fit.height(520.0, true, 1) < 520.0);
        assert!(fit.card_h.is_some());
        assert_eq!(fit.height(520.0, false, 1), 520.0);
        assert_eq!(fit.card_h, None);
    }

    #[test]
    fn the_card_settles_after_one_resize() {
        let mut fit = CardFit::default();

        assert_eq!(frame(&mut fit, 1, 110.0), 520.0);

        let fitted = frame(&mut fit, 1, 110.0);

        assert_eq!(fitted, 80.0 + 110.0 + 12.0);
        assert_eq!(frame(&mut fit, 1, 110.0), fitted);
    }

    #[test]
    fn hovering_does_not_resize_a_settled_card() {
        let mut fit = CardFit::default();

        frame(&mut fit, 7, 110.0);
        let fitted = frame(&mut fit, 7, 110.0);
        frame(&mut fit, 7, 110.0);

        // A hover makes a row a little taller, then not: the card stays put.
        assert_eq!(frame(&mut fit, 7, 140.0), fitted);
        assert_eq!(frame(&mut fit, 7, 110.0), fitted);
        assert_eq!(frame(&mut fit, 7, 111.5), fitted);
    }

    #[test]
    fn new_results_fit_again_without_a_jump_in_between() {
        let mut fit = CardFit::default();

        frame(&mut fit, 1, 110.0);
        let one_row = frame(&mut fit, 1, 110.0);
        frame(&mut fit, 1, 110.0);

        // Typing: the first frame with the new rows keeps the height (its measure is of the
        // old rows), then the card follows them and settles.
        assert_eq!(frame(&mut fit, 2, 220.0), one_row);

        let two_rows = frame(&mut fit, 2, 220.0);

        assert_eq!(two_rows, one_row + 110.0);
        assert_eq!(frame(&mut fit, 2, 220.0), two_rows);
        assert_eq!(frame(&mut fit, 2, 300.0), two_rows);
    }
}
