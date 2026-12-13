//! A PDF's pages as pictures, to read in the preview without opening the document.
//!
//! Poppler's `pdftoppm` draws the pages to `page-NN.png` files in a cache folder, a few at a
//! time; `pdfinfo` says how many there are. NEPSE documents ([`crate::news_doc`]) and PDFs on
//! this computer ([`for_file`]) both use it. Blocking: run these off the UI thread.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::support::files::{cache_dir, modified_secs, on_path};

/// Pages drawn at a time ("Show more pages" draws the next ones).
pub const PAGES_AT_ONCE: usize = 10;
/// Long side of a page picture, in pixels: sharp at the widest preview.
const PAGE_PIXELS: &str = "1400";
/// Documents on this computer whose pages are kept; the oldest go first.
const KEEP_FILES: usize = 60;

/// The pages drawn so far, and how many the document has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub pages: Vec<PathBuf>,
    pub total: Option<usize>,
}

/// Whether pages can be drawn here.
pub fn supported() -> bool {
    on_path("pdftoppm")
}

/// Draw the pages of `pdf` up to `upto` (counting from 1) into `folder`, keeping those drawn
/// before.
pub fn render(pdf: &Path, folder: &Path, upto: usize) -> Result<Rendered, String> {
    fs::create_dir_all(folder).map_err(|_| "Cannot write to the cache folder.".to_owned())?;

    let total = page_count(pdf);
    let upto = total.map_or(upto, |total| upto.min(total)).max(1);
    let drawn = drawn_pages(folder);

    if drawn.len() < upto {
        draw(pdf, folder, drawn.len() + 1, upto)?;
    }

    let pages: Vec<PathBuf> = drawn_pages(folder).into_iter().take(upto).collect();

    if pages.is_empty() {
        return Err("The document has no pages that can be shown.".to_owned());
    }

    Ok(Rendered { pages, total })
}

/// The pages of a PDF on this computer, cached under `<cache>/aujar/file-pages/` until the file
/// changes.
pub fn for_file(pdf: &Path, upto: usize) -> Result<Rendered, String> {
    let folder = file_folder(pdf);
    let fresh = !folder.is_dir();
    let rendered = render(pdf, &folder, upto);

    if fresh {
        prune(&cache_dir().join("file-pages"), KEEP_FILES);
    }

    rendered
}

/// The cache folder of a file's pages: a new one when the file is modified.
pub fn file_folder(pdf: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    pdf.hash(&mut hasher);
    modified_secs(pdf).hash(&mut hasher);

    cache_dir()
        .join("file-pages")
        .join(format!("{:016x}", hasher.finish()))
}

/// Keep the `keep` most recently used folders in `root` and remove the rest.
pub fn prune(root: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };

    let mut folders: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| {
            let used = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);

            (used, entry.path())
        })
        .collect();

    if folders.len() <= keep {
        return;
    }

    folders.sort_by_key(|(used, _)| std::cmp::Reverse(*used));

    for (_, folder) in folders.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(folder);
    }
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
        .arg("--")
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
        Err("The document could not be drawn (it may be damaged or locked).".to_owned())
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

/// The text of a PDF from poppler's `pdftotext`, page breaks kept as blank lines. `None` when
/// the tool is missing or the document has no text layer (a scan).
pub fn text_layer(pdf: &Path) -> Option<String> {
    let output = Command::new("pdftotext")
        .args(["-layout", "-enc", "UTF-8", "--"])
        .arg(pdf)
        .arg("-")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;

    let text = tidy_text(&String::from_utf8_lossy(&output.stdout));

    has_words(&text).then_some(text)
}

/// Form feeds become blank lines, trailing spaces go, and runs of blank lines shrink to one.
fn tidy_text(raw: &str) -> String {
    let mut out: Vec<&str> = Vec::new();

    for line in raw.split(['\n', '\u{c}']).map(str::trim_end) {
        if line.is_empty() && out.last().is_none_or(|last| last.is_empty()) {
            continue;
        }

        out.push(line);
    }

    while out.last().is_some_and(|last| last.is_empty()) {
        out.pop();
    }

    out.join("\n")
}

/// Enough letters to be real text, not the stray marks a scan's text layer sometimes has.
fn has_words(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphanumeric()).count() >= 20
}

// region:    --- Tests

#[cfg(test)]
#[path = "pdf_pages_tests.rs"]
mod tests;

// endregion: --- Tests
