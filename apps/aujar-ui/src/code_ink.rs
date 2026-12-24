//! Colors for code: keywords, texts, comments and numbers of most languages, by looking at the
//! words only. Not a parser.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Keyword = 0,
    Text = 1,
    Comment = 2,
    Number = 3,
}

const KEYWORDS: &str = " abstract and as assert async await begin bool boolean break byte case \
    catch char class const continue crate def default defer del delete do done double elif else \
    elsif end enum except export extends extern false fi final finally float fn for foreach from \
    func function global go goto if impl implements import in include instanceof int interface \
    internal is lambda let local long loop match mod module move mut namespace new nil none None \
    not null nullptr object of or override package pass private protected pub public raise ref \
    return select self Self short signed static str string String struct super switch template \
    then this throw throws trait true True False try type typedef typeof undefined union unless \
    unsafe unsigned until use using var virtual void volatile when where while with yield ";
/// Languages whose keywords are also written large.
const SQL: &str = " add all alter and as asc between by case column commit constraint count \
    create cross database default delete desc distinct drop else end exists foreign from full \
    group having if in index inner insert into is join key left like limit not null on or order \
    outer primary references right rollback select set sum table then transaction union unique \
    update values view when where with ";

/// The parts of `text` with a color, in order, never overlapping.
pub fn parts(text: &str, language: &str) -> Vec<(Range<usize>, Ink)> {
    let language = language
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();

    if matches!(
        language.as_str(),
        "text" | "txt" | "plain" | "md" | "markdown"
    ) {
        return Vec::new();
    }

    let sql = language.contains("sql");
    let hash = matches!(
        language.as_str(),
        "python"
            | "py"
            | "sh"
            | "bash"
            | "zsh"
            | "shell"
            | "ruby"
            | "rb"
            | "yaml"
            | "yml"
            | "toml"
            | "perl"
            | "r"
            | "make"
            | "makefile"
            | "dockerfile"
            | "nix"
            | "fish"
            | "ini"
            | "conf"
            | "elixir"
            | "powershell"
            | "just"
    );
    let line_comment: &[&str] = if hash {
        &["#"]
    } else if sql || matches!(language.as_str(), "lua" | "haskell" | "hs" | "ada") {
        &["--"]
    } else if matches!(language.as_str(), "html" | "xml" | "css" | "svg" | "json") {
        &[]
    } else {
        &["//"]
    };
    let block_comment: &[(&str, &str)] = if hash {
        &[]
    } else if matches!(language.as_str(), "html" | "xml" | "svg") {
        &[("<!--", "-->")]
    } else {
        &[("/*", "*/")]
    };
    let mut out = Vec::new();
    let mut at = 0;

    while let Some(letter) = text[at..].chars().next() {
        let rest = &text[at..];
        let start = at;
        let comment = line_comment
            .iter()
            .find(|mark| rest.starts_with(**mark))
            .map(|_| rest.find('\n').unwrap_or(rest.len()))
            .or_else(|| {
                let (open, close) = block_comment
                    .iter()
                    .find(|(open, _)| rest.starts_with(open))?;

                Some(
                    rest[open.len()..]
                        .find(close)
                        .map_or(rest.len(), |end| open.len() + end + close.len()),
                )
            });

        if let Some(length) = comment {
            at += length;
            out.push((start..at, Ink::Comment));
        } else if let Some(length) = quoted(rest, letter) {
            at += length;
            out.push((start..at, Ink::Text));
        } else if letter.is_alphanumeric() || letter == '_' {
            let length = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let word = &rest[..length];

            at += length;

            if letter.is_ascii_digit() {
                out.push((start..at, Ink::Number));
            } else if (sql && SQL.contains(&format!(" {} ", word.to_lowercase())))
                || (!sql && KEYWORDS.contains(&format!(" {word} ")))
            {
                out.push((start..at, Ink::Keyword));
            }
        } else {
            at += letter.len_utf8();
        }
    }

    out
}

/// How long the text in quotes at the start is.
fn quoted(rest: &str, quote: char) -> Option<usize> {
    if !matches!(quote, '"' | '\'' | '`') {
        return None;
    }

    let mut escaped = false;

    for (at, letter) in rest.char_indices().skip(1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            // An apostrophe, a Rust lifetime.
            '\n' if quote != '`' => return None,
            letter if letter == quote => return Some(at + 1),
            _ => {}
        }
    }

    None
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn inks(text: &str, language: &str) -> Vec<(String, Ink)> {
        parts(text, language)
            .into_iter()
            .map(|(range, ink)| (text[range].to_owned(), ink))
            .collect()
    }

    #[test]
    fn code_is_colored_by_its_words() {
        assert_eq!(
            inks("let a = \"x // y\"; // \u{928}\u{947}\n12", "rust"),
            [
                ("let".to_owned(), Ink::Keyword),
                ("\"x // y\"".to_owned(), Ink::Text),
                ("// \u{928}\u{947}".to_owned(), Ink::Comment),
                ("12".to_owned(), Ink::Number),
            ]
        );
        assert_eq!(inks("# if", "python").len(), 1);
        assert_eq!(inks("SELECT a FROM t", "sql").len(), 2);
        assert_eq!(inks("fn f<'a>(x: &'a T)", "rust")[0].0, "fn");
        assert!(inks("if", "text").is_empty());

        for odd in ["\"", "'\\", "/*", "`\u{928}", "<!--"] {
            let _ = inks(odd, "");
            let _ = inks(odd, "html");
        }
    }
}

// endregion: --- Tests
