//! The emoji and symbol picker: `:fire`, `emoji heart`, `symbol arrow`. Enter copies the
//! character. The list is built in ([`super::emoji_data`]); nothing is sent anywhere.

use super::emoji_data::ENTRIES;
use aujar_ipc::SearchHit;

/// Most results for one query (the picker is a list of its own, without section caps).
pub const LIMIT: usize = 40;

/// Everyday words Unicode names differently, as `(word, words in the Unicode name)`.
const ALIASES: [(&str, &str); 24] = [
    ("lol", "face with tears of joy"),
    ("haha", "face with tears of joy"),
    ("smile", "smiling face with smiling eyes"),
    ("happy", "grinning face"),
    ("sad", "crying face"),
    ("cry", "loudly crying face"),
    ("love", "red heart"),
    ("heart", "red heart"),
    ("like", "thumbs up"),
    ("+1", "thumbs up"),
    ("ok", "ok hand"),
    ("yes", "check mark button"),
    ("tick", "check mark"),
    ("no", "cross mark"),
    ("thanks", "folded hands"),
    ("please", "folded hands"),
    ("party", "party popper"),
    ("tada", "party popper"),
    ("rocket", "rocket"),
    ("cool", "smiling face with sunglasses"),
    ("think", "thinking face"),
    ("rupee", "indian rupee sign"),
    ("nepal", "flag nepal"),
    ("cmd", "place of interest sign"),
];

/// What to look up, when `query` asks for the picker: `:fire` → `fire`, `emoji` → `""`.
pub fn query(query: &str) -> Option<&str> {
    let query = query.trim_start();

    if let Some(rest) = query.strip_prefix(':') {
        // `:` then a word; `::` or `: ` is something else (a time, an IPv6 address...).
        return (!rest.starts_with([':', ' '])).then(|| rest.trim());
    }

    let (word, rest) = query.split_once(char::is_whitespace).unwrap_or((query, ""));

    matches!(
        word.to_lowercase().as_str(),
        "emoji" | "emojis" | "symbol" | "symbols"
    )
    .then(|| rest.trim())
}

/// How well an entry matches every word of `words` (lower is better), or `None`.
fn rank(name: &str, keywords: &str, alias: Option<&str>, words: &[String]) -> Option<u32> {
    let mut total = 0;

    for word in words {
        let in_name = name
            .split(' ')
            .position(|part| part.starts_with(word.as_str()));

        total += match in_name {
            Some(_) if name == word => 0,
            Some(0) => 1,
            Some(_) => 2,
            None if name.contains(word.as_str()) => 3,
            None if alias.is_some_and(|alias| alias.starts_with(word.as_str())) => 1,
            None if keywords
                .split(' ')
                .any(|part| part.starts_with(word.as_str())) =>
            {
                4
            }
            None => return None,
        };
    }

    Some(total)
}

/// The alias that names `name`, if any.
fn alias_of(name: &str) -> Option<&'static str> {
    ALIASES
        .iter()
        .find(|(_, target)| *target == name)
        .map(|(word, _)| *word)
}

/// The characters matching `term`, best first: `(character, name)`. An empty term gives the
/// start of the list (smileys).
pub fn search(term: &str, limit: usize) -> Vec<(&'static str, &'static str)> {
    let words: Vec<String> = term.split_whitespace().map(str::to_lowercase).collect();

    if words.is_empty() {
        return ENTRIES
            .iter()
            .take(limit)
            .map(|(ch, name, _)| (*ch, *name))
            .collect();
    }

    // An alias typed in full puts its character first.
    let aliased = (words.len() == 1)
        .then(|| ALIASES.iter().find(|(word, _)| *word == words[0]))
        .flatten()
        .map(|(_, target)| *target);

    let mut found: Vec<(u32, usize, &'static str, &'static str)> = ENTRIES
        .iter()
        .enumerate()
        .filter_map(|(index, (ch, name, keywords))| {
            let score = if aliased == Some(*name) {
                0
            } else {
                rank(name, keywords, alias_of(name), &words)? + 1
            };

            Some((score, index, *ch, *name))
        })
        .collect();

    found.sort_by_key(|(score, index, _, _)| (*score, *index));
    found
        .into_iter()
        .take(limit)
        .map(|(_, _, ch, name)| (ch, name))
        .collect()
}

/// `U+1F525` (or `U+1F1F3 U+1F1F5` for a sequence), for the subtitle.
fn code_points(ch: &str) -> String {
    ch.chars()
        .filter(|c| *c != '\u{fe0f}')
        .map(|c| format!("U+{:04X}", c as u32))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `fire` → `Fire`.
fn sentence_case(name: &str) -> String {
    let mut chars = name.chars();

    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The picker's results for `term`; ids are `emoji:<character>`.
pub fn hits(term: &str) -> Vec<SearchHit> {
    search(term, LIMIT)
        .into_iter()
        .enumerate()
        .map(|(rank, (ch, name))| SearchHit {
            id: format!("emoji:{ch}"),
            title: sentence_case(name),
            subtitle: Some(code_points(ch)),
            kind: "emoji".to_owned(),
            score: 1_000u32.saturating_sub(rank as u32),
            icon: None,
            detail: None,
            weather: None,
            quote: None,
        })
        .collect()
}

/// The character an emoji result copies.
pub fn character(id: &str) -> Option<&str> {
    id.strip_prefix("emoji:").filter(|ch| !ch.is_empty())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_queries() {
        assert_eq!(query(":fire"), Some("fire"));
        assert_eq!(query(":"), Some(""));
        assert_eq!(query("emoji red heart"), Some("red heart"));
        assert_eq!(query("Symbols"), Some(""));
        assert_eq!(query("::1"), None);
        assert_eq!(query(": x"), None);
        assert_eq!(query("emojify"), None);
        assert_eq!(query("firefox"), None);
    }

    #[test]
    fn finds_by_name_alias_and_keyword() {
        assert_eq!(search("fire", 1), [("🔥", "fire")]);
        assert_eq!(search("lol", 1)[0].0, "😂");
        assert_eq!(search("nepal", 1)[0].0, "🇳🇵");
        assert!(
            search("rightwards arrow", 5)
                .iter()
                .any(|(ch, _)| *ch == "→")
        );
        // Every word must match.
        assert!(
            search("red heart", 10)
                .iter()
                .all(|(_, name)| name.contains("heart"))
        );
        assert!(search("zzzqqq", 5).is_empty());
    }

    #[test]
    fn hits_copy_the_character() {
        let hits = hits("thumbs up");

        assert_eq!(hits[0].title, "Thumbs up");
        assert_eq!(hits[0].subtitle.as_deref(), Some("U+1F44D"));
        assert_eq!(character(&hits[0].id), Some("👍"));
        assert_eq!(character("emoji:"), None);
    }

    #[test]
    fn empty_term_lists_smileys() {
        assert_eq!(search("", 3).len(), 3);
        assert_eq!(search("", 1)[0].0, "😀");
    }
}

// endregion: --- Tests
