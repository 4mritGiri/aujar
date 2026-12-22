//! Snippets: text you saved under a keyword (Settings › Search plugins › Snippets), copied
//! by typing `;` and the keyword. `{date}`, `{time}` and the rest are filled in when copied.

use aujar_config::Snippet;
use aujar_ipc::SearchHit;

/// What follows `;`, when `query` asks for snippets: `;sig` → `sig`, `snippets` → `""`.
pub fn query(query: &str) -> Option<&str> {
    let query = query.trim_start();

    if let Some(rest) = query.strip_prefix(';') {
        return Some(rest.trim());
    }

    matches!(query.trim().to_lowercase().as_str(), "snippet" | "snippets").then_some("")
}

/// The snippets whose keyword starts with `typed` (then those that contain it), as results
/// with ids `snippet:<keyword>`. With none saved, a hint to add one.
pub fn hits(snippets: &[Snippet], typed: &str) -> Vec<SearchHit> {
    let typed = typed.to_lowercase();
    let mut found: Vec<(u8, &Snippet)> = snippets
        .iter()
        .filter_map(|snippet| {
            let keyword = snippet.keyword.to_lowercase();

            if keyword.starts_with(&typed) {
                Some((0, snippet))
            } else if keyword.contains(&typed) || snippet.text.to_lowercase().contains(&typed) {
                Some((1, snippet))
            } else {
                None
            }
        })
        .collect();

    found.sort_by_key(|(rank, snippet)| (*rank, snippet.keyword.to_lowercase()));

    let mut hits: Vec<SearchHit> = found
        .into_iter()
        .enumerate()
        .map(|(index, (_, snippet))| SearchHit {
            id: format!("snippet:{}", snippet.keyword),
            title: first_line(&snippet.text),
            subtitle: Some(format!(";{}", snippet.keyword)),
            kind: "snippet".to_owned(),
            score: 1_000u32.saturating_sub(index as u32),
            icon: None,
            detail: Some(snippet.text.clone()),
            weather: None,
            quote: None,
        })
        .collect();

    if hits.is_empty() {
        hits.push(SearchHit {
            id: "tool:settings:search".to_owned(),
            title: if snippets.is_empty() {
                "Save your first snippet".to_owned()
            } else {
                format!("No snippet called \u{201c}{typed}\u{201d}")
            },
            subtitle: Some("Settings › Search plugins › Snippets".to_owned()),
            kind: "tool".to_owned(),
            score: 0,
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        });
    }

    hits
}

/// The snippet a result id names.
pub fn find<'a>(snippets: &'a [Snippet], id: &str) -> Option<&'a Snippet> {
    let keyword = id.strip_prefix("snippet:")?;

    snippets.iter().find(|snippet| snippet.keyword == keyword)
}

/// The first line of `text`, shortened, for the row.
fn first_line(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let more = text.trim().lines().count() > 1;
    let mut shown: String = line.trim().chars().take(80).collect();

    if more || line.trim().chars().count() > 80 {
        shown.push('…');
    }

    shown
}

/// What the placeholders stand for at the moment of copying.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fill {
    /// `2026-12-23`.
    pub date: String,
    /// `14:05`.
    pub time: String,
    /// `2026`.
    pub year: String,
    /// Today in Bikram Sambat: `2083-09-08`.
    pub bs: String,
    pub clipboard: String,
}

impl Fill {
    /// Now, on this computer.
    pub fn now(clipboard: String) -> Self {
        let tm = super::time::local_tm(super::time::now_secs());
        let (date, time, year) = tm
            .map(|tm| {
                let year = tm.tm_year + 1900;

                (
                    format!("{year}-{:02}-{:02}", tm.tm_mon + 1, tm.tm_mday),
                    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min),
                    year.to_string(),
                )
            })
            .unwrap_or_default();

        Self {
            date,
            time,
            year,
            bs: aujar_nepali_date::today()
                .map(|today| today.bs)
                .unwrap_or_default(),
            clipboard,
        }
    }
}

/// `text` with its placeholders filled in. Unknown `{words}` stay as typed.
pub fn expand(text: &str, fill: &Fill) -> String {
    text.replace("{datetime}", &format!("{} {}", fill.date, fill.time))
        .replace("{date}", &fill.date)
        .replace("{time}", &fill.time)
        .replace("{year}", &fill.year)
        .replace("{bs}", &fill.bs)
        .replace("{clipboard}", &fill.clipboard)
}

/// `name | text` from the settings editor: the text's `\n` become new lines.
pub fn parse(line: &str, existing: &[Snippet], editing: Option<usize>) -> Result<Snippet, String> {
    let Some((keyword, text)) = line.split_once('|') else {
        return Err("Write it as: keyword | text".to_owned());
    };

    let keyword = keyword.trim().trim_start_matches(';').to_owned();
    let text = text.trim().replace("\\n", "\n");

    if !Snippet::valid_keyword(&keyword) {
        return Err(format!(
            "The keyword is one word of up to {} letters, digits, - _ or .",
            Snippet::KEYWORD_MAX
        ));
    }

    if text.trim().is_empty() || text.chars().count() > Snippet::TEXT_MAX {
        return Err(format!(
            "The text is needed, up to {} characters",
            Snippet::TEXT_MAX
        ));
    }

    if existing.iter().enumerate().any(|(index, snippet)| {
        Some(index) != editing && snippet.keyword.eq_ignore_ascii_case(&keyword)
    }) {
        return Err(format!(";{keyword} is already a snippet"));
    }

    Ok(Snippet { keyword, text })
}

/// A snippet as the editor shows it: `keyword | text`, new lines as `\n`.
pub fn line(snippet: &Snippet) -> String {
    format!(
        "{} | {}",
        snippet.keyword,
        snippet.text.replace('\n', "\\n")
    )
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(keyword: &str, text: &str) -> Snippet {
        Snippet {
            keyword: keyword.to_owned(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn snippet_queries() {
        assert_eq!(query(";sig"), Some("sig"));
        assert_eq!(query(";"), Some(""));
        assert_eq!(query("snippets"), Some(""));
        assert_eq!(query("snip"), None);
        assert_eq!(query("sig"), None);
    }

    #[test]
    fn keyword_prefix_first() {
        let saved = [
            snippet("addr", "Kathmandu"),
            snippet("sig", "Regards,\nSita"),
            snippet("esign", "x"),
        ];
        let hits = hits(&saved, "sig");

        assert_eq!(hits[0].id, "snippet:sig");
        assert_eq!(hits[0].title, "Regards,…");
        assert_eq!(hits[1].id, "snippet:esign");
        assert_eq!(hits.len(), 2);
        assert_eq!(
            find(&saved, "snippet:addr").map(|s| s.text.as_str()),
            Some("Kathmandu")
        );
    }

    #[test]
    fn nothing_saved_points_to_settings() {
        let hits = hits(&[], "");

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "tool:settings:search");
    }

    #[test]
    fn placeholders_are_filled() {
        let fill = Fill {
            date: "2026-12-23".into(),
            time: "09:05".into(),
            year: "2026".into(),
            bs: "2083-09-08".into(),
            clipboard: "copied".into(),
        };

        assert_eq!(
            expand(
                "{date} {time} | {datetime} | {year} {bs} {clipboard} {other}",
                &fill
            ),
            "2026-12-23 09:05 | 2026-12-23 09:05 | 2026 2083-09-08 copied {other}"
        );
    }

    #[test]
    fn editor_lines_round_trip() {
        let parsed = parse(";sig | Regards,\\nSita", &[], None);

        assert_eq!(parsed, Ok(snippet("sig", "Regards,\nSita")));
        assert_eq!(line(&snippet("sig", "a\nb")), "sig | a\\nb");
        assert!(parse("no bar", &[], None).is_err());
        assert!(parse("two words | x", &[], None).is_err());
        assert!(parse("sig | ", &[], None).is_err());
        assert!(parse("SIG | x", &[snippet("sig", "y")], None).is_err());
        assert!(parse("sig | x", &[snippet("sig", "y")], Some(0)).is_ok());
    }
}

// endregion: --- Tests
