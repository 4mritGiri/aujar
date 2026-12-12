//! Every NEPSE index for `nepse`: the NEPSE Index first (with today's graph), then the other
//! headline indices (Sensitive, Float, Sensitive Float) and the sector sub-indices.
//!
//! NEPSE moves an index's values between fields during the day. While the market trades,
//! `close` is the latest value and `previousClose` yesterday's close; after the close, until
//! NEPSE's end-of-day run, `close` still holds yesterday's close and `previousClose` today's.
//! Today's graph ends at the latest value, so whichever of the two is nearer its last point is
//! today's ([`Reading`]). The other indices come from the same run and are read the same way.

use super::{
    Page, SOURCE_LABEL, arrow_text, compact, field, norm, number_of, price_text, records, text,
};
use aujar_market::{MarketState, QuoteCard, SourceLink, Stat};
use serde_json::{Map, Value};

const NAME: &[&str] = &["index", "indexname", "name", "sectorname", "sector"];
const CLOSE: &[&str] = &["close", "closeprice"];
const PREVIOUS: &[&str] = &["previousclose", "previousdayclose"];
/// Where records without `close` keep their value (the sub-indices).
const CURRENT: &[&str] = &[
    "currentvalue",
    "indexvalue",
    "currentindex",
    "value",
    "lastvalue",
];
const HIGH: &[&str] = &["high", "highvalue", "dayhigh"];
const LOW: &[&str] = &["low", "lowvalue", "daylow"];
const MAIN_NAME: &str = "NEPSE Index";

/// Which of `close` and `previousClose` holds today's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Reading {
    /// As the names say: `close` is today's.
    #[default]
    AsLabelled,
    /// After the close, before NEPSE's end-of-day run: `previousClose` is today's.
    Swapped,
}

impl Reading {
    /// How to read `record`, given the last value of today's graph. Without the graph, or
    /// without both fields, the names are taken at their word.
    pub(super) fn of(record: &Map<String, Value>, latest: Option<f64>) -> Self {
        let (Some(latest), Some(close), Some(previous)) = (
            latest,
            number_of(record, CLOSE),
            number_of(record, PREVIOUS),
        ) else {
            return Self::AsLabelled;
        };

        if (previous - latest).abs() < (close - latest).abs() {
            Self::Swapped
        } else {
            Self::AsLabelled
        }
    }
}

/// One index, read.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct IndexQuote {
    pub name: String,
    pub current: f64,
    pub previous: Option<f64>,
    /// `(points, percent)`, signed.
    pub change: Option<(f64, f64)>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    /// 52-week `(low, high)`.
    pub year: Option<(f64, f64)>,
    pub turnover: Option<f64>,
    pub volume: Option<f64>,
    pub as_of: Option<String>,
}

/// Read one index record, or `None` when it has no value.
pub(super) fn read(record: &Map<String, Value>, reading: Reading) -> Option<IndexQuote> {
    let close = number_of(record, CLOSE);
    let labelled_previous = number_of(record, PREVIOUS);

    let (current, previous) = match (reading, close, labelled_previous) {
        (Reading::Swapped, Some(close), Some(previous)) => (previous, Some(close)),
        (_, Some(close), previous) => (close, previous),
        (_, None, previous) => (number_of(record, CURRENT)?, previous),
    };

    // The sign comes from the previous close: the API's own `change` can be an absolute amount.
    let change = match previous.filter(|previous| *previous != 0.0) {
        Some(previous) => {
            let delta = current - previous;

            Some((delta, delta / previous * 100.0))
        }
        None => match (
            number_of(record, &["change", "pointchange", "indexchange"]),
            number_of(
                record,
                &[
                    "percentagechange",
                    "perchange",
                    "percentchange",
                    "changepercent",
                ],
            ),
        ) {
            (Some(delta), Some(percent)) => Some((delta, percent)),
            (Some(delta), None) => {
                let base = current - delta;

                Some((
                    delta,
                    if base != 0.0 {
                        delta / base * 100.0
                    } else {
                        0.0
                    },
                ))
            }
            (None, Some(percent)) => Some((percent, percent)),
            (None, None) => None,
        },
    };

    Some(IndexQuote {
        name: field(record, NAME)
            .and_then(text)
            .unwrap_or_else(|| MAIN_NAME.to_owned()),
        current,
        previous,
        change,
        high: number_of(record, HIGH),
        low: number_of(record, LOW),
        year: number_of(record, &["fiftytwoweeklow"]).zip(number_of(record, &["fiftytwoweekhigh"])),
        turnover: number_of(record, &["turnover", "totalturnover"]),
        volume: number_of(record, &["volume", "totalvolume"]),
        as_of: field(
            record,
            &[
                "asofdate",
                "businessdate",
                "lastupdateddatetime",
                "generatedtime",
            ],
        )
        .and_then(text),
    })
}

fn is_main(record: &Map<String, Value>) -> bool {
    record
        .values()
        .filter_map(text)
        .any(|name| matches!(norm(&name).as_str(), "nepse" | "nepseindex"))
}

/// `banking-subindex`: an index name as part of a result id.
pub(super) fn slug(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// The page (title, lines and card) for one index. `main` is the NEPSE Index itself.
pub(super) fn page(quote: &IndexQuote, main: bool) -> Page {
    let range =
        |(low, high): (f64, f64)| format!("{} \u{2013} {}", price_text(low), price_text(high));
    let mut lines = Vec::new();
    let mut row = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            lines.push(format!("{label}|{value}"));
        }
    };

    row("Previous close", quote.previous.map(price_text));
    row("Day range", quote.low.zip(quote.high).map(range));
    row("52-week range", quote.year.map(range));
    row(
        "Turnover",
        quote.turnover.map(|value| format!("Rs {}", compact(value))),
    );
    row("Volume", quote.volume.map(compact));

    let stats = lines
        .iter()
        .filter_map(|line| line.split_once('|'))
        .map(|(label, value)| Stat::new(label, value))
        .collect();
    let name = if main { MAIN_NAME } else { quote.name.as_str() };

    let card = QuoteCard {
        as_of: quote.as_of.clone(),
        symbol: if main {
            "NEPSE".to_owned()
        } else {
            name.to_owned()
        },
        name: Some(if main { MAIN_NAME } else { "NEPSE index" }.to_owned()),
        exchange: Some("NEPSE".to_owned()),
        currency: None,
        price: quote.current,
        change: quote.change,
        state: MarketState::Unknown,
        day_high: quote.high,
        day_low: quote.low,
        stats,
        chart: None,
        candles: None,
        source: Some(SourceLink {
            label: SOURCE_LABEL.to_owned(),
        }),
        news: Vec::new(),
    };

    Page {
        title: format!("{name}  {}", price_text(quote.current)),
        subtitle: quote
            .change
            .map(|(delta, percent)| arrow_text(delta, percent))
            .unwrap_or_else(|| "Nepal Stock Exchange".to_owned()),
        lines,
        card: Some(Box::new(card)),
    }
}

/// The NEPSE Index's record in an index answer (which may list several indices), else the
/// first record.
fn main_record(value: &Value) -> Option<&Map<String, Value>> {
    let rows = records(value);

    rows.iter()
        .find(|row| is_main(row))
        .or_else(|| rows.first())
        .copied()
}

/// The NEPSE Index's page. `latest` is the last value of today's graph, when known.
pub(super) fn main_page(value: &Value, latest: Option<f64>) -> Result<Page, String> {
    let record = main_record(value)
        .ok_or_else(|| "the NEPSE service sent an unexpected answer".to_owned())?;
    let quote = read(record, Reading::of(record, latest))
        .ok_or_else(|| "the NEPSE service sent no index value".to_owned())?;

    Ok(page(&quote, true))
}

/// Every index: the NEPSE Index first, then the others in the index answer and the
/// sub-indices, by name. A sub-index answer that cannot be read leaves them out.
pub(super) fn pages(
    index: &Value,
    subindices: Option<&Value>,
    latest: Option<f64>,
) -> Result<Vec<Page>, String> {
    let record = main_record(index)
        .ok_or_else(|| "the NEPSE service sent an unexpected answer".to_owned())?;
    let reading = Reading::of(record, latest);
    let main =
        read(record, reading).ok_or_else(|| "the NEPSE service sent no index value".to_owned())?;

    let mut others: Vec<IndexQuote> = records(index)
        .into_iter()
        .chain(subindices.map(records).unwrap_or_default())
        .filter(|row| !std::ptr::eq(*row, record) && !is_main(row))
        .filter_map(|row| read(row, reading))
        .collect();

    others.sort_by(|a, b| a.name.cmp(&b.name));
    others.dedup_by(|a, b| norm(&a.name) == norm(&b.name));

    Ok(std::iter::once(page(&main, true))
        .chain(others.iter().map(|quote| page(quote, false)))
        .collect())
}

// region:    --- Tests

#[cfg(test)]
#[path = "indices_tests.rs"]
mod tests;

// endregion: --- Tests
