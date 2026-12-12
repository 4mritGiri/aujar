//! A NEPSE news item's official document, shown as page pictures in the preview.
//!
//! The PDF is fetched with `curl` (HTTPS only, NEPSE's own site only, 20 MB at most) into
//! `~/.cache/aujar/nepse-docs/<hash>/`, and its pages are drawn to PNG files beside it with
//! poppler's `pdftoppm`, a few at a time. Everything stays in the cache, so a second look is
//! instant. Blocking: run these off the UI thread.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::support::files::{cache_dir, on_path};

/// The only site documents are fetched from.
const SITE: &str = "https://nepalstock.com.np/";
/// Largest document fetched.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Pages drawn at a time ("Show more pages" draws the next ones).
pub const PAGES_AT_ONCE: usize = 10;
/// Long side of a page picture, in pixels: sharp at the widest preview.
const PAGE_PIXELS: &str = "1400";

/// The pages drawn so far, and how many the document has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub pages: Vec<PathBuf>,
    pub total: Option<usize>,
}

/// Whether documents can be shown here: `curl` fetches, `pdftoppm` draws.
pub fn supported() -> bool {
    on_path("curl") && on_path("pdftoppm")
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

    let total = page_count(&pdf);
    let upto = total.map_or(upto, |total| upto.min(total)).max(1);
    let drawn = drawn_pages(&folder);

    if drawn.len() < upto {
        draw(&pdf, &folder, drawn.len() + 1, upto)?;
    }

    let pages: Vec<PathBuf> = drawn_pages(&folder).into_iter().take(upto).collect();

    if pages.is_empty() {
        return Err("The document has no pages that can be shown.".to_owned());
    }

    Ok(Rendered { pages, total })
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

/// `Pages: 12` from poppler's `pdfinfo`, when it is installed.
fn page_count(pdf: &Path) -> Option<usize> {
    let output = Command::new("pdfinfo")
        .arg(pdf)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    parse_page_count(&String::from_utf8_lossy(&output.stdout))
}

fn parse_page_count(info: &str) -> Option<usize> {
    info.lines()
        .find_map(|line| line.strip_prefix("Pages:"))
        .and_then(|count| count.trim().parse().ok())
}

fn draw(pdf: &Path, folder: &Path, first: usize, last: usize) -> Result<(), String> {
    let status = Command::new("pdftoppm")
        .args(["-png", "-scale-to", PAGE_PIXELS, "-f"])
        .arg(first.to_string())
        .arg("-l")
        .arg(last.to_string())
        .arg(pdf)
        .arg(folder.join("page"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "poppler's `pdftoppm` is not installed.".to_owned())?;

    if status.success() {
        Ok(())
    } else {
        Err("The document could not be drawn (it may be damaged).".to_owned())
    }
}

/// The page pictures in `folder`, in page order (`page-1.png`, `page-01.png`, ...).
fn drawn_pages(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };

    let mut pages: Vec<(usize, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();

            page_number(&name).map(|number| (number, entry.path()))
        })
        .collect();

    pages.sort();
    pages.dedup_by_key(|(number, _)| *number);

    // Only an unbroken run from page 1: a gap would show pages out of place.
    pages
        .into_iter()
        .enumerate()
        .take_while(|(index, (number, _))| *number == index + 1)
        .map(|(_, (_, path))| path)
        .collect()
}

/// `page-07.png` → 7.
fn page_number(name: &str) -> Option<usize> {
    name.strip_prefix("page-")?
        .strip_suffix(".png")?
        .parse()
        .ok()
}

// region:    --- Tests

#[cfg(test)]
#[path = "news_doc_tests.rs"]
mod tests;

// endregion: --- Tests
