//! Nepali (Bikram Sambat) dates: `nepali date` for today, `bs 2082-08-27` to AD and
//! `ad 2026-12-13` to BS (see `aujar_nepali_date::answer`). Enter copies the date.

use crate::model::{Provider, ResultKind, SearchResult};

/// Answers Nepali date queries, on this computer.
pub struct NepaliDateProvider;

impl Provider for NepaliDateProvider {
    fn id(&self) -> &'static str {
        "nepdate"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        let Some(answer) = aujar_nepali_date::answer(query) else {
            return Vec::new();
        };

        vec![SearchResult {
            // The UI copies what follows the prefix.
            id: format!("nepdate:{}", answer.copy),
            title: answer.title,
            subtitle: Some(answer.subtitle),
            kind: ResultKind::Calculation,
            score: 1950,
            icon: None,
            // The BS date, for the preview's calendar of its month.
            detail: Some(answer.bs),
            weather: None,
            quote: None,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_query_is_one_copyable_answer() {
        let results = NepaliDateProvider.search("bs 2082-01-01");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "nepdate:2025-04-14");
        assert_eq!(results[0].kind, ResultKind::Calculation);
        assert_eq!(results[0].detail.as_deref(), Some("2082-01-01"));
        assert!(NepaliDateProvider.search("firefox").is_empty());
    }
}
