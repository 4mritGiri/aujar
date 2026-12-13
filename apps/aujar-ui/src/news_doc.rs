//! A NEPSE news item's official document, shown as page pictures in the preview.
//!
//! The PDF is fetched with `curl` (HTTPS only, NEPSE's own site only, 20 MB at most) into
//! `~/.cache/aujar/nepse-docs/<hash>/`, and its pages are drawn to PNG files beside it with
//! poppler's `pdftoppm` ([`crate::pdf_pages`]), a few at a time. Everything stays in the cache, so a second look is
//! instant. Blocking: run these off the UI thread.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::pdf_pages::{self, Rendered};
use crate::support::files::{cache_dir, on_path};

/// The only site documents are fetched from.
const SITE: &str = "https://nepalstock.com.np/";
/// Largest document fetched.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Whether documents can be shown here: `curl` fetches, `pdftoppm` draws.
pub fn supported() -> bool {
    on_path("curl") && pdf_pages::supported()
}

/// Whether `link` may be fetched: an `https` address on NEPSE's site with nothing that could
/// confuse a command line.
pub fn allowed(link: &str) -> bool {
    link.starts_with(SITE)
        && link.len() <= 2048
        && !link
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\'))
}

/// The cache folder for `link`.
fn folder_for(link: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    link.hash(&mut hasher);

    cache_dir()
        .join("nepse-docs")
        .join(format!("{:016x}", hasher.finish()))
}

/// Fetch the document (once) and draw pages up to `upto` (counting from 1).
pub fn pages(link: &str, upto: usize) -> Result<Rendered, String> {
    if !allowed(link) {
        return Err("This document is not on NEPSE's site.".to_owned());
    }

    let folder = folder_for(link);
    let pdf = folder.join("document.pdf");

    if !pdf.is_file() {
        fs::create_dir_all(&folder).map_err(|_| "Cannot write to the cache folder.".to_owned())?;
        download(link, &pdf)?;
    }

    pdf_pages::render(&pdf, &folder, upto)
}

fn download(link: &str, pdf: &Path) -> Result<(), String> {
    let part = pdf.with_extension("part");
    let output = Command::new("curl")
        .args([
            "-sS",
            "--location",
            "--http1.1",
            "--max-time",
            "60",
            "--max-filesize",
            &MAX_BYTES.to_string(),
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--fail",
            "--user-agent",
            "Mozilla/5.0 (X11; Linux x86_64) aujar/0.1",
            "--output",
        ])
        .arg(&part)
        .args(["--", link])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "`curl` is not installed.".to_owned())?;

    if !output.success() {
        let _ = fs::remove_file(&part);

        return Err(match output.code() {
            Some(6 | 7) => "No internet connection.".to_owned(),
            Some(28) => "NEPSE's site did not answer in time.".to_owned(),
            Some(63) => "The document is larger than 20 MB.".to_owned(),
            Some(22) => "NEPSE's site does not have this document any more.".to_owned(),
            _ => "The document could not be fetched.".to_owned(),
        });
    }

    if !is_pdf(&part) {
        let _ = fs::remove_file(&part);

        return Err("NEPSE's site sent something that is not a PDF.".to_owned());
    }

    fs::rename(&part, pdf).map_err(|_| "Cannot write to the cache folder.".to_owned())
}

fn is_pdf(path: &Path) -> bool {
    use std::io::Read;

    let mut magic = [0u8; 5];

    fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut magic))
        .is_ok()
        && &magic == b"%PDF-"
}

// region:    --- Tests

#[cfg(test)]
#[path = "news_doc_tests.rs"]
mod tests;

// endregion: --- Tests
