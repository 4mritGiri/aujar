//! Daily candles for a company card (`nepse nabil`): open, high, low and close per trading day
//! from the warehouse's OHLC history.
//!
//! The endpoint answers in the TradingView "UDF" shape:
//! `{"s": "ok", "t": [..], "o": [..], "h": [..], "l": [..], "c": [..], "v": [..]}`, with
//! `{"s": "no_data"}` when it has nothing. It is public, so the API key is not sent with it.

use super::{CHART_LABELS, NPT_OFFSET, num, web};
use aujar_market::{Candle, Candles, ChartConfig};
use serde_json::Value;

/// The warehouse's OHLC history (not under `/api/nepse`, which needs the key).
const OHLC: &str = "https://warehouse.fintechnepal.com.np/api/trading/ohlc/history/";
/// How far back to ask: a year, so the card can zoom out to 1Y (it opens on the last six
/// months).
const DAYS_BACK: i64 = 366;
/// Most candles kept: a year of NEPSE trading days (about 240) with room to spare.
const MAX_CANDLES: usize = 270;
const DAY: i64 = 24 * 3600;

/// The candles of a UDF answer. Rows with a missing or unreadable price are skipped; an
/// answer that is not `ok` has none.
pub(super) fn parse(value: &Value) -> Vec<Candle> {
    if value.get("s").and_then(Value::as_str) != Some("ok") {
        return Vec::new();
    }

    let column = |name: &str| -> &[Value] {
        value
            .get(name)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    let (times, opens, highs, lows, closes) = (
        column("t"),
        column("o"),
        column("h"),
        column("l"),
        column("c"),
    );

    (0..times.len())
        .filter_map(|index| {
            Some(Candle {
                time: num(times.get(index)?)? as i64,
                open: num(opens.get(index)?)?,
                high: num(highs.get(index)?)?,
                low: num(lows.get(index)?)?,
                close: num(closes.get(index)?)?,
            })
        })
        .collect()
}

/// The URL for `symbol`'s daily candles up to `now` (unix seconds).
pub(super) fn url(symbol: &str, now: i64) -> String {
    format!(
        "{OHLC}?symbol={}&resolution=D&from={}&to={now}",
        web::url_encode(symbol),
        now - DAYS_BACK * DAY,
    )
}

/// Fetch and build `symbol`'s candles.
pub(super) fn fetch(symbol: &str, now: i64) -> Result<Candles, String> {
    let value = web::get_json(&url(symbol, now))?;
    let config = ChartConfig::new(MAX_CANDLES, CHART_LABELS, NPT_OFFSET)
        .map_err(|error| error.to_string())?;

    Candles::build(&parse(&value), &config).map_err(|error| error.to_string())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_udf_columns() {
        let answer = json!({
            "s": "ok",
            "t": [1_786_665_600, 1_786_924_800, 1_787_011_200],
            "o": [510.0, "512.5", 520.0],
            "h": [515.0, 521.0, null],
            "l": [505.0, 509.0, 515.0],
            "c": [512.0, 519.9, 516.0],
            "v": [1000, 2000, 3000]
        });
        let candles = parse(&answer);

        // The third row has no high: skipped.
        assert_eq!(candles.len(), 2);
        assert_eq!(
            candles[1],
            Candle {
                time: 1_786_924_800,
                open: 512.5,
                high: 521.0,
                low: 509.0,
                close: 519.9,
            }
        );
    }

    #[test]
    fn no_data_and_errors_have_no_candles() {
        assert!(parse(&json!({"s": "no_data"})).is_empty());
        assert!(parse(&json!({"s": "error", "errmsg": "Missing symbol"})).is_empty());
        assert!(parse(&json!({"s": "ok"})).is_empty());
    }

    #[test]
    fn asks_for_a_year_of_daily_bars() {
        assert_eq!(
            url("NABIL", 1_800_000_000),
            format!(
                "{OHLC}?symbol=NABIL&resolution=D&from={}&to=1800000000",
                1_800_000_000 - 366 * DAY
            )
        );
        // Whatever is typed is encoded, never spliced into the query.
        assert!(url("A&B", 0).contains("symbol=A%26B&"));
    }
}

// endregion: --- Tests
