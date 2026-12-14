//! Which settings pages a typed query and a group chip let through.
//!
//! Matching is word-based and case-insensitive: every word of the query must appear in the
//! page's title, heading or keywords. Ranking only decides the *best* match (the page Enter
//! opens); the sidebar keeps its fixed order so pages never jump around while you type.

use crate::catalog::{Group, PageId, PageMeta};

/// How well a page matches, best first. Lower is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// The title starts with the first word (`app` → Appearance).
    TitlePrefix,
    /// A word of the title or heading starts with the first word (`borders` → Mouse Borders).
    TitleWord,
    /// Only the keywords mention it (`blur` → Appearance).
    Keyword,
}

/// The query split into lowercase words. An empty query matches everything.
fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

fn haystack(meta: &PageMeta) -> String {
    format!("{} {} {}", meta.title, meta.heading, meta.keywords).to_lowercase()
}

/// `None` when some word is missing from the page.
fn rank(meta: &PageMeta, words: &[String]) -> Option<Rank> {
    let text = haystack(meta);

    if !words.iter().all(|word| text.contains(word.as_str())) {
        return None;
    }

    let Some(first) = words.first() else {
        return Some(Rank::Keyword);
    };

    let title = meta.title.to_lowercase();
    let heading = meta.heading.to_lowercase();

    if title.starts_with(first.as_str()) {
        Some(Rank::TitlePrefix)
    } else if title
        .split_whitespace()
        .chain(heading.split_whitespace())
        .any(|word| word.starts_with(first.as_str()))
    {
        Some(Rank::TitleWord)
    } else {
        Some(Rank::Keyword)
    }
}

/// Whether `page` passes the chip (`None` is "All").
pub fn in_group(page: PageId, group: Option<Group>) -> bool {
    group.is_none_or(|group| page.meta().group == group)
}

/// Whether every word of `query` appears in the page's title, heading or keywords.
pub fn matches(page: PageId, query: &str) -> bool {
    rank(&page.meta(), &words(query)).is_some()
}

/// The pages to list, in sidebar order.
pub fn visible_pages(query: &str, group: Option<Group>) -> Vec<PageId> {
    let words = words(query);

    PageId::ALL
        .into_iter()
        .filter(|page| in_group(*page, group))
        .filter(|page| rank(&page.meta(), &words).is_some())
        .collect()
}

/// The page that best matches `query` within `group`; ties go to the earlier page.
pub fn best_match(query: &str, group: Option<Group>) -> Option<PageId> {
    let words = words(query);

    PageId::ALL
        .into_iter()
        .enumerate()
        .filter(|(_, page)| in_group(*page, group))
        .filter_map(|(order, page)| rank(&page.meta(), &words).map(|rank| (rank, order, page)))
        .min_by_key(|(rank, order, _)| (*rank, *order))
        .map(|(_, _, page)| page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_lists_every_page_of_the_group() {
        assert_eq!(visible_pages("", None), PageId::ALL.to_vec());
        assert_eq!(
            visible_pages("  ", Some(Group::Network)),
            vec![PageId::MouseBorders, PageId::NexDesk, PageId::Android]
        );
    }

    #[test]
    fn keywords_find_pages() {
        assert_eq!(visible_pages("blur", None), vec![PageId::Appearance]);
        assert!(visible_pages("pg_dump", None).contains(&PageId::Backup));
        assert!(matches(PageId::TextExtractor, "OCR"));
    }

    #[test]
    fn every_word_must_match() {
        assert!(matches(PageId::Backup, "postgres cron"));
        assert!(!matches(PageId::Backup, "postgres theme"));
        assert!(visible_pages("zzz", None).is_empty());
    }

    #[test]
    fn group_chip_narrows_matches() {
        // "clipboard" is a keyword of several pages; only History is under Data.
        assert_eq!(
            visible_pages("clipboard", Some(Group::Data)),
            vec![PageId::History]
        );
    }

    #[test]
    fn title_matches_beat_keyword_matches() {
        // "files" is a keyword of Search plugins and Mouse Borders, and the title of Files.
        assert_eq!(best_match("files", None), Some(PageId::Files));
        assert_eq!(best_match("border", None), Some(PageId::MouseBorders));
        assert_eq!(best_match("app", None), Some(PageId::Appearance));
    }

    #[test]
    fn best_match_respects_the_chip() {
        assert_eq!(best_match("", Some(Group::Data)), Some(PageId::Backup));
        assert_eq!(best_match("theme", Some(Group::Data)), None);
    }
}
