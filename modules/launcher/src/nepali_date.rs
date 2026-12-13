//! Nepali (Bikram Sambat) dates: `nepali date` for today, `bs 2082-08-27` to AD and
//! `ad 2026-12-13` to BS (see `aujar_nepali_date::answer`). Enter copies the date.
//!
//! Your events and notes on the patro: `event 2083-08-27 Wedding | at 4 pm` and
//! `note 2083-08-27 Pay rent` add one (Enter saves it, in the UI), `notes` lists the coming
//! ones and `notes rent` finds them. The date can be `today` (`aaja`), in Devanagari digits.

use crate::model::{Provider, ResultKind, SearchResult};
use aujar_nepali_date::names::ascii_digits;
use aujar_nepali_date::notes::{self, NoteKind, Notes};

/// The most notes `notes` lists.
const MAX_LISTED: usize = 12;

/// `event <date> <title> [| text]` or `note <date> <title> [| text]`: what to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNote {
    pub kind: NoteKind,
    pub date: (i32, u8, u8),
    pub title: String,
    pub text: String,
}

/// Read `event ...` / `note ...`; `None` when the query is not one.
pub fn parse_new_note(query: &str) -> Option<NewNote> {
    let query = query.trim_start();
    let (word, rest) = query.split_once(char::is_whitespace)?;
    let kind = match word.to_lowercase().as_str() {
        "event" => NoteKind::Event,
        "note" => NoteKind::Note,
        _ => return None,
    };
    let rest = rest.trim_start();
    let (date_word, title) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let date = match ascii_digits(date_word).to_lowercase().as_str() {
        "today" | "aaja" | "आज" => {
            let today = aujar_nepali_date::today().ok()?;

            (today.bs_year, today.bs_month, today.bs_day)
        }
        other => notes::parse_bs(other)?,
    };
    let (title, text) = title.split_once('|').unwrap_or((title, ""));

    Some(NewNote {
        kind,
        date,
        title: title.trim().to_owned(),
        text: text.trim().to_owned(),
    })
}

/// Answers Nepali date queries, on this computer.
pub struct NepaliDateProvider;

impl Provider for NepaliDateProvider {
    fn id(&self) -> &'static str {
        "nepdate"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        if let Some(new) = parse_new_note(query) {
            return new_note_result(&new).into_iter().collect();
        }

        if let Some(found) = notes_results(query) {
            return found;
        }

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

/// The result that saves a new event or note (the UI saves it on Enter, from `detail`).
fn new_note_result(new: &NewNote) -> Option<SearchResult> {
    let day = aujar_nepali_date::day_info(new.date.0, new.date.1, new.date.2).ok()?;
    let what = match new.kind {
        NoteKind::Event => "event",
        NoteKind::Note => "note",
    };
    let detail = serde_json::json!({
        "kind": what,
        "bs": day.bs,
        "title": new.title,
        "text": new.text,
    });
    let (title, subtitle) = if new.title.is_empty() {
        (
            format!("New {what} on {}", day.text_np),
            "Type what it is after the date; | then a longer note".to_owned(),
        )
    } else {
        (
            format!("Add {what}: {}", new.title),
            format!(
                "{} \u{b7} {} AD \u{b7} Enter saves",
                day.text_np, day.ad_text
            ),
        )
    };

    Some(SearchResult {
        id: "nepnote:add".to_owned(),
        title,
        subtitle: Some(subtitle),
        kind: ResultKind::Calculation,
        score: 1960,
        icon: None,
        detail: Some(detail.to_string()),
        weather: None,
        quote: None,
    })
}

/// `notes` (the coming ones) or `notes <words>` (those holding them).
fn notes_results(query: &str) -> Option<Vec<SearchResult>> {
    let query = query.trim();
    let lower = query.to_lowercase();
    let words = if lower == "notes" || lower == "my notes" || lower == "events" {
        ""
    } else {
        lower
            .strip_prefix("notes ")
            .or_else(|| lower.strip_prefix("events "))?
            .trim()
    };
    let kept = Notes::load(&notes::notes_path()).ok()?;
    let today = aujar_nepali_date::today().ok()?;
    let from = (today.bs_year, today.bs_month, today.bs_day);
    let found: Vec<(&notes::Note, (i32, u8, u8))> = if words.is_empty() {
        kept.upcoming(from, MAX_LISTED)
    } else {
        kept.search(words)
            .into_iter()
            .filter_map(|note| Some((note, note.date()?)))
            .take(MAX_LISTED)
            .collect()
    };

    if found.is_empty() {
        return Some(vec![SearchResult {
            id: "nepnote:none".to_owned(),
            title: if words.is_empty() {
                "No events or notes coming".to_owned()
            } else {
                format!("No events or notes with \u{201c}{words}\u{201d}")
            },
            subtitle: Some("Add one: event 2083-08-27 Wedding, or note today Pay rent".to_owned()),
            kind: ResultKind::Calculation,
            score: 900,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        }]);
    }

    Some(
        found
            .into_iter()
            .enumerate()
            .filter_map(|(index, (note, date))| {
                let day = aujar_nepali_date::day_info(date.0, date.1, date.2).ok()?;
                let mut subtitle = day.text_np.clone();

                if note.yearly {
                    subtitle.push_str(" \u{b7} every year");
                }

                if !note.text.is_empty() {
                    subtitle.push_str(" \u{b7} ");
                    subtitle.push_str(&note.text);
                }

                Some(SearchResult {
                    // Enter shows the day on the calendar.
                    id: format!("nepnote:open:{}", note.id),
                    title: note.title.clone(),
                    subtitle: Some(subtitle),
                    kind: ResultKind::Calculation,
                    // Under applications: `notes` must not hide an app called Notes.
                    score: 900u32.saturating_sub(u32::try_from(index).unwrap_or(0)),
                    icon: None,
                    detail: Some(day.bs),
                    weather: None,
                    quote: None,
                })
            })
            .collect(),
    )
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

    #[test]
    fn event_and_note_queries_are_read() {
        let new = parse_new_note("event २०८३-०८-२७ Wedding | at 4 pm").expect("event");

        assert_eq!(new.kind, NoteKind::Event);
        assert_eq!(new.date, (2083, 8, 27));
        assert_eq!(new.title, "Wedding");
        assert_eq!(new.text, "at 4 pm");

        let new = parse_new_note("note 2083-08-27").expect("note without a title yet");
        assert_eq!(new.kind, NoteKind::Note);
        assert!(new.title.is_empty());

        assert!(parse_new_note("note today Pay rent").is_some());
        assert_eq!(parse_new_note("event tomorrow x"), None);
        assert_eq!(parse_new_note("eventful 2083-08-27 x"), None);
        assert_eq!(parse_new_note("notepad"), None);
    }

    #[test]
    fn a_new_event_is_one_result_carrying_what_to_save() {
        let results = NepaliDateProvider.search("event 2083-08-27 Wedding | at 4");

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "nepnote:add");
        assert_eq!(results[0].title, "Add event: Wedding");

        let detail: serde_json::Value =
            serde_json::from_str(results[0].detail.as_deref().expect("detail")).expect("json");
        assert_eq!(detail["bs"], "2083-08-27");
        assert_eq!(detail["kind"], "event");
        assert_eq!(detail["text"], "at 4");
        assert!(NepaliDateProvider.search("event 2083-08-40 x").is_empty());
    }
}
