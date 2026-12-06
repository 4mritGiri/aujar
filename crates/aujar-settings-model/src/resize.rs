//! Resizing the launcher by dragging its edges, like a macOS window.
//!
//! The launcher grows to the right and downwards only: its top-left corner stays put, so the
//! pointer and the window keep one coordinate system for the whole drag. Everything here is
//! pure arithmetic on pointer positions; the UI turns events into calls and sizes into a
//! window resize, and saves the final size once the button is released.

use crate::error::ModelError;
use std::ops::RangeInclusive;

/// The part of the launcher being dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResizeEdge {
    /// The right edge: changes the width.
    Right,
    /// The bottom edge of the results card: changes the height.
    Bottom,
    /// The bottom-right corner: changes both.
    Corner,
}

impl ResizeEdge {
    /// Dragging this edge changes the width.
    pub const fn moves_width(self) -> bool {
        matches!(self, Self::Right | Self::Corner)
    }

    /// Dragging this edge changes the height.
    pub const fn moves_height(self) -> bool {
        matches!(self, Self::Bottom | Self::Corner)
    }
}

/// A launcher size in whole pixels: the window width and the results card height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LauncherSize {
    /// Window width.
    pub width: u32,
    /// Height of the results (or settings) card below the search field.
    pub height: u32,
}

/// The sizes a drag may produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeLimits {
    width: RangeInclusive<u32>,
    height: RangeInclusive<u32>,
}

impl SizeLimits {
    /// Both ranges must be non-empty and start above zero.
    pub fn new(
        width: RangeInclusive<u32>,
        height: RangeInclusive<u32>,
    ) -> Result<Self, ModelError> {
        usable("width", &width)?;
        usable("height", &height)?;

        Ok(Self { width, height })
    }

    /// Allowed widths.
    pub fn width(&self) -> &RangeInclusive<u32> {
        &self.width
    }

    /// Allowed card heights.
    pub fn height(&self) -> &RangeInclusive<u32> {
        &self.height
    }

    /// The same limits with the lower bounds raised to at least `min` (a view that needs more
    /// room, such as the settings panel). A raised bound never passes the upper one.
    pub fn at_least(&self, min: LauncherSize) -> Self {
        let raise = |range: &RangeInclusive<u32>, min: u32| {
            (*range.start()).max(min).min(*range.end())..=*range.end()
        };

        Self {
            width: raise(&self.width, min.width),
            height: raise(&self.height, min.height),
        }
    }

    /// `size` moved into the limits.
    pub fn clamp(&self, size: LauncherSize) -> LauncherSize {
        LauncherSize {
            width: size.width.clamp(*self.width.start(), *self.width.end()),
            height: size.height.clamp(*self.height.start(), *self.height.end()),
        }
    }
}

/// One drag of a launcher edge, from the button press to its release.
#[derive(Debug, Clone, PartialEq)]
pub struct ResizeDrag {
    edge: ResizeEdge,
    pointer: (f32, f32),
    start: LauncherSize,
    limits: SizeLimits,
}

impl ResizeDrag {
    /// Start dragging `edge` with the pointer at `pointer` (window coordinates) while the
    /// launcher is `start` big.
    pub fn begin(
        edge: ResizeEdge,
        pointer: (f32, f32),
        start: LauncherSize,
        limits: SizeLimits,
    ) -> Self {
        tracing::debug!(?edge, ?start, "launcher resize started");

        Self {
            edge,
            pointer,
            start: limits.clamp(start),
            limits,
        }
    }

    /// The edge being dragged.
    pub fn edge(&self) -> ResizeEdge {
        self.edge
    }

    /// The size for the pointer at `pointer`. Only the dragged dimensions change, and the
    /// result always lies within the limits. A non-finite position keeps the start size.
    pub fn size_at(&self, pointer: (f32, f32)) -> LauncherSize {
        let grow = |start: u32, from: f32, to: f32| {
            let delta = to - from;

            if delta.is_finite() {
                (start as f32 + delta).round().max(0.0) as u32
            } else {
                start
            }
        };

        let width = if self.edge.moves_width() {
            grow(self.start.width, self.pointer.0, pointer.0)
        } else {
            self.start.width
        };
        let height = if self.edge.moves_height() {
            grow(self.start.height, self.pointer.1, pointer.1)
        } else {
            self.start.height
        };

        self.limits.clamp(LauncherSize { width, height })
    }
}

fn usable(field: &'static str, range: &RangeInclusive<u32>) -> Result<(), ModelError> {
    if range.is_empty() || *range.start() == 0 {
        Err(ModelError::invalid(
            field,
            format!("{range:?} is not a usable size range"),
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: LauncherSize = LauncherSize {
        width: 720,
        height: 500,
    };

    fn limits() -> Result<SizeLimits, ModelError> {
        SizeLimits::new(480..=1000, 300..=900)
    }

    #[test]
    fn rejects_unusable_ranges() {
        assert!(SizeLimits::new(0..=10, 300..=900).is_err());
        #[allow(clippy::reversed_empty_ranges)]
        let empty = 900..=300;
        assert!(SizeLimits::new(480..=1000, empty).is_err());
    }

    #[test]
    fn each_edge_moves_only_its_dimensions() -> Result<(), ModelError> {
        let pointer = (700.0, 540.0);
        let moved = (760.0, 600.0);

        let right = ResizeDrag::begin(ResizeEdge::Right, pointer, START, limits()?);
        let bottom = ResizeDrag::begin(ResizeEdge::Bottom, pointer, START, limits()?);
        let corner = ResizeDrag::begin(ResizeEdge::Corner, pointer, START, limits()?);

        assert_eq!(
            right.size_at(moved),
            LauncherSize {
                width: 780,
                ..START
            }
        );
        assert_eq!(
            bottom.size_at(moved),
            LauncherSize {
                height: 560,
                ..START
            }
        );
        assert_eq!(
            corner.size_at(moved),
            LauncherSize {
                width: 780,
                height: 560
            }
        );

        Ok(())
    }

    #[test]
    fn sizes_stay_within_the_limits() -> Result<(), ModelError> {
        let drag = ResizeDrag::begin(ResizeEdge::Corner, (0.0, 0.0), START, limits()?);

        assert_eq!(
            drag.size_at((-5000.0, -5000.0)),
            LauncherSize {
                width: 480,
                height: 300
            }
        );
        assert_eq!(
            drag.size_at((5000.0, 5000.0)),
            LauncherSize {
                width: 1000,
                height: 900
            }
        );
        assert_eq!(drag.size_at((f32::NAN, f32::INFINITY)), START);

        Ok(())
    }

    #[test]
    fn raised_minimums_hold_and_never_pass_the_maximum() -> Result<(), ModelError> {
        let raised = limits()?.at_least(LauncherSize {
            width: 720,
            height: 2000,
        });

        assert_eq!(raised.width(), &(720..=1000));
        assert_eq!(raised.height(), &(900..=900));

        Ok(())
    }

    #[test]
    fn a_start_outside_the_limits_is_clamped_first() -> Result<(), ModelError> {
        let small = LauncherSize {
            width: 100,
            height: 100,
        };
        let drag = ResizeDrag::begin(ResizeEdge::Right, (0.0, 0.0), small, limits()?);

        assert_eq!(
            drag.size_at((0.0, 0.0)),
            LauncherSize {
                width: 480,
                height: 300
            }
        );

        Ok(())
    }
}
