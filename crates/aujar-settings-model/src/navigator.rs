//! Navigation state of the settings panel: the open page, the group chip and the filter text,
//! and what Esc and Backspace do next.

use crate::catalog::{Group, PageId};
use crate::error::ModelError;
use crate::filter;

/// Limits for a [`Navigator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigatorConfig {
    max_query_chars: usize,
}

impl NavigatorConfig {
    /// `max_query_chars` bounds the filter text; it must be at least 1.
    pub fn new(max_query_chars: usize) -> Result<Self, ModelError> {
        if max_query_chars == 0 {
            return Err(ModelError::invalid(
                "max_query_chars",
                "must allow at least one character",
            ));
        }

        Ok(Self { max_query_chars })
    }

    /// The longest filter text accepted, in characters.
    pub fn max_query_chars(&self) -> usize {
        self.max_query_chars
    }
}

/// What one press of Esc should do. Each press undoes one layer, innermost first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    /// A page's detail view (e.g. one backup job) is open: the caller closes it.
    CloseDetail,
    /// The filter text was cleared.
    ClearQuery,
    /// The group chip went back to "All".
    ResetGroup,
    /// Nothing left to undo: the caller leaves settings.
    Leave,
}

/// What Backspace in an empty filter should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackAction {
    /// Close the open detail view.
    CloseDetail,
    /// Leave settings and return to search results.
    Leave,
}

/// The settings panel's navigation state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Navigator {
    config: NavigatorConfig,
    current: PageId,
    group: Option<Group>,
    query: String,
}

impl Navigator {
    /// Start on `start` with no chip and no filter.
    pub fn new(config: NavigatorConfig, start: PageId) -> Self {
        Self {
            config,
            current: start,
            group: None,
            query: String::new(),
        }
    }

    /// The open page.
    pub fn current(&self) -> PageId {
        self.current
    }

    /// The active group chip; `None` is "All".
    pub fn group(&self) -> Option<Group> {
        self.group
    }

    /// The filter text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Pages the sidebar lists right now, in sidebar order.
    pub fn visible(&self) -> Vec<PageId> {
        filter::visible_pages(&self.query, self.group)
    }

    /// Open `page`. A chip or filter that would hide it is cleared, so the open page is always
    /// listed. Returns `Some(page)` when the page changed.
    pub fn open(&mut self, page: PageId) -> Option<PageId> {
        if !filter::in_group(page, self.group) {
            self.group = None;
        }

        if !filter::matches(page, &self.query) {
            self.query.clear();
        }

        self.go(page)
    }

    /// Replace the filter text and follow the best match while it is not empty. Returns the
    /// new page when it changed.
    pub fn set_query(&mut self, query: &str) -> Result<Option<PageId>, ModelError> {
        let max = self.config.max_query_chars;

        if query.chars().count() > max {
            return Err(ModelError::QueryTooLong { max });
        }

        query.clone_into(&mut self.query);

        if self.query.trim().is_empty() {
            return Ok(None);
        }

        Ok(filter::best_match(&self.query, self.group).and_then(|best| self.go(best)))
    }

    /// Choose a chip (`None` is "All"). Moves to the first listed page when the open one is
    /// no longer listed.
    pub fn set_group(&mut self, group: Option<Group>) -> Option<PageId> {
        self.group = group;
        self.keep_current_visible()
    }

    /// Move to the next (`forward`) or previous chip, wrapping through "All".
    pub fn cycle_group(&mut self, forward: bool) -> Option<PageId> {
        let chips: Vec<Option<Group>> = std::iter::once(None)
            .chain(Group::ALL.into_iter().map(Some))
            .collect();
        let here = chips
            .iter()
            .position(|chip| *chip == self.group)
            .unwrap_or_default();
        let len = chips.len();
        let next = if forward {
            (here + 1) % len
        } else {
            (here + len - 1) % len
        };

        self.set_group(chips[next])
    }

    /// Move `delta` pages up (negative) or down the listed pages, stopping at the ends.
    pub fn step(&mut self, delta: isize) -> Option<PageId> {
        let visible = self.visible();
        let last = visible.len().checked_sub(1)?;
        let here = visible
            .iter()
            .position(|page| *page == self.current)
            .unwrap_or_default();
        let target = here.saturating_add_signed(delta).min(last);

        self.go(visible[target])
    }

    /// Handle Esc. `detail_open` tells whether the page shows a detail view.
    pub fn escape(&mut self, detail_open: bool) -> EscapeAction {
        if detail_open {
            EscapeAction::CloseDetail
        } else if !self.query.is_empty() {
            self.query.clear();
            EscapeAction::ClearQuery
        } else if self.group.is_some() {
            self.group = None;
            EscapeAction::ResetGroup
        } else {
            EscapeAction::Leave
        }
    }

    /// Handle Backspace when the filter is already empty.
    pub fn back(&self, detail_open: bool) -> BackAction {
        if detail_open {
            BackAction::CloseDetail
        } else {
            BackAction::Leave
        }
    }

    fn keep_current_visible(&mut self) -> Option<PageId> {
        let visible = self.visible();

        if visible.contains(&self.current) {
            return None;
        }

        visible.first().copied().and_then(|first| self.go(first))
    }

    fn go(&mut self, page: PageId) -> Option<PageId> {
        if page == self.current {
            return None;
        }

        tracing::debug!(from = ?self.current, to = ?page, "settings page");
        self.current = page;

        Some(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn navigator(start: PageId) -> Result<Navigator, ModelError> {
        Ok(Navigator::new(NavigatorConfig::new(40)?, start))
    }

    #[test]
    fn config_rejects_a_zero_limit() {
        assert!(NavigatorConfig::new(0).is_err());
    }

    #[test]
    fn typing_follows_the_best_match() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        assert_eq!(nav.set_query("backup")?, Some(PageId::Backup));
        assert_eq!(nav.current(), PageId::Backup);
        // Clearing the filter keeps the page.
        assert_eq!(nav.set_query("")?, None);
        assert_eq!(nav.current(), PageId::Backup);

        Ok(())
    }

    #[test]
    fn overlong_queries_are_refused() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;
        let long = "x".repeat(41);

        assert_eq!(
            nav.set_query(&long),
            Err(ModelError::QueryTooLong { max: 40 })
        );
        assert_eq!(nav.query(), "");

        Ok(())
    }

    #[test]
    fn a_chip_that_hides_the_page_moves_to_its_first_page() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        assert_eq!(
            nav.set_group(Some(Group::Network)),
            Some(PageId::MouseBorders)
        );
        assert_eq!(nav.set_group(None), None);
        assert_eq!(nav.current(), PageId::MouseBorders);

        Ok(())
    }

    #[test]
    fn chips_cycle_through_all() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        nav.cycle_group(false);
        assert_eq!(nav.group(), Some(Group::Data));
        nav.cycle_group(true);
        assert_eq!(nav.group(), None);
        nav.cycle_group(true);
        assert_eq!(nav.group(), Some(Group::Workspace));

        Ok(())
    }

    #[test]
    fn stepping_stops_at_the_ends() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        assert_eq!(nav.step(-1), None);
        assert_eq!(nav.step(1), Some(PageId::Search));
        assert_eq!(nav.step(100), Some(PageId::History));
        assert_eq!(nav.step(1), None);

        Ok(())
    }

    #[test]
    fn stepping_with_nothing_listed_does_nothing() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        nav.set_query("no such setting")?;
        assert_eq!(nav.step(1), None);

        Ok(())
    }

    #[test]
    fn opening_a_hidden_page_clears_what_hides_it() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        nav.set_group(Some(Group::Data));
        nav.set_query("backup")?;
        assert_eq!(nav.open(PageId::ColorPicker), Some(PageId::ColorPicker));
        assert_eq!(nav.group(), None);
        assert_eq!(nav.query(), "");

        Ok(())
    }

    #[test]
    fn escape_unwinds_one_layer_at_a_time() -> Result<(), ModelError> {
        let mut nav = navigator(PageId::Appearance)?;

        nav.set_group(Some(Group::Workspace));
        nav.set_query("theme")?;

        assert_eq!(nav.escape(true), EscapeAction::CloseDetail);
        assert_eq!(nav.escape(false), EscapeAction::ClearQuery);
        assert_eq!(nav.escape(false), EscapeAction::ResetGroup);
        assert_eq!(nav.escape(false), EscapeAction::Leave);

        Ok(())
    }

    #[test]
    fn backspace_closes_a_detail_before_leaving() -> Result<(), ModelError> {
        let nav = navigator(PageId::Backup)?;

        assert_eq!(nav.back(true), BackAction::CloseDetail);
        assert_eq!(nav.back(false), BackAction::Leave);

        Ok(())
    }
}
