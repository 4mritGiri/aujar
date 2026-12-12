//! Look-ahead previews: while a suggestion (`weather Pokhara`) is selected, its query is
//! searched in the background and the first card it finds (weather, quote) is shown in the
//! preview pane, so moving through suggestions previews each place without opening it.
//!
//! This module keeps the answers, keyed by query, oldest dropped first. It has no window and
//! no I/O: the launcher sends the requests and hands the answers in.

use aujar_ipc::SearchHit;
use std::collections::VecDeque;

/// What is known about a query's preview.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Peek {
    /// Asked; the answer (or the lookup behind it) is still coming.
    Pending,
    /// The card to show.
    Ready(Box<SearchHit>),
    /// The query has nothing to preview.
    Nothing,
    /// The lookup failed (`Couldn't look up ... - The server did not answer in time`).
    /// Selecting the suggestion again asks again.
    Failed(String),
}

/// What to do after an answer arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The daemon is still fetching: ask again shortly.
    AskAgain,
    /// Settled (a card, or nothing to show).
    Done,
}

/// Whether a hit is drawn as a rich card in the preview pane.
fn is_card(hit: &SearchHit) -> bool {
    hit.weather.is_some() || hit.quote.is_some()
}

/// Answers by query, newest last.
#[derive(Debug)]
pub(crate) struct Lookahead {
    entries: VecDeque<(String, Peek)>,
    capacity: usize,
}

impl Lookahead {
    /// Keep at most `capacity` queries (at least one).
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    /// What is known about `query`.
    pub(crate) fn get(&self, query: &str) -> Option<&Peek> {
        self.entries
            .iter()
            .find(|(have, _)| have == query)
            .map(|(_, peek)| peek)
    }

    /// Note that `query` is being asked. Returns `false` when it already is, or is known
    /// (a failed lookup is asked again).
    pub(crate) fn begin(&mut self, query: &str) -> bool {
        if self
            .get(query)
            .is_some_and(|peek| !matches!(peek, Peek::Failed(_)))
        {
            return false;
        }

        self.set(query, Peek::Pending);
        true
    }

    /// Take an answer for `query`: the first card, or nothing; or wait while it loads.
    pub(crate) fn finish(&mut self, query: &str, results: &[SearchHit]) -> Outcome {
        if let Some(card) = results.iter().find(|hit| is_card(hit)) {
            self.set(query, Peek::Ready(Box::new(card.clone())));
            return Outcome::Done;
        }

        if results.iter().any(|hit| hit.kind == "loading") {
            self.set(query, Peek::Pending);
            return Outcome::AskAgain;
        }

        // A notice in place of the card says why the lookup failed.
        let peek = match results.iter().find(|hit| hit.kind == "notice") {
            Some(notice) => Peek::Failed(
                notice
                    .subtitle
                    .clone()
                    .unwrap_or_else(|| notice.title.clone()),
            ),
            None => Peek::Nothing,
        };

        self.set(query, peek);
        Outcome::Done
    }

    /// Forget `query` (its request was dropped), so selecting it again asks again.
    pub(crate) fn forget(&mut self, query: &str) {
        self.entries.retain(|(have, _)| have != query);
    }

    /// Forget everything (a setting such as the units changed the answers).
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    fn set(&mut self, query: &str, peek: Peek) {
        self.forget(query);
        self.entries.push_back((query.to_owned(), peek));

        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(kind: &str) -> SearchHit {
        SearchHit {
            id: format!("{kind}:x"),
            title: "x".into(),
            subtitle: None,
            kind: kind.into(),
            score: 1,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        }
    }

    fn quote_hit() -> SearchHit {
        SearchHit {
            quote: Some(Box::new(aujar_market::QuoteCard {
                symbol: "X".into(),
                name: None,
                exchange: None,
                currency: None,
                price: 1.0,
                change: None,
                state: aujar_market::MarketState::Unknown,
                day_high: None,
                day_low: None,
                stats: Vec::new(),
                chart: None,
                candles: None,
                source: None,
                as_of: None,
                news: Vec::new(),
            })),
            ..hit("stock")
        }
    }

    #[test]
    fn asks_once_per_query() {
        let mut lookahead = Lookahead::new(4);

        assert!(lookahead.begin("weather a"));
        assert!(!lookahead.begin("weather a"));
        assert_eq!(lookahead.get("weather a"), Some(&Peek::Pending));
    }

    #[test]
    fn waits_while_loading_then_keeps_the_card() {
        let mut lookahead = Lookahead::new(4);

        lookahead.begin("q");
        assert_eq!(lookahead.finish("q", &[hit("loading")]), Outcome::AskAgain);
        assert_eq!(
            lookahead.finish("q", &[hit("web"), quote_hit()]),
            Outcome::Done
        );
        assert!(matches!(lookahead.get("q"), Some(Peek::Ready(card)) if card.kind == "stock"));
    }

    #[test]
    fn no_card_means_nothing_to_show() {
        let mut lookahead = Lookahead::new(4);

        assert_eq!(lookahead.finish("q", &[hit("web")]), Outcome::Done);
        assert_eq!(lookahead.get("q"), Some(&Peek::Nothing));
    }

    #[test]
    fn failures_are_shown_and_asked_again() {
        let mut lookahead = Lookahead::new(4);
        let notice = SearchHit {
            subtitle: Some("The server did not answer in time".into()),
            ..hit("notice")
        };

        lookahead.begin("q");
        lookahead.finish("q", &[notice]);
        assert_eq!(
            lookahead.get("q"),
            Some(&Peek::Failed("The server did not answer in time".into()))
        );
        assert!(lookahead.begin("q"));
        assert_eq!(lookahead.get("q"), Some(&Peek::Pending));
    }

    #[test]
    fn oldest_answers_go_first_and_forgotten_ones_are_asked_again() {
        let mut lookahead = Lookahead::new(2);

        for query in ["a", "b", "c"] {
            lookahead.finish(query, &[]);
        }

        assert_eq!(lookahead.get("a"), None);
        assert!(lookahead.get("c").is_some());

        lookahead.forget("c");
        assert!(lookahead.begin("c"));

        lookahead.clear();
        assert_eq!(lookahead.get("b"), None);
    }
}
