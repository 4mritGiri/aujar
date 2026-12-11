//! Zooming and panning the quote card's plot, TradingView style: the wheel zooms around the
//! pointer, dragging (or scrolling sideways) pans, a double-click goes back to the start, and
//! the 1M / 3M / 6M / 1Y buttons pick a span of daily candles.
//!
//! A [`View`] is the stretch of the series on screen, in items (points or candles) and kept
//! fractional, so a touchpad's many small scrolls add up smoothly.

use std::ops::Range;

/// Fewest items a zoom shows: closer than this, candles are wider than they are useful.
pub(crate) const MIN_VISIBLE: f32 = 10.0;
/// How much one pixel of wheel zooms: a mouse notch (about 20 px) zooms by about a fifth.
const ZOOM_PER_PIXEL: f32 = 0.01;

/// The stretch of the series on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    /// First item shown (fractional).
    pub start: f32,
    /// Items shown (fractional).
    pub len: f32,
}

impl View {
    /// The whole series.
    pub(crate) fn all(total: usize) -> Self {
        Self {
            start: 0.0,
            len: total as f32,
        }
    }

    /// The newest `count` items (all of them when there are fewer).
    pub(crate) fn last(count: usize, total: usize) -> Self {
        let len = count.min(total);

        Self {
            start: (total - len) as f32,
            len: len as f32,
        }
    }

    /// Kept within the series and no closer than [`MIN_VISIBLE`].
    fn clamped(self, total: usize) -> Self {
        let total = total as f32;
        let len = self.len.clamp(MIN_VISIBLE.min(total), total);

        Self {
            start: self.start.clamp(0.0, total - len),
            len,
        }
    }

    /// The items to draw, whole: at least two when there are two.
    pub(crate) fn range(self, total: usize) -> Range<usize> {
        let view = self.clamped(total);
        let end = ((view.start + view.len).round() as usize).min(total);
        let start = (view.start.round() as usize).min(end.saturating_sub(2));

        start..end
    }

    /// Zoom for `pixels` of wheel (positive zooms in), keeping the item under the pointer
    /// (`anchor`, 0..1 across the plot) where it is.
    pub(crate) fn zoom(self, pixels: f32, anchor: f32, total: usize) -> Self {
        let factor = (-pixels * ZOOM_PER_PIXEL).exp();
        let anchor = anchor.clamp(0.0, 1.0);
        let pinned = self.start + anchor * self.len;
        let len = self.len * factor;

        Self {
            start: pinned - anchor * len,
            len,
        }
        .clamped(total)
    }

    /// Move by `items` (positive shows later items).
    pub(crate) fn pan(self, items: f32, total: usize) -> Self {
        Self {
            start: self.start + items,
            len: self.len,
        }
        .clamped(total)
    }
}

/// A drag across the plot under way.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drag {
    /// The plot it belongs to (see [`crate::quote_plot::Nav::key`]).
    pub key: String,
    /// Where the pointer went down, in window pixels across.
    pub x: f32,
    /// The view when it started.
    pub from: View,
}

/// The span buttons over daily candles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    Month,
    Quarter,
    Half,
    Year,
}

impl Span {
    pub(crate) const ALL: [Self; 4] = [Self::Month, Self::Quarter, Self::Half, Self::Year];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Month => "1M",
            Self::Quarter => "3M",
            Self::Half => "6M",
            Self::Year => "1Y",
        }
    }

    /// Trading days in the span (NEPSE trades five days a week, less holidays).
    pub(crate) fn candles(self) -> usize {
        match self {
            Self::Month => 21,
            Self::Quarter => 63,
            Self::Half => 125,
            Self::Year => 250,
        }
    }

    /// The newest candles of this span.
    pub(crate) fn view(self, total: usize) -> View {
        View::last(self.candles(), total)
    }

    /// The span whose view this is, if it is one.
    pub(crate) fn of(view: View, total: usize) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|span| span.view(total).range(total) == view.range(total))
    }
}

/// What a card opens on: daily candles show the last six months, a day's line all of it.
pub(crate) fn default_view(candles: bool, total: usize) -> View {
    if candles {
        Span::Half.view(total)
    } else {
        View::all(total)
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "quote_zoom_tests.rs"]
mod tests;

// endregion: --- Tests
