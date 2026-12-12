//! The quote card the launcher shows for one stock or index.

use crate::candles::Candles;
use crate::chart::Chart;
use crate::format;
use serde::{Deserialize, Serialize};

/// Whether the exchange is trading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarketState {
    /// Trading now.
    Open,
    /// Closed; the price is the last close.
    Closed,
    /// Not known.
    #[default]
    Unknown,
}

impl MarketState {
    /// `Market open`, `Closed`, or nothing.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "Market open",
            Self::Closed => "Closed",
            Self::Unknown => "",
        }
    }

    /// Open when `now` is inside the trading `session` (unix seconds), closed outside it.
    pub fn at(now: i64, session: Option<(i64, i64)>) -> Self {
        match session {
            Some((start, end)) if start < end => {
                if (start..end).contains(&now) {
                    Self::Open
                } else {
                    Self::Closed
                }
            }
            _ => Self::Unknown,
        }
    }
}

/// One labelled figure in the grid under the chart (`OPEN 160.29`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stat {
    /// `Open`, `52W high`, `P/E`, ...
    pub label: String,
    /// Already formatted.
    pub value: String,
}

impl Stat {
    /// A stat from a label and a formatted value.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

/// The "See more on ..." line; Enter (or a click) opens the result's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLink {
    /// `See more on Yahoo Finance`.
    pub label: String,
}

/// One company news headline under the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewsItem {
    /// `Regarding the AGM, Appointment of Directors ...`.
    pub headline: String,
    /// When it was published, `2026-10-12`, if the source says.
    pub date: Option<String>,
    /// What kind of news (`AGM`, `Dividend`, `Others`), if the source says.
    pub kind: Option<String>,
    /// More than the headline says, as plain text; `None` when it only repeats it.
    #[serde(default)]
    pub body: Option<String>,
    /// The official document (a PDF), an `https` address.
    #[serde(default)]
    pub document: Option<String>,
    /// A book close notice's figures: `10% cash · 5% bonus · book close 2024-11-25`.
    #[serde(default)]
    pub dividend: Option<String>,
}

impl NewsItem {
    /// `2026-10-12 · AGM`: what goes under the headline (empty when nothing is known).
    pub fn meta_text(&self) -> String {
        [self.date.as_deref(), self.kind.as_deref()]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    }
}

/// Everything the launcher shows for one quote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuoteCard {
    /// `AAPL`, `NABIL`, `NEPSE`.
    pub symbol: String,
    /// `Apple Inc.`
    pub name: Option<String>,
    /// `NasdaqGS`, `NEPSE`.
    pub exchange: Option<String>,
    /// `USD`, `Rs`; shown beside the price.
    pub currency: Option<String>,
    /// Last price.
    pub price: f64,
    /// Rise since the previous close and its percent.
    pub change: Option<(f64, f64)>,
    /// Trading now or not.
    pub state: MarketState,
    /// Today's high.
    pub day_high: Option<f64>,
    /// Today's low.
    pub day_low: Option<f64>,
    /// The grid under the chart, read left to right in two columns.
    pub stats: Vec<Stat>,
    /// Today's prices, when the source has them.
    pub chart: Option<Chart>,
    /// Daily candles (open, high, low, close), when the source has them. Older daemons omit
    /// it.
    #[serde(default)]
    pub candles: Option<Candles>,
    /// Where Enter goes.
    pub source: Option<SourceLink>,
    /// When the prices are from, as the source gave it (`2026-12-07`, `2026-12-07T14:32:05`);
    /// shown as "As of ..." or "Business date ...". Older daemons omit it.
    #[serde(default)]
    pub as_of: Option<String>,
    /// The company's latest news, newest first. Older daemons omit it.
    #[serde(default)]
    pub news: Vec<NewsItem>,
}

impl QuoteCard {
    /// `155.15`.
    pub fn price_text(&self) -> String {
        format::price(self.price)
    }

    /// `-4.39 (2.75%)`, or `None` without a previous close.
    pub fn change_text(&self) -> Option<String> {
        self.change
            .map(|(delta, percent)| format::change(delta, percent))
    }

    /// Whether the price is at or above the previous close (unknown counts as up).
    pub fn is_up(&self) -> bool {
        self.change.is_none_or(|(delta, _)| delta >= 0.0)
    }

    /// `As of 2026-12-07 14:32` or `Business date 2026-12-07`, when the time is known.
    pub fn as_of_text(&self) -> Option<String> {
        self.as_of.as_deref().and_then(format::as_of)
    }

    /// `High: 161.00` and `Low: 155.05` lines for the header.
    pub fn range_lines(&self) -> Vec<String> {
        [("High", self.day_high), ("Low", self.day_low)]
            .into_iter()
            .filter_map(|(label, value)| {
                value.map(|value| format!("{label}: {}", format::price(value)))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> QuoteCard {
        QuoteCard {
            symbol: "AAPL".into(),
            name: Some("Apple Inc.".into()),
            exchange: None,
            currency: Some("USD".into()),
            price: 155.15,
            change: format::change_from(155.15, Some(159.54)),
            state: MarketState::Closed,
            day_high: Some(161.0),
            day_low: None,
            stats: Vec::new(),
            chart: None,
            candles: None,
            source: None,
            as_of: Some("2026-12-07T14:32:05.123".into()),
            news: Vec::new(),
        }
    }

    #[test]
    fn header_texts() {
        let card = card();

        assert_eq!(card.price_text(), "155.15");
        assert_eq!(card.change_text().as_deref(), Some("-4.39 (2.75%)"));
        assert!(!card.is_up());
        assert_eq!(card.range_lines(), ["High: 161.00"]);
        assert_eq!(card.as_of_text().as_deref(), Some("As of 2026-12-07 14:32"));
    }

    #[test]
    fn market_state_follows_the_session() {
        assert_eq!(MarketState::at(50, Some((0, 100))), MarketState::Open);
        assert_eq!(MarketState::at(100, Some((0, 100))), MarketState::Closed);
        assert_eq!(MarketState::at(50, None), MarketState::Unknown);
        assert_eq!(MarketState::Unknown.label(), "");
    }
}
