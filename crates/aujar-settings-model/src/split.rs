//! The divider between the results list and the preview pane: how wide the pane is drawn,
//! and how wide it becomes while the divider is dragged.
//!
//! The pane may sit on either side of the list ([`PreviewSide`]). Dragging the divider towards
//! the list widens the pane; the list always keeps [`SplitLimits::min_list`] pixels, so a
//! narrow launcher shrinks the pane rather than hiding the results.

use crate::error::ModelError;
use aujar_config::PreviewSide;
use std::ops::RangeInclusive;

/// Allowed pane widths, and the room the list keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitLimits {
    pane: RangeInclusive<u32>,
    min_list: u32,
}

impl SplitLimits {
    /// `pane` must be non-empty and start above zero; `min_list` must be above zero.
    pub fn new(pane: RangeInclusive<u32>, min_list: u32) -> Result<Self, ModelError> {
        if pane.is_empty() || *pane.start() == 0 {
            return Err(ModelError::invalid(
                "pane",
                format!("{pane:?} is not a usable width range"),
            ));
        }

        if min_list == 0 {
            return Err(ModelError::invalid("min_list", "must be above zero"));
        }

        Ok(Self { pane, min_list })
    }

    /// Allowed pane widths.
    pub fn pane(&self) -> &RangeInclusive<u32> {
        &self.pane
    }

    /// The narrowest the list is squeezed to.
    pub fn min_list(&self) -> u32 {
        self.min_list
    }

    /// The pane width drawn for a `wanted` width in a card `total` pixels wide. The list keeps
    /// its minimum unless the card is too narrow for both, when the pane gets its own minimum.
    pub fn fit(&self, wanted: u32, total: f32) -> u32 {
        let room = if total.is_finite() && total > 0.0 {
            (total.floor() as u32).saturating_sub(self.min_list)
        } else {
            *self.pane.end()
        };
        let upper = (*self.pane.end()).min(room).max(*self.pane.start());

        wanted.clamp(*self.pane.start(), upper)
    }
}

/// One drag of the divider, from the button press to its release.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitDrag {
    side: PreviewSide,
    pointer_x: f32,
    start: u32,
    total: f32,
    limits: SplitLimits,
}

impl SplitDrag {
    /// Start dragging with the pointer at `pointer_x` while the pane is `start` wide in a card
    /// `total` pixels wide.
    pub fn begin(
        side: PreviewSide,
        pointer_x: f32,
        start: u32,
        total: f32,
        limits: SplitLimits,
    ) -> Self {
        tracing::debug!(?side, start, "preview divider drag started");

        Self {
            side,
            pointer_x,
            start: limits.fit(start, total),
            total,
            limits,
        }
    }

    /// The pane width for the pointer at `pointer_x`. Moving towards the list widens the pane.
    /// A non-finite position keeps the start width.
    pub fn width_at(&self, pointer_x: f32) -> u32 {
        let delta = pointer_x - self.pointer_x;

        if !delta.is_finite() {
            return self.start;
        }

        let grow = match self.side {
            // Pane on the right: the list is to the left, so moving left widens the pane.
            PreviewSide::Right => -delta,
            PreviewSide::Left => delta,
        };
        let wanted = (self.start as f32 + grow).round().max(0.0) as u32;

        self.limits.fit(wanted, self.total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> Result<SplitLimits, ModelError> {
        SplitLimits::new(220..=560, 280)
    }

    #[test]
    fn rejects_unusable_limits() {
        assert!(SplitLimits::new(0..=10, 280).is_err());
        assert!(SplitLimits::new(220..=560, 0).is_err());
    }

    #[test]
    fn the_list_keeps_its_minimum() -> Result<(), ModelError> {
        let limits = limits()?;

        // 720 wide: at most 440 for the pane.
        assert_eq!(limits.fit(560, 720.0), 440);
        assert_eq!(limits.fit(300, 720.0), 300);
        // Too narrow for both: the pane keeps its own minimum.
        assert_eq!(limits.fit(300, 400.0), 220);
        assert_eq!(limits.fit(100, f32::NAN), 220);

        Ok(())
    }

    #[test]
    fn moving_towards_the_list_widens_the_pane() -> Result<(), ModelError> {
        let right = SplitDrag::begin(PreviewSide::Right, 400.0, 300, 1000.0, limits()?);
        let left = SplitDrag::begin(PreviewSide::Left, 300.0, 300, 1000.0, limits()?);

        assert_eq!(right.width_at(350.0), 350);
        assert_eq!(right.width_at(450.0), 250);
        assert_eq!(left.width_at(350.0), 350);
        assert_eq!(left.width_at(250.0), 250);

        Ok(())
    }

    #[test]
    fn drags_stay_within_the_limits() -> Result<(), ModelError> {
        let drag = SplitDrag::begin(PreviewSide::Right, 400.0, 300, 1000.0, limits()?);

        assert_eq!(drag.width_at(-5000.0), 560);
        assert_eq!(drag.width_at(5000.0), 220);
        assert_eq!(drag.width_at(f32::INFINITY), 300);

        Ok(())
    }
}
