//! Cleaning up what Tesseract prints.

/// Tidy raw OCR output: Unix line ends, no form feed (Tesseract ends each page with one), no
/// trailing spaces, at most one blank line between paragraphs, nothing blank at either end.
///
/// With `single_line` the text becomes one line: words split by a hyphen at a line end are
/// joined (`exam-` / `ple` is `example`) and every other break becomes a space. Handy for
/// pasting a heading or a sentence that wrapped.
pub fn tidy(raw: &str, single_line: bool) -> String {
    let normalized = raw.replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n");
    let repaired: Vec<String> = normalized.lines().map(repair_spacing).collect();
    let lines: Vec<&str> = repaired.iter().map(|line| line.trim_end()).collect();

    if single_line {
        return join_lines(&lines);
    }

    let mut out = String::new();
    let mut blank_run = 0;

    for line in lines {
        if line.trim().is_empty() {
            blank_run += 1;
            continue;
        }

        if !out.is_empty() {
            out.push_str(if blank_run > 0 { "\n\n" } else { "\n" });
        }

        out.push_str(line);
        blank_run = 0;
    }

    out
}

/// Top-level domains common enough to join `name. io` back into `name.io`.
const TLDS: [&str; 16] = [
    "com", "org", "net", "io", "dev", "app", "co", "ai", "gov", "edu", "uk", "de", "in", "np",
    "us", "info",
];

/// Undo spaces OCR puts into addresses: `https: //host` and `host. internal. example.io`.
///
/// Monospaced and small screen text makes Tesseract read the gap after `.` or `:` as a space.
/// Only lowercase address-like pieces are joined, so prose (`Done. Next`) is left alone.
pub fn repair_spacing(line: &str) -> String {
    let mut tokens: Vec<String> = line.split(' ').map(str::to_owned).collect();

    // `https: //x` -> `https://x`.
    let mut i = 0;
    while i + 1 < tokens.len() {
        let scheme = tokens[i].strip_suffix(':').is_some_and(|scheme| {
            matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "ftp" | "file" | "ssh" | "ws" | "wss" | "git" | "s3"
            )
        });

        if scheme && tokens[i + 1].starts_with("//") {
            let next = tokens.remove(i + 1);
            tokens[i].push_str(&next);
        } else {
            i += 1;
        }
    }

    // `a. b. c.io` -> `a.b.c.io`, from the right so a chain joins up to its real address.
    let mut i = tokens.len().saturating_sub(1);
    while i > 0 {
        let (left, right) = (&tokens[i - 1], &tokens[i]);

        if address_piece(left) && address_tail(right, left) {
            let right = tokens.remove(i);
            tokens[i - 1].push_str(&right);
        }

        i -= 1;
    }

    tokens.join(" ")
}

/// `name.` (or `user@name.`): lowercase address characters ending with the dot OCR split at.
fn address_piece(token: &str) -> bool {
    token.strip_suffix('.').is_some_and(|body| {
        body.len() >= 2
            && body.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.' | '@')
            })
    })
}

/// What can follow a split dot: a piece that is itself already an address (`example.io`,
/// `example.io/path`), or a known top-level domain followed by a path (`io/path`) or after
/// something already address-like (`user@example.` + `io`; a bare `works.` + `in` is a
/// sentence).
fn address_tail(token: &str, left: &str) -> bool {
    let start = token
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let host = token.split(['/', ':', '?', '#']).next().unwrap_or_default();
    let bare = host.trim_end_matches(['.', ',', ';', ')']);

    start
        && ((TLDS.contains(&bare)
            && (left[..left.len() - 1].contains(['@', '.', '-']) || token.contains('/')))
            || (bare.contains('.')
                && !bare.ends_with('.')
                && bare.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.')
                })))
}

fn join_lines(lines: &[&str]) -> String {
    let mut out = String::new();

    for line in lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
    {
        let hyphenated = out.ends_with('-')
            && out.chars().rev().nth(1).is_some_and(char::is_alphabetic)
            && line.chars().next().is_some_and(char::is_lowercase);

        if hyphenated {
            out.pop();
        } else if !out.is_empty() {
            out.push(' ');
        }

        out.push_str(line);
    }

    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {

    #[test]
    fn spaces_ocr_put_into_addresses_are_removed() {
        assert_eq!(
            repair_spacing("Internal Endpoint: https: //10.240.18.92:8443/v2/ledger"),
            "Internal Endpoint: https://10.240.18.92:8443/v2/ledger"
        );
        assert_eq!(
            repair_spacing("Service Account: svc-payment-processor@enterprise. io"),
            "Service Account: svc-payment-processor@enterprise.io"
        );
        assert_eq!(
            repair_spacing("eee console. internal. enterprise.io/iam/credentials"),
            "eee console.internal.enterprise.io/iam/credentials"
        );
        assert_eq!(
            repair_spacing("console. internal. enterprise. io/iam/credentials"),
            "console.internal.enterprise.io/iam/credentials"
        );
    }

    #[test]
    fn prose_keeps_its_spaces() {
        for line in [
            "Done. Next step",
            "It works. it is fine",
            "See: //comment",
            "Version 2. 3 items",
            "Ratio 1: 2",
            "It works. in the end",
            "Made in the u. us style",
        ] {
            assert_eq!(repair_spacing(line), line);
        }
    }

    use super::*;

    #[test]
    fn strips_form_feeds_trailing_space_and_extra_blank_lines() {
        let raw = "  Title  \n\n\n\nFirst line   \nsecond line\r\n\n\u{c}";

        assert_eq!(tidy(raw, false), "  Title\n\nFirst line\nsecond line");
    }

    #[test]
    fn nothing_recognised_is_empty() {
        assert_eq!(tidy("\n \u{c}", false), "");
        assert_eq!(tidy("\n \u{c}", true), "");
    }

    #[test]
    fn single_line_joins_and_repairs_hyphenation() {
        let raw = "The exam-\nple wraps\n\nacross   lines.\nWell-\nKnown stays.";

        assert_eq!(
            tidy(raw, true),
            "The example wraps across lines. Well- Known stays."
        );
    }

    #[test]
    fn keeps_non_latin_text() {
        assert_eq!(tidy("नमस्ते  \nसंसार", true), "नमस्ते संसार");
    }
}
