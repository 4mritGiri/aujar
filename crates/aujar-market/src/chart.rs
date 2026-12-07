//! The intraday chart: a price series placed on a 0..1 × 0..1 plane, with hour labels.

use crate::error::MarketError;
use serde::{Deserialize, Serialize};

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
                day_of_month(local.div_euclid(DAY)).to_string()
            };

            AxisLabel { at, text }
        })
        .collect()
}

/// Day of the month for days since 1970-01-01 (civil-from-days).
fn day_of_month(days: i64) -> u32 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;

    (doy - (153 * mp + 2) / 5 + 1) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-10-12 09:30 New York (UTC-4) in unix seconds.
    const OPEN: i64 = 1_791_811_800;
    const CLOSE: i64 = OPEN + 6 * HOUR + 1800;
    const NEW_YORK: i64 = -4 * HOUR;

    fn config() -> Result<ChartConfig, MarketError> {
        ChartConfig::new(200, 8, NEW_YORK)
    }

    fn series(count: i64, every: i64) -> Vec<(i64, f64)> {
        (0..count)
            .map(|i| (OPEN + i * every, 100.0 + (i % 7) as f64))
            .collect()
    }

    #[test]
    fn config_is_validated() {
        assert!(ChartConfig::new(1, 8, 0).is_err());
        assert!(ChartConfig::new(200, 13, 0).is_err());
        assert!(ChartConfig::new(200, 8, 15 * HOUR).is_err());
    }

    #[test]
    fn needs_two_usable_points() -> Result<(), MarketError> {
        let config = config()?;

        assert_eq!(
            Chart::build(&[(OPEN, 1.0), (OPEN + 60, f64::NAN)], None, None, &config),
            Err(MarketError::TooFewPoints(1))
        );

        Ok(())
    }

    #[test]
    fn a_session_leaves_room_for_the_rest_of_the_day() -> Result<(), MarketError> {
        let points = series(13, 15 * 60); // the first three hours
        let chart = Chart::build(&points, Some((OPEN, CLOSE)), Some(99.0), &config()?)?;
        let last = chart.points().last().map(|(x, _)| x).unwrap_or(1.0);

        assert!(last < 0.5, "{last}");
        assert_eq!(chart.low(), 99.0);
        assert_eq!(chart.y_of(chart.high()), 0.0);
        assert_eq!(chart.y_of(chart.low()), 1.0);

        Ok(())
    }

    #[test]
    fn hour_labels_are_local_time() -> Result<(), MarketError> {
        let points = series(27, 15 * 60);
        let chart = Chart::build(&points, Some((OPEN, CLOSE)), None, &config()?)?;
        let texts: Vec<&str> = chart
            .labels()
            .iter()
            .map(|label| label.text.as_str())
            .collect();

        assert_eq!(texts, ["10", "11", "12", "13", "14", "15", "16"]);
        assert!(
            chart
                .labels()
                .iter()
                .all(|label| (0.0..=1.0).contains(&label.at))
        );

        Ok(())
    }

    #[test]
    fn long_series_are_thinned() -> Result<(), MarketError> {
        let small = ChartConfig::new(50, 3, 0)?;
        let chart = Chart::build(&series(400, 60), None, None, &small)?;

        assert_eq!(chart.len(), 50);
        assert!(chart.labels().len() <= 3);

        Ok(())
    }

    #[test]
    fn flat_series_still_have_a_range() -> Result<(), MarketError> {
        let chart = Chart::build(&[(OPEN, 5.0), (OPEN + 60, 5.0)], None, None, &config()?)?;

        assert!(chart.high() > chart.low());

        Ok(())
    }

    #[test]
    fn the_line_draws_in() -> Result<(), MarketError> {
        let chart = Chart::build(&series(10, 60), None, None, &config()?)?;

        assert!(chart.revealed(0.0).len() <= 1);
        assert_eq!(chart.revealed(1.0).len(), chart.len());

        let half = chart.revealed(0.5);

        assert!(half.last().is_some_and(|(x, _)| (*x - 0.5).abs() < 1e-4));

        Ok(())
    }

    #[test]
    fn days_of_the_month() {
        // 2026-10-12 is 20738 days after 1970-01-01.
        assert_eq!(day_of_month(20_738), 12);
        assert_eq!(day_of_month(0), 1);
    }
}
