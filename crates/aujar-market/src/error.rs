//! Errors of the market crate.

use thiserror::Error;

/// Everything that can go wrong building a chart.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MarketError {
    /// A [`crate::ChartConfig`] value is out of range.
    #[error("invalid {field}: {reason}")]
    InvalidConfig {
        /// The offending field.
        field: &'static str,
        /// Why it was refused.
        reason: String,
    },
    /// Fewer than two usable points: nothing to draw a line through.
    #[error("a chart needs at least two prices, got {0}")]
    TooFewPoints(usize),
}
