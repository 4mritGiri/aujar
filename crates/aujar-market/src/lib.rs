//! Aujar's quote card: what the launcher shows for `stock aapl` or `nepse nabil`.
//!
//! - [`QuoteCard`]: symbol, name, price, change, [`MarketState`], high/low, a grid of [`Stat`]s,
//!   an optional intraday [`Chart`] and a [`SourceLink`];
//! - [`Chart`]: a validated price series with its range, baseline and time labels, built by
//!   [`Chart::build`] from timestamped points under a [`ChartConfig`];
//! - [`Candles`]: daily [`Candle`]s (open, high, low, close) for a candlestick chart, with
//!   month labels and the text for the candle under the pointer;
//! - [`format`]: prices (`1,234.50`), compact amounts (`54.18M`) and changes (`-4.39 (2.75%)`).
//!
//! Providers (Yahoo Finance, the NEPSE warehouse) fill a card; the launcher draws it, asking
//! the chart for point positions. Nothing here does I/O or reads the clock: "now" is passed in.

// region:    --- Modules

mod calendar;
mod candles;
mod card;
mod chart;
mod error;
pub mod format;

pub use candles::{Candle, CandleBar, Candles};
pub use card::{MarketState, NewsItem, QuoteCard, SourceLink, Stat};
pub use chart::{AxisLabel, Chart, ChartConfig};
pub use error::MarketError;

// endregion: --- Modules
