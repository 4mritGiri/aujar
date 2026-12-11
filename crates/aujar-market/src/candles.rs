//! Daily candles (open, high, low, close) placed on a 0..1 × 0..1 plane, one slot per
//! trading day, with month labels and the text for the candle under the pointer.

use crate::calendar;
use crate::chart::{AxisLabel, ChartConfig};
use crate::error::MarketError;
use crate::format;
use serde::{Deserialize, Serialize};
use std::ops::Range;

const DAY: i64 = 24 * 3600;

/// One period's prices.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Candle {
    /// Start of the period, unix seconds.
    pub time: i64,
    /// First trade.
    pub open: f64,
    /// Highest trade.
    pub high: f64,
    /// Lowest trade.
    pub low: f64,
    /// Last trade.
    pub close: f64,
}

impl Candle {
    /// Closed at or above the open.
    pub fn is_rising(&self) -> bool {
        self.close >= self.open
    }

    /// The candle with a high and low that cover the open and close, or `None` when a
    /// price is not a number.
    fn usable(self) -> Option<Self> {
        let prices = [self.open, self.high, self.low, self.close];

        if !prices.iter().all(|price| price.is_finite()) {
            return None;
        }

        Some(Self {
            high: prices.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            low: prices.iter().copied().fold(f64::INFINITY, f64::min),
            ..self
        })
    }
}

/// Where one candle is drawn: fractions of the plot (y is 0 at the top).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandleBar {
    /// Centre of the candle's slot.
    pub x: f32,
    /// Top or bottom of the body.
    pub open: f32,
    /// The other end of the body.
    pub close: f32,
    /// Top of the wick.
    pub high: f32,
    /// Bottom of the wick.
    pub low: f32,
    /// Closed at or above the open (drawn in the rising colour).
    pub rising: bool,
}

/// Candles ready to draw, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candles {
    candles: Vec<Candle>,
    /// Lowest low and highest high.
    low: f64,
    high: f64,
    labels: Vec<AxisLabel>,
    /// The exchange's offset from UTC, so dates are local.
    utc_offset: i64,
}

impl Candles {
    /// Build from candles in any order. Candles with a price that is not a number are
    /// dropped, a repeated time keeps the later one, and only the most recent
    /// `max_points` are kept.
    pub fn build(candles: &[Candle], config: &ChartConfig) -> Result<Self, MarketError> {
        let mut usable: Vec<Candle> = candles.iter().filter_map(|c| c.usable()).collect();

        usable.sort_by_key(|candle| candle.time);
        // `dedup_by_key` keeps the first of a run; reversing keeps the last one sent.
        usable.reverse();
        usable.dedup_by_key(|candle| candle.time);
        usable.reverse();

        if usable.len() < 2 {
            return Err(MarketError::TooFewPoints(usable.len()));
        }

        let keep = usable.len().saturating_sub(config.max_points());
        let usable = usable.split_off(keep);

        let (mut low, mut high) = usable
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), candle| {
                (low.min(candle.low), high.max(candle.high))
            });

        if (high - low).abs() < f64::EPSILON {
            let pad = (high.abs() * 0.01).max(0.01);

            low -= pad;
            high += pad;
        }

        let labels = month_labels(&usable, config);

        Ok(Self {
            candles: usable,
            low,
            high,
            labels,
            utc_offset: config.utc_offset(),
        })
    }

    /// Number of candles (at least two).
    pub fn len(&self) -> usize {
        self.candles.len()
    }

    /// Always false: there are at least two candles.
    pub fn is_empty(&self) -> bool {
        self.candles.is_empty()
    }

    /// Lowest low on the vertical scale.
    pub fn low(&self) -> f64 {
        self.low
    }

    /// Highest high on the vertical scale.
    pub fn high(&self) -> f64 {
        self.high
    }

    /// Month labels, left to right.
    pub fn labels(&self) -> &[AxisLabel] {
        &self.labels
    }

    /// Candle `index`, oldest first.
    pub fn get(&self, index: usize) -> Option<&Candle> {
        self.candles.get(index)
    }

    /// Width of one candle's slot, as a fraction of the plot.
    pub fn slot(&self) -> f32 {
        1.0 / self.candles.len().max(1) as f32
    }

    /// Vertical position of `value`: 0 at the top (the high), 1 at the bottom (the low).
    pub fn y_of(&self, value: f64) -> f32 {
        (((self.high - value) / (self.high - self.low)) as f32).clamp(0.0, 1.0)
    }

    /// Centre of candle `index`'s slot, 0..1.
    pub fn x_of(&self, index: usize) -> f32 {
        (index as f32 + 0.5) * self.slot()
    }

    /// Every candle's position, oldest first.
    pub fn bars(&self) -> impl Iterator<Item = CandleBar> + '_ {
        self.candles
            .iter()
            .enumerate()
            .map(|(index, candle)| CandleBar {
                x: self.x_of(index),
                open: self.y_of(candle.open),
                close: self.y_of(candle.close),
                high: self.y_of(candle.high),
                low: self.y_of(candle.low),
                rising: candle.is_rising(),
            })
    }

    /// How many candles show at `progress` (0..1) of the draw-in.
    pub fn revealed(&self, progress: f32) -> usize {
        let shown = (self.candles.len() as f32 * progress.clamp(0.0, 1.0)).ceil() as usize;

        shown.min(self.candles.len())
    }

    /// The candle whose slot holds `x` (0..1 across the plot); the first or last when `x` is
    /// outside.
    pub fn nearest(&self, x: f32) -> Option<usize> {
        let last = self.candles.len().checked_sub(1)?;
        let slot = (x.max(0.0) / self.slot()).floor();

        Some((slot as usize).min(last))
    }

    /// Candles `range` (oldest first, cut to the candles there are) as a plot of their own,
    /// for zooming in: the scale fits them and the labels are redone. `max_labels` is as in
    /// [`ChartConfig::new`].
    pub fn window(&self, range: Range<usize>, max_labels: usize) -> Result<Self, MarketError> {
        let end = range.end.min(self.candles.len());
        let slice = self
            .candles
            .get(range.start.min(end)..end)
            .unwrap_or_default();
        let config = ChartConfig::new(slice.len().max(2), max_labels, self.utc_offset)?;

        Self::build(slice, &config)
    }

    /// The price at height `y` (0 at the top, 1 at the bottom), for the crosshair.
    pub fn price_at(&self, y: f32) -> f64 {
        self.high - f64::from(y.clamp(0.0, 1.0)) * (self.high - self.low)
    }

    /// `12 Oct 2026`: the local date of candle `index`.
    pub fn date_text(&self, index: usize) -> Option<String> {
        let candle = self.candles.get(index)?;
        let (year, month, day) = calendar::civil((candle.time + self.utc_offset).div_euclid(DAY));

        Some(format!("{day} {} {year}", calendar::month_name(month)))
    }

    /// `O 512.00  H 520.00  L 505.00  C 515.00`: candle `index`'s four prices.
    pub fn prices_text(&self, index: usize) -> Option<String> {
        let candle = self.candles.get(index)?;

        Some(format!(
            "O {}  H {}  L {}  C {}",
            format::price(candle.open),
            format::price(candle.high),
            format::price(candle.low),
            format::price(candle.close),
        ))
    }

    /// The text for candle `index` on one line:
    /// `12 Oct 2026 · O 512.00  H 520.00  L 505.00  C 515.00`.
    pub fn hover_text(&self, index: usize) -> Option<String> {
        Some(format!(
            "{} \u{b7} {}",
            self.date_text(index)?,
            self.prices_text(index)?
        ))
    }
}

/// A label at the first candle of each month (`Oct`, or `Jan 2027` when the year turns),
/// thinned to `max_labels`.
fn month_labels(candles: &[Candle], config: &ChartConfig) -> Vec<AxisLabel> {
    if config.max_labels() == 0 {
        return Vec::new();
    }

    let slot = 1.0 / candles.len().max(1) as f32;
    let months = candles.iter().map(|candle| {
        let (year, month, _) = calendar::civil((candle.time + config.utc_offset()).div_euclid(DAY));

        (year, month)
    });
    let mut previous: Option<(i64, u32)> = None;
    let mut starts = Vec::new();

    for (index, (year, month)) in months.enumerate() {
        // The first candle only counts when it really opens a month (it is rarely the 1st).
        let opens = match previous {
            Some(before) => before != (year, month),
            None => false,
        };

        if opens {
            let text = if month == 1 {
                format!("{} {year}", calendar::month_name(month))
            } else {
                calendar::month_name(month).to_owned()
            };

            starts.push(AxisLabel {
                at: (index as f32 + 0.5) * slot,
                text,
            });
        }

        previous = Some((year, month));
    }

    // A few weeks open at most one month: label days instead (`12 Oct`), evenly spread.
    if starts.len() < 2 {
        let stride = candles.len().div_ceil(config.max_labels()).max(1);

        return candles
            .iter()
            .enumerate()
            .skip(stride / 2)
            .step_by(stride)
            .map(|(index, candle)| {
                let (_, month, day) =
                    calendar::civil((candle.time + config.utc_offset()).div_euclid(DAY));

                AxisLabel {
                    at: (index as f32 + 0.5) * slot,
                    text: format!("{day} {}", calendar::month_name(month)),
                }
            })
            .collect();
    }

    let stride = starts.len().div_ceil(config.max_labels()).max(1);

    starts.into_iter().step_by(stride).collect()
}

// region:    --- Tests

#[cfg(test)]
#[path = "candles_tests.rs"]
mod tests;

// endregion: --- Tests
