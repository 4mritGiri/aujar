//! Copied files on the clipboard: file managers offer them as a `text/uri-list`
//! (`file:///home/me/a%20b.pdf`, one per line) or GNOME's `x-special/gnome-copied-files`
//! (the same list after a `copy` or `cut` line). Reading turns either into local paths;
//! writing makes a `text/uri-list` that every file manager pastes.

use std::path::{Path, PathBuf};

/// The local paths in a copied-files list. Lines that are not `file://` URIs on this machine
/// (`http://...`, `file://otherhost/...`, comments) are left out.
pub fn parse(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        // GNOME's form starts with what to do; a cut is pasted as a copy here.
        .filter(|line| !matches!(*line, "copy" | "cut"))
        .filter_map(local_path)
        .collect()
}

/// `file:///a/b` or `file://localhost/a/b` as `/a/b`.
fn local_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);

    if !path.starts_with('/') {
        return None;
    }

    let decoded = percent_decode(path)?;

    // A path with a NUL cannot be opened; one with other control characters is suspicious.
    (!decoded.chars().any(|c| c.is_control())).then(|| PathBuf::from(decoded))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;

            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8(out).ok()
}

/// A `text/uri-list` for `paths` (absolute), lines ending in CRLF as the format asks.
pub fn render(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .filter_map(|path| path.to_str())
        .map(|path| format!("file://{}\r\n", percent_encode(path)))
        .collect()
}

/// Escape everything but unreserved characters and `/`.
fn percent_encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());

    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }

    out
}

/// Whether every path is absolute (what the receiving side writes back).
pub fn all_absolute(paths: &[PathBuf]) -> bool {
    !paths.is_empty() && paths.iter().all(|path| Path::new(path).is_absolute())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_uri_lists_and_gnome_copied_files() {
        assert_eq!(
            parse("file:///home/me/a%20b.pdf\r\nfile:///home/me/Photos\r\n"),
            [
                PathBuf::from("/home/me/a b.pdf"),
                PathBuf::from("/home/me/Photos")
            ]
        );
        assert_eq!(
            parse("copy\nfile:///tmp/x.txt\nfile://localhost/tmp/y"),
            [PathBuf::from("/tmp/x.txt"), PathBuf::from("/tmp/y")]
        );
        assert_eq!(parse("cut\nfile:///tmp/x"), [PathBuf::from("/tmp/x")]);
    }

    #[test]
    fn leaves_out_what_is_not_a_local_file() {
        assert!(parse("https://example.com/a.png\n# a comment\n").is_empty());
        assert!(parse("file://otherhost/srv/a").is_empty());
        assert!(parse("file:///tmp/bad%0Aname").is_empty());
        assert!(parse("file:///tmp/broken%zz").is_empty());
        assert!(parse("just some text").is_empty());
    }

    #[test]
    fn writes_what_it_reads() {
        let paths = vec![
            PathBuf::from("/home/me/Downloads/Aujar/Clipboard/a b (1).pdf"),
            PathBuf::from("/home/me/नेपाल"),
        ];
        let text = render(&paths);

        assert!(
            text.starts_with("file:///home/me/Downloads/Aujar/Clipboard/a%20b%20%281%29.pdf\r\n")
        );
        assert_eq!(parse(&text), paths);
        // `/home/me` is not absolute on Windows (no drive); the temp folder is everywhere.
        assert!(all_absolute(&[std::env::temp_dir()]));
        assert!(!all_absolute(&[PathBuf::from("relative")]));
        assert!(!all_absolute(&[]));
    }
}

// endregion: --- Tests
