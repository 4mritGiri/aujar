//! Aujar's quote card: what the launcher shows for `stock aapl` or `nepse nabil`.
//!
//! - [`QuoteCard`]: symbol, name, price, change, [`MarketState`], high/low, a grid of [`Stat`]s,
//!   an optional intraday [`Chart`] and a [`SourceLink`];
//! - [`Chart`]: a validated price series with its range, baseline and time labels, built by
//!   [`Chart::build`] from timestamped points under a [`ChartConfig`];
//! - [`format`]: prices (`1,234.50`), compact amounts (`54.18M`) and changes (`-4.39 (2.75%)`).
//!
//! Providers (Yahoo Finance, the NEPSE warehouse) fill a card; the launcher draws it, asking
//! the chart for point positions. Nothing here does I/O or reads the clock: "now" is passed in.

mod card;
mod chart;
mod error;
pub mod format;

pub use card::{MarketState, QuoteCard, SourceLink, Stat};
pub use chart::{AxisLabel, Chart, ChartConfig};
pub use error::MarketError;
