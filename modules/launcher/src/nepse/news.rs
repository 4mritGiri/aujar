//! The extras of a NEPSE company news item, for its detail screen: the text when it says more
//! than the headline, the official document, and a book close notice's figures.
//!
//! In the real answer they sit inside each item:
//! `{"companyNews": {"newsHeadline": .., "newsBody": "<p>..</p>", "bookCloseNotice":
//! {"cashDividend": 10.0, "bonusShare": 0.0, "rightShare": 0.0, "rightBookCloseDate":
//! "2024-11-25"}}, "applicationDocumentDetailsList": [{"fullFilePath": "https://nepalstock..."}]}`.

use serde_json::{Map, Value};

use super::{SITE, deep_field, norm, num, text};

/// Longest body kept, in characters.
const MAX_BODY: usize = 2_000;
/// Words a body must add to the headline to be shown.
const NEW_WORDS: usize = 3;

/// The item's text when it adds to the headline (most only repeat it), as plain text.
pub(super) fn body(row: &Map<String, Value>, headline: &str) -> Option<String> {
    let html =
        deep_field(row, &["newsbody", "body", "newsdetail", "description"]).and_then(text)?;
    let plain = plain_text(&html);

    worth_showing(&plain, headline).then(|| shorten(&plain, MAX_BODY))
}

/// The official document: the first attachment on NEPSE's own site.
pub(super) fn document(row: &Map<String, Value>) -> Option<String> {
    let link = deep_field(row, &["fullfilepath", "documenturl", "fileurl"]).and_then(text)?;

    on_nepse(&link).then_some(link)
}

/// Whether `link` is an `https` address on NEPSE's site (and nothing that could break out of
/// a command line or a URL: no spaces, quotes or control characters).
pub(crate) fn on_nepse(link: &str) -> bool {
    link.strip_prefix(SITE)
        .is_some_and(|rest| rest.starts_with('/'))
        && link.len() <= 2048
        && !link
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\'))
}

/// A book close notice as `10% cash · 5% bonus · right 1:0.4 · book close 2024-11-25`.
pub(super) fn dividend(row: &Map<String, Value>) -> Option<String> {
    let notice = find_object(row, "bookclosenotice", 0)?;
    let figure = |aliases: &[&str]| {
        aliases
            .iter()
            .find_map(|alias| notice.iter().find(|(key, _)| norm(key) == *alias))
            .and_then(|(_, value)| num(value))
            .filter(|value| *value > 0.0)
    };

    let mut parts = Vec::new();

    if let Some(cash) = figure(&["cashdividend", "cash"]) {
        parts.push(format!("{}% cash", trim_number(cash)));
    }

    if let Some(bonus) = figure(&["bonusshare", "bonus"]) {
        parts.push(format!("{}% bonus", trim_number(bonus)));
    }

    if let Some(right) = figure(&["rightshare", "right"]) {
        parts.push(format!("right 1:{}", trim_number(right)));
    }

    let date = ["rightbookclosedate", "bookclosedate", "bookclosuredate"]
        .iter()
        .find_map(|alias| notice.iter().find(|(key, _)| norm(key) == *alias))
        .and_then(|(_, value)| text(value))
        .map(|date| date.get(..10).unwrap_or(&date).to_owned());

    if let Some(date) = date {
        parts.push(format!("book close {date}"));
    }

    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
}

/// The first object called `name` (normalised) anywhere in `row`, a few levels deep.
fn find_object<'a>(
    row: &'a Map<String, Value>,
    name: &str,
    depth: usize,
) -> Option<&'a Map<String, Value>> {
    if depth > 3 {
        return None;
    }

    row.iter().find_map(|(key, value)| match value {
        Value::Object(inner) if norm(key) == name => Some(inner),
        Value::Object(inner) => find_object(inner, name, depth + 1),
        _ => None,
    })
}

/// `10`, `12.5`, `0.4`: no trailing zeros.
fn trim_number(value: f64) -> String {
    let text = format!("{value:.2}");

    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// HTML to plain text: tags become spaces (paragraphs and line breaks become new lines), the
/// common entities are decoded, and runs of spaces collapse.
pub(super) fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);

        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end]
            .trim_start_matches('/')
            .to_ascii_lowercase();
        let name: String = tag
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();

        out.push(
            if matches!(name.as_str(), "p" | "br" | "div" | "li" | "tr") {
                '\n'
            } else {
                ' '
            },
        );
        rest = &rest[start + end + 1..];
    }

    out.push_str(rest);

    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");

    decoded
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether `body` tells more than `headline`: at least [`NEW_WORDS`] words the headline does
/// not have (case and punctuation ignored). Most bodies only repeat the headline.
fn worth_showing(body: &str, headline: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let known = words(headline);

    words(body)
        .iter()
        .filter(|word| !known.contains(word))
        .count()
        >= NEW_WORDS
}

fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}\u{2026}", text[..at].trim_end()),
        None => text.to_owned(),
    }
}

// region:    --- Tests

#[cfg(test)]
#[path = "news_tests.rs"]
mod tests;

// endregion: --- Tests
