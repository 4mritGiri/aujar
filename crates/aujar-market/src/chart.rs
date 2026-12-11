//! The intraday chart: a price series placed on a 0..1 × 0..1 plane, with hour labels, and
//! what to show for the point under the pointer.

use crate::calendar;
use crate::error::MarketError;
use crate::format;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Most points a chart keeps (the UI draws a line through each).
const MAX_POINTS: usize = 1000;
/// Most time labels under a chart.
const MAX_LABELS: usize = 12;
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// Longer than this, the labels are days of the month instead of hours.
const HOURLY_UP_TO: i64 = 36 * HOUR;

/// How a chart is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartConfig {
    max_points: usize,
    max_labels: usize,
    utc_offset: i64,
}

impl ChartConfig {
    /// `max_points` is 2..=1000, `max_labels` 0..=12, and `utc_offset_seconds` the exchange's
    /// offset from UTC (labels are in the exchange's local time), within ±14 hours.
    pub fn new(
        max_points: usize,
        max_labels: usize,
        utc_offset_seconds: i64,
    ) -> Result<Self, MarketError> {
        if !(2..=MAX_POINTS).contains(&max_points) {
            return Err(invalid(
                "max_points",
                format!("{max_points} is not within 2..={MAX_POINTS}"),
            ));
        }

        if max_labels > MAX_LABELS {
            return Err(invalid(
                "max_labels",
                format!("{max_labels} is over {MAX_LABELS}"),
            ));
        }

        if utc_offset_seconds.abs() > 14 * HOUR {
            return Err(invalid(
                "utc_offset_seconds",
                format!("{utc_offset_seconds} is over 14 hours"),
            ));
        }

        Ok(Self {
            max_points,
            max_labels,
            utc_offset: utc_offset_seconds,
        })
    }

    /// Most points (or candles) kept.
    pub(crate) fn max_points(&self) -> usize {
        self.max_points
    }

    /// Most labels under the plot.
    pub(crate) fn max_labels(&self) -> usize {
        self.max_labels
    }

    /// The exchange's offset from UTC, in seconds.
    pub(crate) fn utc_offset(&self) -> i64 {
        self.utc_offset
    }
}

fn invalid(field: &'static str, reason: String) -> MarketError {
    MarketError::InvalidConfig { field, reason }
}

/// A label under the chart at `at` (0 = left edge, 1 = right edge).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisLabel {
    /// Horizontal position, 0..1.
    pub at: f32,
    /// `10`, `14`, or a day of the month for longer charts.
    pub text: String,
}

/// A price series ready to draw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    /// Horizontal position of each point, 0..1, increasing.
    xs: Vec<f32>,
    /// Price of each point.
    values: Vec<f64>,
    /// Lowest and highest value drawn (prices and the baseline).
    low: f64,
    high: f64,
    /// The previous close, drawn as a reference line.
    baseline: Option<f64>,
    labels: Vec<AxisLabel>,
    /// Unix seconds of each point, for the hover text. Older daemons omit it.
    #[serde(default)]
    times: Vec<i64>,
    /// The exchange's offset from UTC, so hover times are local. Older daemons omit it.
    #[serde(default)]
    utc_offset: i64,
}

impl Chart {
    /// Build a chart from `(unix seconds, price)` points. `session` is the trading day
    /// (`start`, `end`) when known, so a chart during the day ends where the day has got to;
    /// otherwise the points span the full width. Non-finite prices are dropped.
    pub fn build(
        points: &[(i64, f64)],
        session: Option<(i64, i64)>,
        baseline: Option<f64>,
        config: &ChartConfig,
    ) -> Result<Self, MarketError> {
        let mut usable: Vec<(i64, f64)> = points
            .iter()
            .copied()
            .filter(|(_, value)| value.is_finite())
            .collect();

        usable.sort_by_key(|(time, _)| *time);
        usable.dedup_by_key(|(time, _)| *time);

        if usable.len() < 2 {
            return Err(MarketError::TooFewPoints(usable.len()));
        }

        let usable = downsample(&usable, config.max_points);
        let first = usable[0].0;
        let last = usable[usable.len() - 1].0;
        let (start, end) = session
            .filter(|(start, end)| start < end && *start <= first && last <= *end)
            .unwrap_or((first, last));
        let span = (end - start) as f64;
        let baseline = baseline.filter(|value| value.is_finite());

        let (mut low, mut high) = usable
            .iter()
            .map(|(_, value)| *value)
            .chain(baseline)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                (low.min(value), high.max(value))
            });

        if (high - low).abs() < f64::EPSILON {
            let pad = (high.abs() * 0.01).max(0.01);

            low -= pad;
            high += pad;
        }

        Ok(Self {
            xs: usable
                .iter()
                .map(|(time, _)| ((*time - start) as f64 / span) as f32)
                .collect(),
            values: usable.iter().map(|(_, value)| *value).collect(),
            low,
            high,
            baseline,
            labels: labels(start, end, config),
            times: usable.iter().map(|(time, _)| *time).collect(),
            utc_offset: config.utc_offset,
        })
    }

    /// Number of points.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Always false: a chart has at least two points.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Lowest value on the vertical scale.
    pub fn low(&self) -> f64 {
        self.low
    }

    /// Highest value on the vertical scale.
    pub fn high(&self) -> f64 {
        self.high
    }

    /// The previous close, when drawn.
    pub fn baseline(&self) -> Option<f64> {
        self.baseline
    }

    /// Time labels, left to right.
    pub fn labels(&self) -> &[AxisLabel] {
        &self.labels
    }

    /// Vertical position of `value`: 0 at the top (the high), 1 at the bottom (the low).
    pub fn y_of(&self, value: f64) -> f32 {
        (((self.high - value) / (self.high - self.low)) as f32).clamp(0.0, 1.0)
    }

    /// Every point as `(x, y)` fractions of the plot, left to right.
    pub fn points(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.xs
            .iter()
            .zip(&self.values)
            .map(|(x, value)| (*x, self.y_of(*value)))
    }

    /// The first `progress` (0..1) of the line, for drawing it in. The last point is
    /// interpolated so the line grows smoothly.
    pub fn revealed(&self, progress: f32) -> Vec<(f32, f32)> {
        let progress = progress.clamp(0.0, 1.0);
        let limit = self.xs.last().copied().unwrap_or(1.0) * progress;
        let mut out = Vec::new();
        let mut previous: Option<(f32, f32)> = None;

        for point in self.points() {
            if point.0 <= limit {
                out.push(point);
                previous = Some(point);
                continue;
            }

            if let Some(before) = previous.filter(|before| limit > before.0) {
                let width = point.0 - before.0;
                let t = if width > 0.0 {
                    (limit - before.0) / width
                } else {
                    0.0
                };

                out.push((limit, before.1 + (point.1 - before.1) * t));
            }

            break;
        }

        out
    }

    /// The point nearest to `x` (0..1 across the plot): its index.
    pub fn nearest(&self, x: f32) -> Option<usize> {
        let after = self.xs.partition_point(|point| *point < x);
        let before = after.checked_sub(1);

        match (before, (after < self.xs.len()).then_some(after)) {
            (Some(before), Some(after)) => {
                if x - self.xs[before] <= self.xs[after] - x {
                    Some(before)
                } else {
                    Some(after)
                }
            }
            (before, after) => before.or(after),
        }
    }

    /// Points `range` (cut to the points there are) as a chart of their own, for zooming in:
    /// spread across the width, the scale fitting them, without the previous-close line
    /// (it would squash a close-up). Needs the point times, which older daemons omit.
    pub fn window(&self, range: Range<usize>, max_labels: usize) -> Result<Self, MarketError> {
        if self.times.len() != self.values.len() {
            return Err(MarketError::TooFewPoints(0));
        }

        let end = range.end.min(self.times.len());
        let start = range.start.min(end);
        let points: Vec<(i64, f64)> = self.times[start..end]
            .iter()
            .copied()
            .zip(self.values[start..end].iter().copied())
            .collect();
        let config = ChartConfig::new(points.len().max(2), max_labels, self.utc_offset)?;

        Self::build(&points, None, None, &config)
    }

    /// The price at height `y` (0 at the top, 1 at the bottom), for the crosshair.
    pub fn value_at(&self, y: f32) -> f64 {
        self.high - f64::from(y.clamp(0.0, 1.0)) * (self.high - self.low)
    }

    /// Point `index` as `(x, y)` fractions of the plot.
    pub fn point(&self, index: usize) -> Option<(f32, f32)> {
        Some((*self.xs.get(index)?, self.y_of(*self.values.get(index)?)))
    }

    /// The price of point `index`.
    pub fn value(&self, index: usize) -> Option<f64> {
        self.values.get(index).copied()
    }

    /// When point `index` was, in the exchange's time: `13:45` for a day's chart, `12 Oct`
    /// for a longer one. `None` when the daemon sent no times.
    pub fn time_text(&self, index: usize) -> Option<String> {
        let time = *self.times.get(index)?;
        let local = time + self.utc_offset;
        let span = self.times.last()? - self.times.first()?;

        Some(if span <= HOURLY_UP_TO {
            let minutes = local.rem_euclid(DAY) / 60;

            format!("{:02}:{:02}", minutes / 60, minutes % 60)
        } else {
            let (_, month, day) = calendar::civil(local.div_euclid(DAY));

            format!("{day} {}", calendar::month_name(month))
        })
    }

    /// The line over the plot for point `index`: `13:45 · 2,621.29`, or the price alone
    /// when the time is not known.
    pub fn hover_text(&self, index: usize) -> Option<String> {
        let price = format::price(self.value(index)?);

        Some(match self.time_text(index) {
            Some(time) => format!("{time} \u{b7} {price}"),
            None => price,
        })
    }
}

/// At most `max` points, keeping the first and the last.
fn downsample(points: &[(i64, f64)], max: usize) -> Vec<(i64, f64)> {
    if points.len() <= max {
        return points.to_vec();
    }

    tracing::debug!(from = points.len(), to = max, "chart thinned");

    let step = (points.len() - 1) as f64 / (max - 1) as f64;

    (0..max)
        .map(|index| points[((index as f64 * step).round() as usize).min(points.len() - 1)])
        .collect()
}

/// Labels at whole hours (or days for longer charts), thinned to `max_labels`.
fn labels(start: i64, end: i64, config: &ChartConfig) -> Vec<AxisLabel> {
    if config.max_labels == 0 || end <= start {
        return Vec::new();
    }

    let unit = if end - start <= HOURLY_UP_TO {
        HOUR
    } else {
        DAY
    };
    let local_start = start + config.utc_offset;
    let first = (local_start.div_euclid(unit) + 1) * unit;
    let ticks: Vec<i64> = (0..)
        .map(|n| first + n * unit)
        .take_while(|local| local - config.utc_offset <= end)
        .collect();
    let stride = ticks.len().div_ceil(config.max_labels).max(1);

    ticks
        .iter()
        .step_by(stride)
        .map(|local| {
            let at = ((local - config.utc_offset - start) as f64 / (end - start) as f64) as f32;
            let text = if unit == HOUR {
                format!("{}", local.rem_euclid(DAY) / HOUR)
            } else {
                calendar::civil(local.div_euclid(DAY)).2.to_string()
            };

            AxisLabel { at, text }
        })
        .collect()
}

// region:    --- Tests

#[cfg(test)]
#[path = "chart_tests.rs"]
mod tests;

// endregion: --- Tests
