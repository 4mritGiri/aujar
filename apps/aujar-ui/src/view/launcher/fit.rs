//! The results card fits its contents: a folder with one row of tiles, or a few results, gets a
//! short card instead of the full height with empty space under them (like Spotlight). The
//! height setting (`appearance.height`, dragged at the card's bottom edge) is the most it grows.
//!
//! The list is measured after layout: its scroll handle knows the frame's own height and its
//! rows' bounds. When they change, the window is redrawn and the next frame sizes the card from
//! them. A card with a preview pane keeps the full height: the preview needs the room.

use super::launcher_view::ROW_GAP;
use gpui::{Div, ScrollHandle};
use std::{cell::Cell, rc::Rc};

/// The shortest a fitted card gets (one row and the footer still fit).
pub const FIT_MIN_H: f32 = 100.0;

/// One frame's layout of the results list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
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
}

impl CardFit {
    /// The card height for this frame: fitted to the list, at most `max`.
    pub fn height(&mut self, max: f32, fit: bool) -> f32 {
        self.card_h = self
            .measure
            .get()
            .filter(|_| fit)
            .map(|measure| measure.card_height(max))
            .filter(|height| *height < max - 0.5);

        self.card_h.unwrap_or(max)
    }

    /// Measure the results list `list` (scrolled by `scroll`) once it is laid out in a card of
    /// inner height `inner`; a change redraws the window.
    pub fn measure(&self, list: Div, scroll: &ScrollHandle, inner: f32) -> Div {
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
    fn the_card_settles_after_one_resize() {
        let max = 520.0;
        let overhead = 80.0;
        let content = 110.0;
        let first = measure(max + ROW_GAP - 1.0, max - overhead, content).card_height(max);
        // The next frame lays the list out in the fitted card: same rows, a shorter list.
        let second = measure(first + ROW_GAP - 1.0, first - overhead, content).card_height(max);

        assert_eq!(first, second);
    }

    #[test]
    fn never_shorter_than_the_minimum_nor_taller_than_the_setting() {
        assert_eq!(measure(300.0, 280.0, 0.0).card_height(520.0), FIT_MIN_H);
        assert_eq!(measure(300.0, 280.0, 0.0).card_height(60.0), 60.0);
    }

    #[test]
    fn nothing_measured_or_fitting_off_means_the_full_height() {
        let mut fit = CardFit::default();

        assert_eq!(fit.height(520.0, true), 520.0);
        assert_eq!(fit.card_h, None);

        fit.measure
            .set(Some(measure(520.0 + ROW_GAP - 1.0, 440.0, 110.0)));

        assert!(fit.height(520.0, true) < 520.0);
        assert!(fit.card_h.is_some());
        assert_eq!(fit.height(520.0, false), 520.0);
        assert_eq!(fit.card_h, None);
    }
}
