//! Auto-Redact: find the words in a picture that look like secrets or personal data, so they
//! can be covered before the picture is shared.
//!
//! Works on the words Tesseract found ([`crate::ocr::recognize_words`]). A word is covered when
//! it is an email address, a known kind of key or token (AWS, Stripe, GitHub, Slack, GitLab,
//! Google, JWT), a long random-looking token, or a card number; and every word after a label
//! such as `PASSWORD:` / `SECRET=` / `token:` on the same line. Recognition is not perfect, so
//! the result must be checked before sharing; the overlay shows it.

use crate::ocr::Word;
use regex::Regex;
use std::sync::OnceLock;

/// How a cover looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverStyle {
    /// A solid box: the pixels underneath are gone. The safe default.
    #[default]
    Solid,
    /// Coarse blocks of the area's colors: looks softer, still unreadable (blocks are a whole
    /// line tall), but less certain than solid for very large text.
    Pixelate,
}

impl std::str::FromStr for CoverStyle {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "solid" => Ok(Self::Solid),
            "pixelate" => Ok(Self::Pixelate),
            other => Err(format!(
                "unknown redaction style `{other}` (solid or pixelate)"
            )),
        }
    }
}

/// Cover `covers` in `picture`.
pub fn apply(picture: &mut image::RgbaImage, covers: &[Cover], style: CoverStyle) {
    let (width, height) = picture.dimensions();

    for cover in covers {
        let left = cover.left.min(width);
        let top = cover.top.min(height);
        let right = (cover.left + cover.width).min(width);
        let bottom = (cover.top + cover.height).min(height);

        match style {
            CoverStyle::Solid => {
                for y in top..bottom {
                    for x in left..right {
                        picture.put_pixel(x, y, image::Rgba([17, 17, 17, 255]));
                    }
                }
            }
            CoverStyle::Pixelate => {
                // Blocks as tall as the covered line: no glyph shape survives.
                let block = (bottom - top).max(8);

                for block_y in (top..bottom).step_by(block as usize) {
                    for block_x in (left..right).step_by(block as usize) {
                        let x_end = (block_x + block).min(right);
                        let y_end = (block_y + block).min(bottom);
                        let mut sum = [0u64; 3];
                        let mut count = 0u64;

                        for y in block_y..y_end {
                            for x in block_x..x_end {
                                let pixel = picture.get_pixel(x, y).0;

                                for channel in 0..3 {
                                    sum[channel] += u64::from(pixel[channel]);
                                }
                                count += 1;
                            }
                        }

                        let average = image::Rgba([
                            (sum[0] / count.max(1)) as u8,
                            (sum[1] / count.max(1)) as u8,
                            (sum[2] / count.max(1)) as u8,
                            255,
                        ]);

                        for y in block_y..y_end {
                            for x in block_x..x_end {
                                picture.put_pixel(x, y, average);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A box to cover, in the same pixels as the words' boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cover {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// Shapes of secrets that are hidden wherever they appear as a whole word.
const SECRET_PATTERNS: [&str; 9] = [
    // Email address.
    r"^[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}$",
    // AWS access key id.
    r"^(AKIA|ASIA|AGPA|AIDA|AROA)[A-Z0-9]{12,}$",
    // Stripe keys.
    r"^(sk|pk|rk)_(live|test)_[A-Za-z0-9]{6,}$",
    // GitHub tokens.
    r"^(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})$",
    // Slack tokens.
    r"^xox[abprs]-[A-Za-z0-9-]{10,}$",
    // GitLab personal access token.
    r"^glpat-[A-Za-z0-9_-]{16,}$",
    // Google API key.
    r"^AIza[0-9A-Za-z_-]{30,}$",
    // JSON Web Token.
    r"^eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}$",
    // Private key block marker.
    r"^-----BEGIN$",
];

/// [`SECRET_PATTERNS`], compiled once. They are constants and a test checks that every one
/// compiles, so none is ever skipped here.
fn patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();

    PATTERNS.get_or_init(|| {
        SECRET_PATTERNS
            .iter()
            .filter_map(|pattern| Regex::new(pattern).ok())
            .collect()
    })
}

/// Labels whose value follows them on the same line.
const LABELS: [&str; 15] = [
    "phone",
    "mobile",
    "tel",
    "ssn",
    "email",
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "credential",
    "private_key",
    "access_key",
];

/// The word without punctuation around it (`"key",` is `key`).
fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| {
        matches!(
            c,
            '"' | '\'' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '`'
        )
    })
}

/// A card number: 13 to 19 digits (spaces and dashes allowed) that pass the Luhn check.
fn card_number(word: &str) -> bool {
    let digits: Vec<u32> = word
        .chars()
        .filter(|c| !matches!(c, ' ' | '-'))
        .map(|c| c.to_digit(10))
        .collect::<Option<_>>()
        .unwrap_or_default();

    if !(13..=19).contains(&digits.len()) {
        return false;
    }

    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 1 {
                if d * 2 > 9 { d * 2 - 9 } else { d * 2 }
            } else {
                d
            }
        })
        .sum();

    sum % 10 == 0
}

/// Long, mixed letters and digits, no spaces: an API key, a hash, a session id.
fn random_token(word: &str) -> bool {
    word.len() >= 24
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '='))
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(|c| c.is_ascii_alphabetic())
}

/// Whether this single word looks sensitive on its own.
pub fn sensitive_word(word: &str) -> bool {
    let word = bare(word);

    // `KEY=value` in one word: judge the value.
    let value = word.split_once('=').map_or(word, |(_, value)| value);

    patterns()
        .iter()
        .any(|pattern| pattern.is_match(word) || pattern.is_match(value))
        || card_number(word)
        || random_token(value)
        || ssn(value)
        || phone_number(value)
        || internal_ip(value)
}

/// A US Social Security number, `123-45-6789`.
fn ssn(word: &str) -> bool {
    let parts: Vec<&str> = word.split('-').collect();

    parts.len() == 3
        && [3, 2, 4]
            .iter()
            .zip(&parts)
            .all(|(length, part)| part.len() == *length && part.bytes().all(|b| b.is_ascii_digit()))
}

/// A phone number in one token: `+9779841234567`, `+1-555-123-4567`, `(555)123-4567`,
/// `555.123.4567`. Nine to fifteen digits, only phone punctuation, and a `+` or separators so
/// a plain number (an id, an amount) is not taken for one.
fn phone_number(word: &str) -> bool {
    let digits = word.bytes().filter(u8::is_ascii_digit).count();
    let allowed = word
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'(' | b')'));
    let shaped = word.starts_with('+')
        || word
            .bytes()
            // `)` too: surrounding punctuation is trimmed first, so `(555)` loses its `(`.
            .filter(|b| matches!(b, b'-' | b'.' | b'(' | b')'))
            .count()
            >= 2;

    // Dates (2026-11-28) and versions (1.2.3) have too few digits; a card number has its own
    // check.
    allowed && shaped && (9..=15).contains(&digits) && !word.contains("..")
}

/// A private, loopback or link-local IPv4 address (an internal network detail), with an
/// optional port: `10.0.0.5`, `192.168.1.20:8080`.
fn internal_ip(word: &str) -> bool {
    let address = word.rsplit_once(':').map_or(word, |(address, port)| {
        if port.bytes().all(|b| b.is_ascii_digit()) {
            address
        } else {
            word
        }
    });
    let Ok(ip) = address.parse::<std::net::Ipv4Addr>() else {
        return false;
    };

    ip.is_private() || ip.is_loopback() || ip.is_link_local()
}

/// Whether this word is a label whose value follows (`PASSWORD:`, `api_key=`, `Token:`).
fn label(word: &str) -> bool {
    let word = bare(word);
    let Some(name) = word.strip_suffix(':').or_else(|| word.strip_suffix('=')) else {
        return false;
    };
    let name = name.to_lowercase();

    LABELS.iter().any(|label| name.contains(label))
}

/// The boxes to cover, padded a little so no edge of a glyph shows.
pub fn covers(words: &[Word]) -> Vec<Cover> {
    let mut out: Vec<Cover> = Vec::new();
    let mut after_label_on: Option<(u32, u32, u32)> = None;
    // The line and right edge of the last cover, to join neighbours: OCR sometimes splits one
    // token in two, and the gap between two boxes would show a sliver of it.
    let mut last: Option<((u32, u32, u32), u32)> = None;

    for word in words {
        if after_label_on.is_some_and(|line| line != word.line) {
            after_label_on = None;
        }

        let inline_secret = word
            .text
            .split_once('=')
            .is_some_and(|(name, value)| !value.is_empty() && label(&format!("{name}=")));

        if after_label_on.is_some() || sensitive_word(&word.text) || inline_secret {
            let pad = (word.height / 6).max(2);
            let cover = Cover {
                left: word.left.saturating_sub(pad),
                top: word.top.saturating_sub(pad),
                width: word.width + 2 * pad,
                height: word.height + 2 * pad,
            };
            let right = cover.left + cover.width;

            match (last, out.last_mut()) {
                (Some((line, edge)), Some(previous))
                    if line == word.line && cover.left <= edge + word.height =>
                {
                    let top = previous.top.min(cover.top);
                    let bottom = (previous.top + previous.height).max(cover.top + cover.height);

                    previous.width = right.max(edge) - previous.left;
                    previous.top = top;
                    previous.height = bottom - top;
                }
                _ => out.push(cover),
            }

            last = Some((word.line, right));
        } else {
            last = None;
        }

        if label(&word.text) {
            after_label_on = Some(word.line);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, line: u32, left: u32) -> Word {
        Word {
            left,
            top: 10,
            width: 50,
            height: 12,
            line: (1, 1, line),
            text: text.to_owned(),
        }
    }

    #[test]
    fn test_redact_patterns_all_compile() {
        // -- Exec & Check
        for pattern in SECRET_PATTERNS {
            assert!(Regex::new(pattern).is_ok(), "invalid pattern {pattern}");
        }

        // -- Check
        assert_eq!(patterns().len(), SECRET_PATTERNS.len());
    }

    #[test]
    fn known_secret_shapes() {
        for secret in [
            "secops-lead@enterprise.io",
            "AKIAIOSFODNN7EXAMPLE",
            "sk_live_51N9x82K9LmPqR7vT",
            "ghp_abcdefghijklmnopqrstuvwxyz0123",
            "xoxb-1234567890-abcdef",
            "glpat-abcdefghijklmnop1234",
            "AIzaSyA1234567890abcdefghijklmnopqrstu",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "4111111111111111",
            "\"AKIAIOSFODNN7EXAMPLE\",",
            "a1b2c3d4e5f6a7b8c9d0e1f2a3b4",
        ] {
            assert!(sensitive_word(secret), "{secret} not caught");
        }
    }

    #[test]
    fn personal_and_network_details() {
        for sensitive in [
            "123-45-6789",
            "+9779841234567",
            "+1-555-123-4567",
            "(555)123-4567",
            "555.123.4567",
            "10.0.0.5",
            "192.168.1.20:8080",
            "172.20.3.4",
            "127.0.0.1",
            "HOST=10.1.2.3",
        ] {
            assert!(sensitive_word(sensitive), "{sensitive} not caught");
        }
    }

    #[test]
    fn numbers_that_are_not_personal() {
        for plain in [
            "2026-11-28",
            "1.2.3",
            "8.8.8.8",
            "1234567890",
            "12:30",
            "v10.0.0.5",
            "123-456-78",
            "$1,299.00",
        ] {
            assert!(!sensitive_word(plain), "{plain} wrongly caught");
        }
    }

    #[test]
    fn ordinary_words_stay() {
        for plain in [
            "kubectl",
            "prod-api-credentials",
            "AWS_ACCESS_KEY_ID:",
            "https://example.com",
            "4111111111111112",
            "2026-11-28",
            "Hello,",
            "internationalization-tests",
        ] {
            assert!(!sensitive_word(plain), "{plain} wrongly caught");
        }
    }

    #[test]
    fn values_after_a_label_are_covered_until_the_line_ends() {
        let words = [
            word("PASSWORD:", 1, 0),
            word("hunter2", 1, 60),
            word("again", 1, 120),
            word("next", 2, 0),
            word("line", 2, 60),
        ];

        let covered = covers(&words);

        // `hunter2` and `again` as one box (left 60 to 170, padded by 2); nothing on line 2.
        assert_eq!(covered.len(), 1);
        assert_eq!(
            (covered[0].left, covered[0].left + covered[0].width),
            (58, 172)
        );
    }

    #[test]
    fn a_token_split_in_two_becomes_one_cover() {
        // `sk_live_51N9x82K9LmPqR7vT` read as `sk_` and `live_51N9x82K9LmPqR7vT` after a label.
        let words = [
            word("SECRET:", 1, 0),
            word("sk_", 1, 60),
            word("live_51N9x82K9LmPqR7vT", 1, 115),
        ];
        let covers = covers(&words);

        assert_eq!(covers.len(), 1);
        assert_eq!((covers[0].left, covers[0].width), (58, 115 + 50 + 2 - 58));
    }

    #[test]
    fn inline_assignments_are_covered() {
        let words = [
            word("DB_PASSWORD=hunter2", 1, 0),
            word("PATH=/usr/bin", 1, 200),
        ];

        assert_eq!(covers(&words).len(), 1);
    }

    #[test]
    fn solid_destroys_and_pixelate_flattens() {
        // A striped area: every other column white.
        let striped = image::RgbaImage::from_fn(40, 10, |x, _| {
            if x % 2 == 0 {
                image::Rgba([255, 255, 255, 255])
            } else {
                image::Rgba([0, 0, 0, 255])
            }
        });
        let cover = Cover {
            left: 0,
            top: 0,
            width: 40,
            height: 10,
        };

        let mut solid = striped.clone();
        apply(&mut solid, &[cover], CoverStyle::Solid);
        assert!(solid.pixels().all(|p| p.0 == [17, 17, 17, 255]));

        let mut pixelated = striped.clone();
        apply(&mut pixelated, &[cover], CoverStyle::Pixelate);
        // Each 10-pixel block is one flat gray: the stripes are gone.
        assert_eq!(pixelated.get_pixel(0, 0), pixelated.get_pixel(9, 9));
        assert_ne!(pixelated.get_pixel(0, 0).0, [255, 255, 255, 255]);

        // Covers past the edge are clipped, not a panic.
        let mut small = image::RgbaImage::new(5, 5);
        apply(&mut small, &[cover], CoverStyle::Pixelate);

        assert_eq!(
            "Pixelate".parse::<CoverStyle>().unwrap(),
            CoverStyle::Pixelate
        );
        assert!("blur".parse::<CoverStyle>().is_err());
    }

    #[test]
    fn covers_are_padded_but_never_negative() {
        let cover = covers(&[word("AKIAIOSFODNN7EXAMPLE", 1, 1)])[0];

        assert_eq!(cover.left, 0);
        assert_eq!(cover.width, 54);
        assert_eq!(cover.top, 8);
    }
}
