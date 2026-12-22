//! Stock quotes: `stock aapl`, `quote tsla`, `$nvda`, `msft stock`, `msft share price`.
//!
//! Quotes come from Yahoo Finance's public chart endpoint. It is unofficial and keyless, so it
//! can change or rate-limit without notice; failures are reported plainly instead of hidden.
//! Prices are delayed and for information only. The ticker symbol is sent only after you type
//! one of the trigger forms.

use crate::{
    model::{LaunchSpec, Provider, ResultKind, SearchResult},
    web::{self, Lookup, WebCache},
};
use aujar_market::{ChartConfig, MarketState, QuoteCard, SourceLink, Stat};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API: &str = "https://query1.finance.yahoo.com/v8/finance/chart/";
const TTL: Duration = Duration::from_secs(60);
/// The chart: today's prices every five minutes, thinned to this many points and labels.
const CHART_QUERY: &str = "range=1d&interval=5m&includePrePost=false";
const CHART_POINTS: usize = 240;
const CHART_LABELS: usize = 8;

#[derive(Debug, Clone, Default, PartialEq)]
struct Quote {
    symbol: String,
    name: Option<String>,
    currency: String,
    price: f64,
    previous_close: Option<f64>,
    day_high: Option<f64>,
    day_low: Option<f64>,
    volume: Option<f64>,
    year_high: Option<f64>,
    year_low: Option<f64>,
    exchange: Option<String>,
    /// The first price of the day.
    open: Option<f64>,
    /// `(unix seconds, price)` through the day.
    points: Vec<(i64, f64)>,
    /// The trading day the points belong to.
    session: Option<(i64, i64)>,
    /// Today's (or the next) regular session, to tell whether the market is open now.
    current_session: Option<(i64, i64)>,
    /// The exchange's offset from UTC, for chart labels.
    utc_offset: i64,
    /// When the price is from (unix seconds).
    market_time: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
enum Found {
    Quote(Box<Quote>),
    Unknown,
}

/// Ticker syntax: letters/digits with `.`, `-`, `=`, `^` (BRK-B, RELIANCE.NS, ^GSPC, EURUSD=X).
fn valid_symbol(symbol: &str) -> bool {
    (1..=12).contains(&symbol.len())
        && symbol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '=' | '^'))
        && symbol.chars().any(|c| c.is_ascii_alphabetic())
}

/// `stock aapl`, `$aapl`, `aapl stock price` -> `AAPL`.
fn parse_query(query: &str) -> Option<String> {
    let lower = query.trim().to_lowercase();

    let mut symbol = None;

    for prefix in [
        "stock price ",
        "stocks ",
        "stock ",
        "quote ",
        "ticker ",
        "share price ",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            symbol = Some(rest);
            break;
        }
    }

    if symbol.is_none() {
        // `$aapl` (but never `$50`, which is money).
        symbol = lower
            .strip_prefix('$')
            .filter(|rest| rest.chars().next().is_some_and(|c| c.is_ascii_alphabetic()));
    }

    if symbol.is_none() {
        for suffix in [" stock price", " share price", " stock", " quote"] {
            if let Some(rest) = lower.strip_suffix(suffix) {
                symbol = Some(rest);
                break;
            }
        }
    }

    let symbol = symbol?.trim().to_uppercase();

    valid_symbol(&symbol).then_some(symbol)
}

fn parse_quote(value: &serde_json::Value, requested: &str) -> Result<Found, String> {
    let chart = value
        .get("chart")
        .ok_or_else(|| "the quote service sent an unexpected answer".to_owned())?;

    if let Some(error) = chart.get("error").filter(|error| !error.is_null()) {
        let code = error
            .get("code")
            .and_then(|code| code.as_str())
            .unwrap_or("");

        return if code.eq_ignore_ascii_case("Not Found") {
            Ok(Found::Unknown)
        } else {
            Err("the quote service reported an error".to_owned())
        };
    }

    let first = chart
        .get("result")
        .and_then(|result| result.as_array())
        .and_then(|result| result.first());
    let meta = first
        .and_then(|first| first.get("meta"))
        .ok_or_else(|| "the quote service sent an unexpected answer".to_owned())?;

    let number = |key: &str| meta.get(key).and_then(|v| v.as_f64());
    let text = |key: &str| {
        meta.get(key)
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };

    let Some(price) = number("regularMarketPrice") else {
        return Ok(Found::Unknown);
    };

    Ok(Found::Quote(Box::new(Quote {
        symbol: text("symbol").unwrap_or_else(|| requested.to_owned()),
        name: text("longName").or_else(|| text("shortName")),
        currency: text("currency").unwrap_or_default(),
        price,
        previous_close: number("chartPreviousClose").or_else(|| number("previousClose")),
        day_high: number("regularMarketDayHigh"),
        day_low: number("regularMarketDayLow"),
        volume: number("regularMarketVolume"),
        year_high: number("fiftyTwoWeekHigh"),
        year_low: number("fiftyTwoWeekLow"),
        exchange: text("fullExchangeName").or_else(|| text("exchangeName")),
        open: series(first, "open")
            .into_iter()
            .map(|(_, value)| value)
            .next(),
        points: series(first, "close"),
        session: period(meta.pointer("/tradingPeriods/0/0")),
        current_session: period(meta.pointer("/currentTradingPeriod/regular")),
        utc_offset: meta.get("gmtoffset").and_then(|v| v.as_i64()).unwrap_or(0),
        market_time: meta.get("regularMarketTime").and_then(|v| v.as_i64()),
    })))
}

/// `{"start": .., "end": ..}` as a pair of unix seconds.
fn period(value: Option<&serde_json::Value>) -> Option<(i64, i64)> {
    let value = value?;

    Some((value.get("start")?.as_i64()?, value.get("end")?.as_i64()?))
}

/// `(timestamp, value)` pairs of one of the chart's quote series, skipping gaps (`null`).
fn series(result: Option<&serde_json::Value>, name: &str) -> Vec<(i64, f64)> {
    let Some(result) = result else {
        return Vec::new();
    };
    let times = result.get("timestamp").and_then(|v| v.as_array());
    let values = result
        .pointer("/indicators/quote/0")
        .and_then(|quote| quote.get(name))
        .and_then(|v| v.as_array());

    match (times, values) {
        (Some(times), Some(values)) => times
            .iter()
            .zip(values)
            .filter_map(|(time, value)| Some((time.as_i64()?, value.as_f64()?)))
            .collect(),
        _ => Vec::new(),
    }
}

fn fetch(symbol: &str) -> Result<Found, String> {
    let response = web::get(&format!("{API}{}?{CHART_QUERY}", web::url_encode(symbol)))?;

    match response.status {
        // Yahoo answers an unknown ticker with 404 and a JSON error body.
        200 | 404 => {
            let value: serde_json::Value = serde_json::from_str(&response.body)
                .map_err(|_| "the quote service sent unreadable data".to_owned())?;

            parse_quote(&value, symbol)
        }
        429 => Err("the quote service is rate limiting requests; try again in a minute".to_owned()),
        status => Err(format!("the quote service answered HTTP {status}")),
    }
}

/// `1234.5` -> `1,234.50`; small prices keep more decimals.
pub(crate) fn price_text(value: f64) -> String {
    aujar_market::format::price(value)
}

/// `1_250_000` -> `1.25M`.
pub(crate) fn compact(value: f64) -> String {
    aujar_market::format::compact(value)
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

/// The card the launcher draws: price and change, high and low, today's chart and the grid.
fn card_for(quote: &Quote, now: i64) -> QuoteCard {
    let chart = ChartConfig::new(CHART_POINTS, CHART_LABELS, quote.utc_offset)
        .and_then(|config| {
            aujar_market::Chart::build(&quote.points, quote.session, quote.previous_close, &config)
        })
        .inspect_err(|error| tracing::debug!(symbol = %quote.symbol, %error, "no chart"))
        .ok();
    let mut stats = Vec::new();
    let mut stat = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            stats.push(Stat::new(label, value));
        }
    };

    stat("Open", quote.open.map(price_text));
    stat("52W high", quote.year_high.map(price_text));
    stat("Vol", quote.volume.map(compact));
    stat("52W low", quote.year_low.map(price_text));
    stat("Prev close", quote.previous_close.map(price_text));
    stat("Exchange", quote.exchange.clone());

    QuoteCard {
        symbol: quote.symbol.clone(),
        name: quote.name.clone(),
        exchange: quote.exchange.clone(),
        currency: (!quote.currency.is_empty()).then(|| quote.currency.clone()),
        price: quote.price,
        change: aujar_market::format::change_from(quote.price, quote.previous_close),
        state: MarketState::at(now, quote.current_session),
        day_high: quote.day_high,
        day_low: quote.day_low,
        stats,
        chart,
        candles: None,
        source: Some(SourceLink {
            label: "See more on Yahoo Finance".to_owned(),
        }),
        as_of: quote
            .market_time
            .map(|time| aujar_market::format::local_time(time, quote.utc_offset)),
        news: Vec::new(),
    }
}

fn result_for(quote: &Quote, now: i64) -> SearchResult {
    let title = if quote.currency.is_empty() {
        format!("{}  {}", quote.symbol, price_text(quote.price))
    } else {
        format!(
            "{}  {} {}",
            quote.symbol,
            price_text(quote.price),
            quote.currency
        )
    };

    // The arrow is what the UI colours green or red.
    let change = quote
        .previous_close
        .filter(|previous| *previous != 0.0)
        .map(|previous| {
            let delta = quote.price - previous;
            let percent = delta / previous * 100.0;
            let arrow = if delta >= 0.0 { '\u{25b2}' } else { '\u{25bc}' };

            format!(
                "{arrow} {} ({:.2}%)",
                aujar_market::format::amount(delta.abs()),
                percent.abs()
            )
        });

    let mut subtitle = change.unwrap_or_else(|| "No change data".to_owned());

    if let Some(name) = &quote.name {
        subtitle.push_str(" \u{b7} ");
        subtitle.push_str(name);
    }

    let mut lines = Vec::new();
    let mut row = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            lines.push(format!("{label}|{value}"));
        }
    };

    row("Previous close", quote.previous_close.map(price_text));
    row(
        "Day range",
        quote
            .day_low
            .zip(quote.day_high)
            .map(|(low, high)| format!("{} \u{2013} {}", price_text(low), price_text(high))),
    );
    row(
        "52-week range",
        quote
            .year_low
            .zip(quote.year_high)
            .map(|(low, high)| format!("{} \u{2013} {}", price_text(low), price_text(high))),
    );
    row("Volume", quote.volume.map(compact));
    row("Exchange", quote.exchange.clone());

    SearchResult::new(
        format!("stock:{}", quote.symbol),
        title,
        ResultKind::Stock,
        1850,
    )
    .with_subtitle(subtitle)
    .with_detail(lines.join("\n"))
    .with_quote(card_for(quote, now))
}

pub struct StocksProvider {
    cache: WebCache<Found>,
}

impl StocksProvider {
    pub fn new() -> Self {
        Self {
            cache: WebCache::new(),
        }
    }
}

impl Default for StocksProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for StocksProvider {
    fn id(&self) -> &'static str {
        "stock"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        let Some(symbol) = parse_query(query) else {
            return Vec::new();
        };

        let what = format!("{symbol} quote");
        let owned = symbol.clone();

        match self.cache.get(&symbol, TTL, move || fetch(&owned)) {
            Lookup::Loading => vec![web::loading_result(&symbol, &what)],
            Lookup::Failed(reason) => vec![web::failure_result(&symbol, &what, &reason)],
            Lookup::Ready(Found::Unknown) => vec![
                SearchResult::new(
                    format!("notice:{symbol}"),
                    format!("No ticker called {symbol}"),
                    ResultKind::Notice,
                    1850,
                )
                .with_subtitle("Use the exchange suffix for non-US listings, e.g. RELIANCE.NS"),
            ],
            Lookup::Ready(Found::Quote(quote)) => vec![result_for(&quote, now_seconds())],
        }
    }

    fn resolve(&self, id: &str) -> Option<Result<LaunchSpec, String>> {
        let symbol = id.strip_prefix("stock:")?;

        if !valid_symbol(symbol) {
            return Some(Err("not a ticker symbol".to_owned()));
        }

        Some(Ok(LaunchSpec {
            title: symbol.to_owned(),
            program: aujar_config::platform::opener().to_owned(),
            args: vec![format!(
                "https://finance.yahoo.com/quote/{}",
                web::url_encode(symbol)
            )],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"chart":{"result":[{"meta":{
        "currency":"USD","symbol":"AAPL","fullExchangeName":"NasdaqGS",
        "longName":"Apple Inc.","regularMarketPrice":227.48,"chartPreviousClose":225.0,
        "regularMarketDayHigh":228.1,"regularMarketDayLow":224.9,"regularMarketVolume":48123456,
        "fiftyTwoWeekHigh":260.1,"fiftyTwoWeekLow":164.08}}],"error":null}}"#;

    #[test]
    fn recognises_trigger_forms() {
        assert_eq!(parse_query("stock aapl").as_deref(), Some("AAPL"));
        assert_eq!(parse_query("$tsla").as_deref(), Some("TSLA"));
        assert_eq!(parse_query("msft stock").as_deref(), Some("MSFT"));
        assert_eq!(parse_query("quote brk-b").as_deref(), Some("BRK-B"));
        assert_eq!(
            parse_query("stock reliance.ns").as_deref(),
            Some("RELIANCE.NS")
        );
        assert_eq!(parse_query("nvda share price").as_deref(), Some("NVDA"));
    }

    #[test]
    fn money_and_plain_words_are_not_tickers() {
        assert_eq!(parse_query("$50"), None);
        assert_eq!(parse_query("$50 in npr"), None);
        assert_eq!(parse_query("firefox"), None);
        assert_eq!(parse_query("stock"), None);
        assert_eq!(parse_query("stock 123"), None);
        assert_eq!(parse_query("stock a b"), None);
        assert_eq!(parse_query("stock ../x"), None);
    }

    #[test]
    fn builds_a_quote_with_a_coloured_arrow() {
        let value: serde_json::Value = serde_json::from_str(SAMPLE).unwrap();
        let Ok(Found::Quote(quote)) = parse_quote(&value, "AAPL") else {
            panic!("expected a quote");
        };

        let result = result_for(&quote, 0);

        assert_eq!(result.title, "AAPL  227.48 USD");
        assert!(
            result
                .subtitle
                .as_deref()
                .unwrap()
                .starts_with("\u{25b2} 2.48 (1.10%)")
        );
        assert!(result.subtitle.as_deref().unwrap().ends_with("Apple Inc."));

        let detail = result.detail.unwrap();

        assert!(detail.contains("Volume|48.12M"));
        assert!(detail.contains("Day range|224.90 \u{2013} 228.10"));
    }

    #[test]
    fn falling_prices_get_a_down_arrow() {
        let mut quote = Quote {
            symbol: "X".into(),
            name: None,
            currency: String::new(),
            price: 90.0,
            previous_close: Some(100.0),
            day_high: None,
            day_low: None,
            ..Quote::default()
        };

        assert!(
            result_for(&quote, 0)
                .subtitle
                .unwrap()
                .starts_with("\u{25bc} 10.00 (10.00%)")
        );

        quote.previous_close = None;

        assert_eq!(
            result_for(&quote, 0).subtitle.as_deref(),
            Some("No change data")
        );
    }

    #[test]
    fn unknown_tickers_and_service_errors_differ() {
        let unknown: serde_json::Value = serde_json::from_str(
            r#"{"chart":{"result":null,"error":{"code":"Not Found","description":"No data"}}}"#,
        )
        .unwrap();
        let broken: serde_json::Value =
            serde_json::from_str(r#"{"chart":{"result":null,"error":{"code":"Internal"}}}"#)
                .unwrap();

        assert_eq!(parse_quote(&unknown, "ZZZZ"), Ok(Found::Unknown));
        assert!(parse_quote(&broken, "ZZZZ").is_err());
        assert!(parse_quote(&serde_json::json!({}), "ZZZZ").is_err());
    }

    const INTRADAY: &str = r#"{"chart":{"result":[{"meta":{
        "currency":"USD","symbol":"AAPL","longName":"Apple Inc.","regularMarketPrice":155.15,
        "chartPreviousClose":159.54,"regularMarketDayHigh":161.0,"regularMarketDayLow":155.05,
        "gmtoffset":-14400,
        "currentTradingPeriod":{"regular":{"start":1000,"end":24400}},
        "tradingPeriods":[[{"start":1000,"end":24400}]]},
        "timestamp":[1000,1300,1600,1900],
        "indicators":{"quote":[{"open":[160.29,160.1,null,158.0],
                                "close":[160.2,null,158.4,155.15]}]}}],"error":null}}"#;

    #[test]
    fn intraday_answers_make_a_card_with_a_chart() {
        let value: serde_json::Value = serde_json::from_str(INTRADAY).unwrap();
        let Ok(Found::Quote(quote)) = parse_quote(&value, "AAPL") else {
            panic!("expected a quote");
        };
        let card = result_for(&quote, 2000).quote.unwrap();

        assert_eq!(card.change_text().as_deref(), Some("-4.39 (2.75%)"));
        assert_eq!(card.state, MarketState::Open);
        assert_eq!(card.stats[0], Stat::new("Open", "160.29"));
        // The null close is skipped; the chart ends early in the session.
        let chart = card.chart.unwrap();

        assert_eq!(chart.len(), 3);
        assert!(chart.points().last().unwrap().0 < 0.1);
        assert_eq!(
            result_for(&quote, 30_000).quote.unwrap().state,
            MarketState::Closed
        );
    }

    #[test]
    fn formats_numbers() {
        assert_eq!(price_text(1234567.891), "1,234,567.89");
        assert_eq!(price_text(0.12345), "0.1235");
        assert_eq!(compact(1_250_000.0), "1.25M");
        assert_eq!(compact(512.0), "512");
    }

    #[test]
    fn serves_cache_and_resolves_safely() {
        let provider = StocksProvider::new();
        let value: serde_json::Value = serde_json::from_str(SAMPLE).unwrap();

        provider
            .cache
            .insert("AAPL", parse_quote(&value, "AAPL").unwrap());

        assert_eq!(provider.search("stock aapl").len(), 1);

        let spec = provider.resolve("stock:AAPL").unwrap().unwrap();

        assert_eq!(spec.args, ["https://finance.yahoo.com/quote/AAPL"]);
        assert!(provider.resolve("stock:../../x").unwrap().is_err());
    }
}
