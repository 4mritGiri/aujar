//! Long listings load as you scroll: a folder (`in:…`), the Files view or the Applications list
//! asks the daemon for its first page, and for a bigger one whenever the list is scrolled (or
//! the selection moved) near its end, keeping the scroll position and the selection.

use super::LauncherView;
use crate::bridge::UiRequest;
use gpui::px;

/// Rows a listing asks for first, and how many more each time it nears its end.
pub const PAGE: usize = 100;

/// The most rows one listing grows to (the daemon allows as many).
pub const MAX_ROWS: usize = aujar_ipc::MAX_SEARCH_LIMIT;

/// Results asked for an ordinary search: the UI caps each section itself.
const SEARCH_LIMIT: usize = 40;

/// Load more when the list is scrolled this close to its end...
const NEAR_END_PX: f32 = 480.0;
/// ...or the selection is this many rows from it.
const NEAR_END_ROWS: usize = 10;

/// Whether `query` lists something (a folder, a `kind:`), and so loads in pages.
pub fn is_listing(query: &str) -> bool {
    let query = query.trim_start();

    query.starts_with("in:") || query.starts_with("kind:")
}

/// How many results to ask for `query` first.
pub fn first_limit(query: &str) -> usize {
    if is_listing(query) {
        PAGE
    } else {
        SEARCH_LIMIT
    }
}

/// The listing's next size, or `None` when it cannot grow.
pub fn next_limit(limit: usize) -> Option<usize> {
    (limit < MAX_ROWS).then(|| (limit + PAGE).min(MAX_ROWS))
}

/// Where the current listing's pages stand.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Paging {
    /// The query whose pages these are.
    query: String,
    /// Results asked for last.
    limit: usize,
    /// The daemon filled the last page: there may be more.
    more: bool,
    /// A bigger page has been asked for and not answered yet.
    loading: bool,
    /// A further page is being put in: leave the scroll position alone.
    keeping_scroll: bool,
}

impl Paging {
    /// A new search was sent with `limit`.
    pub fn started(&mut self, query: &str, limit: usize) {
        *self = Paging {
            query: query.to_owned(),
            limit,
            more: false,
            loading: false,
            keeping_scroll: false,
        };
    }

    pub fn keep_scroll(&mut self, on: bool) {
        self.keeping_scroll = on;
    }

    pub fn keeps_scroll(&self) -> bool {
        self.keeping_scroll
    }

    /// The daemon answered `query` with `count` results for `limit`. `true` when this was a
    /// further page of the same listing (keep the scroll position and the selection).
    pub fn answered(&mut self, query: &str, limit: usize, count: usize) -> bool {
        let further = query == self.query && limit > first_limit(query);

        if query == self.query && limit == self.limit {
            self.loading = false;
            self.more = is_listing(query) && count >= limit && limit < MAX_ROWS;
        }

        further
    }

    /// Whether more rows may still come (shown as a last "Loading more" row).
    pub fn more(&self) -> bool {
        self.more
    }

    /// The next page to ask for, if one is due; marks it as asked.
    fn take_next(&mut self) -> Option<(String, usize)> {
        if !self.more || self.loading {
            return None;
        }

        let limit = next_limit(self.limit)?;

        self.limit = limit;
        self.loading = true;

        Some((self.query.clone(), limit))
    }
}

impl LauncherView {
    /// Ask for the listing's next page when its end is near (called while drawing: scrolling
    /// redraws the view).
    pub(super) fn load_more_if_near_end(&mut self) {
        if !self.paging.more() || self.results.is_empty() {
            return;
        }

        let offset = -self.scroll.offset().y;
        let max = self.scroll.max_offset().y;
        let near =
            max - offset < px(NEAR_END_PX) || self.selected + NEAR_END_ROWS >= self.results.len();

        if !near {
            return;
        }

        if let Some((query, limit)) = self.paging.take_next() {
            let _ = self.requests.try_send(UiRequest::Search {
                query,
                attempt: 0,
                limit,
            });
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_load_in_pages_searches_do_not() {
        assert!(is_listing("in:/home/sita/Downloads"));
        assert!(is_listing("kind:file report"));
        assert!(!is_listing("firefox"));
        assert_eq!(first_limit("kind:app"), PAGE);
        assert_eq!(first_limit("firefox"), SEARCH_LIMIT);
        assert_eq!(next_limit(PAGE), Some(2 * PAGE));
        assert_eq!(next_limit(MAX_ROWS - 1), Some(MAX_ROWS));
        assert_eq!(next_limit(MAX_ROWS), None);
    }

    #[test]
    fn a_full_page_asks_for_the_next_once() {
        let mut paging = Paging::default();
        let query = "in:/data";

        paging.started(query, PAGE);
        assert!(!paging.answered(query, PAGE, PAGE), "the first page");
        assert!(paging.more());

        assert_eq!(paging.take_next(), Some((query.to_owned(), 2 * PAGE)));
        assert_eq!(paging.take_next(), None, "already asked");

        // 150 of 200 asked for: that was everything.
        assert!(paging.answered(query, 2 * PAGE, 150));
        assert!(!paging.more());
        assert_eq!(paging.take_next(), None);
    }

    #[test]
    fn a_short_answer_or_another_query_has_no_more() {
        let mut paging = Paging::default();

        paging.started("in:/small", PAGE);
        paging.answered("in:/small", PAGE, 12);
        assert!(!paging.more());

        // A search is not paged even when it fills its limit.
        paging.started("fire", SEARCH_LIMIT);
        paging.answered("fire", SEARCH_LIMIT, SEARCH_LIMIT);
        assert!(!paging.more());

        // An answer for an older query changes nothing.
        paging.started("in:/new", PAGE);
        assert!(!paging.answered("in:/old", PAGE, PAGE));
        assert!(!paging.more());
    }
}

// endregion: --- Tests
