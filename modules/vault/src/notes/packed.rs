//! ZIP archives with XML in them, as office documents and e-books are. Only what is needed of
//! both is read, and nothing in the file is trusted: every place is checked and sizes have limits.

use std::io::Read as _;

/// The largest part that is unpacked.
const MAX_PART: usize = 32 * 1024 * 1024;

// region:    --- ZIP

fn number(file: &[u8], at: usize, bytes: usize) -> Option<usize> {
    let part = file.get(at..at.checked_add(bytes)?)?;

    Some(
        part.iter()
            .rev()
            .fold(0, |sum, byte| (sum << 8) | usize::from(*byte)),
    )
}

fn broken() -> String {
    "it is damaged, or of another kind".to_owned()
}

/// Where a file in the archive is, and how it is kept.
struct Entry<'a> {
    name: &'a [u8],
    flags: usize,
    method: usize,
    packed: usize,
    start: usize,
}

fn entries(file: &[u8]) -> Result<Vec<Entry<'_>>, String> {
    // The list of the files is at the end, before a remark of at most 64 KB.
    let from = file.len().saturating_sub(22 + 0xffff);
    let end = file[from..]
        .windows(4)
        .rposition(|four| four == b"PK\x05\x06")
        .map(|at| from + at)
        .ok_or_else(broken)?;
    let count = number(file, end + 10, 2).ok_or_else(broken)?;
    let mut at = number(file, end + 16, 4).ok_or_else(broken)?;
    let mut out = Vec::new();

    for _ in 0..count {
        let get = |offset: usize, bytes: usize| number(file, at + offset, bytes);
        let entry = (|| {
            if file.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }

            let (name, extra, remark) = (get(28, 2)?, get(30, 2)?, get(32, 2)?);

            Some((
                Entry {
                    name: file.get(at + 46..at + 46 + name)?,
                    flags: get(8, 2)?,
                    method: get(10, 2)?,
                    packed: get(20, 4)?,
                    start: get(42, 4)?,
                },
                46 + name + extra + remark,
            ))
        })();
        let (entry, long) = entry.ok_or_else(broken)?;

        out.push(entry);
        at += long;
    }

    Ok(out)
}

/// The names of the files in the archive.
pub(super) fn names(file: &[u8]) -> Result<Vec<String>, String> {
    Ok(entries(file)?
        .iter()
        .map(|entry| String::from_utf8_lossy(entry.name).into_owned())
        .collect())
}

/// The file `name` in the archive.
pub(super) fn bytes(file: &[u8], name: &str) -> Result<Option<Vec<u8>>, String> {
    let Some(entry) = entries(file)?
        .into_iter()
        .find(|entry| entry.name == name.as_bytes())
    else {
        return Ok(None);
    };

    if entry.flags & 1 != 0 {
        return Err("it is encrypted".to_owned());
    }

    // The entry's own head can have other lengths than the list.
    let data = (|| {
        let start = entry.start;
        let skip = 30 + number(file, start + 26, 2)? + number(file, start + 28, 2)?;

        file.get(start + skip..(start + skip).checked_add(entry.packed)?)
    })()
    .ok_or_else(broken)?;
    let mut bytes = Vec::new();
    let read = match entry.method {
        0 => data.take(MAX_PART as u64 + 1).read_to_end(&mut bytes),
        8 => flate2::read::DeflateDecoder::new(data)
            .take(MAX_PART as u64 + 1)
            .read_to_end(&mut bytes),
        _ => return Err(broken()),
    };

    read.map_err(|_| broken())?;

    if bytes.len() > MAX_PART {
        return Err("it is too large".to_owned());
    }

    Ok(Some(bytes))
}

/// The same as text.
pub(super) fn text(file: &[u8], name: &str) -> Result<Option<String>, String> {
    bytes(file, name)?
        .map(|bytes| {
            String::from_utf8(bytes)
                .map(|text| text.trim_start_matches('\u{feff}').to_owned())
                .map_err(|_| broken())
        })
        .transpose()
}

// endregion: --- ZIP

// region:    --- XML

pub(super) enum Token<'a> {
    /// Its name without the prefix, and all its attributes.
    Open(&'a str, &'a str),
    Close(&'a str),
    Text(&'a str),
}

pub(super) fn bare(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The tags and texts of `xml`. `<a/>` is an [`Token::Open`] and a [`Token::Close`].
pub(super) fn tokens(xml: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = xml;
    let mut close: Option<&str> = None;

    std::iter::from_fn(move || {
        loop {
            if let Some(name) = close.take() {
                return Some(Token::Close(name));
            }

            if rest.is_empty() {
                return None;
            }

            let Some(tag) = rest.strip_prefix('<') else {
                let end = rest.find('<').unwrap_or(rest.len());
                let (text, after) = rest.split_at(end);

                rest = after;
                return Some(Token::Text(text));
            };

            if let Some(comment) = tag.strip_prefix("!--") {
                rest = comment.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }

            let Some((inside, after)) = tag.split_once('>') else {
                rest = "";
                return None;
            };

            rest = after;

            if inside.starts_with(['?', '!']) {
                continue;
            }

            if let Some(name) = inside.strip_prefix('/') {
                return Some(Token::Close(bare(name.trim())));
            }

            let (inside, alone) = match inside.strip_suffix('/') {
                Some(inside) => (inside, true),
                None => (inside, false),
            };
            let (name, attributes) = inside
                .split_once(char::is_whitespace)
                .unwrap_or((inside, ""));

            close = alone.then_some(bare(name));
            return Some(Token::Open(bare(name), attributes));
        }
    })
}

/// The value of the attribute `name`, whatever its prefix.
pub(super) fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;

    while let Some((key, after)) = rest.split_once('=') {
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, next) = after[1..].split_once(quote)?;

        if bare(key.trim()) == name {
            return Some(plain(value));
        }

        rest = next;
    }

    None
}

/// `text` with `&amp;` and the like as the letters they stand for.
pub(super) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);

        let letter = after.split_once(';').and_then(|(name, next)| {
            let letter = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = name.strip_prefix('#')?;
                    let code = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };

                    char::from_u32(code)?
                }
            };

            Some((letter, next))
        });

        match letter {
            Some((letter, next)) => {
                out.push(letter);
                rest = next;
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }

    out.push_str(rest);
    out
}

// endregion: --- XML
