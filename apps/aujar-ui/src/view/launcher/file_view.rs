//! What the preview reads from the selected file, off the UI thread: a PDF's pages as pictures
//! ([`crate::pdf_pages`]), and the text in a PDF or a picture for "Copy text" (the PDF's text
//! layer, or else the Text Extractor's OCR, as for a snip).

use super::launcher_view::LauncherView;
use crate::pdf_pages::{self, PAGES_AT_ONCE, Rendered};
use crate::thumbs;
use gpui::{ClipboardItem, Context};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    time::Duration,
};

/// Pages drawn when a PDF is first selected: quick while moving through the results.
const FIRST_PAGES: usize = 3;
/// Pages read by OCR when a PDF has no text layer (a scan).
const OCR_PAGES: usize = 10;
/// A pause before drawing, so arrowing through a list of PDFs does not draw each one.
const SETTLE: Duration = Duration::from_millis(140);

/// A PDF's pages in the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pages {
    /// Not a PDF, or `pdftoppm` is not installed (the first page's thumbnail stands in).
    None,
    Loading,
    Ready(Rendered),
    Failed(String),
}

/// "Copy text" for the selected file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CopyText {
    Idle,
    Working,
    Done(String),
    Failed(String),
}

/// The text of a PDF or picture, shown in the preview instead of its pages ("Text").
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DocText {
    Idle,
    Loading,
    Ready(String),
    Failed(String),
}

#[derive(Debug, Clone)]
pub(crate) struct FileView {
    pub path: PathBuf,
    pub pages: Pages,
    /// Pages wanted so far.
    wanted: usize,
    /// Pages already asked of `pdftoppm` (set while drawing, hence a `Cell`).
    requested: Cell<usize>,
    /// More pages are being drawn (those already drawn stay in view).
    pub loading_more: bool,
    pub copy: CopyText,
    /// "Text" is chosen over "Pages", and the text read so far.
    pub show_text: bool,
    pub text: DocText,
}

/// Whether "Copy text" is offered for a file: PDFs and pictures.
pub(crate) fn has_text_to_copy(path: &Path) -> bool {
    let extension = thumbs::extension_of(path);

    extension == "pdf" || thumbs::is_picture(&extension)
}

impl LauncherView {
    /// The selected file changed (or not): keep what was read for the same file, start over
    /// for another one. Drawing starts when the pane is drawn ([`Self::start_file_pages`]).
    pub(super) fn follow_file(&mut self, path: Option<PathBuf>) {
        if self.file_view.as_ref().map(|view| &view.path) == path.as_ref() {
            return;
        }

        self.file_view = path.map(|path| {
            let pdf = thumbs::extension_of(&path) == "pdf";

            FileView {
                pages: if pdf && pdf_pages::supported() {
                    Pages::Loading
                } else {
                    Pages::None
                },
                path,
                wanted: FIRST_PAGES,
                requested: Cell::new(0),
                loading_more: false,
                copy: CopyText::Idle,
                show_text: false,
                text: DocText::Idle,
            }
        });
    }

    /// Draw the PDF's pages up to the number wanted, unless that is already under way. Called
    /// while drawing the pane; the first pages wait a moment, in case the selection moves on.
    pub(super) fn start_file_pages(&self, cx: &mut Context<Self>) {
        let Some(view) = self.file_view.as_ref() else {
            return;
        };

        if view.pages == Pages::None || view.requested.get() >= view.wanted {
            return;
        }

        let delay = if view.requested.get() == 0 {
            SETTLE
        } else {
            Duration::ZERO
        };

        view.requested.set(view.wanted);

        let path = view.path.clone();
        let wanted = view.wanted;

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;

            let still_here = this
                .update(cx, |this, _| {
                    this.file_view
                        .as_ref()
                        .is_some_and(|view| view.path == path)
                })
                .unwrap_or(false);

            if !still_here {
                return;
            }

            let file = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { pdf_pages::for_file(&file, wanted) })
                .await;

            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.file_view.as_mut().filter(|view| view.path == path) else {
                    return;
                };

                view.loading_more = false;
                view.pages = match result {
                    Ok(rendered) => Pages::Ready(rendered),
                    Err(reason) => Pages::Failed(reason),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// "Show more pages".
    pub(super) fn more_file_pages(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = self.file_view.as_mut() {
            view.wanted += PAGES_AT_ONCE;
            view.loading_more = true;
        }

        cx.notify();
    }

    /// "Pages" / "Text": show the file's text (read the first time) or its pages again.
    pub(super) fn show_file_text(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(view) = self.file_view.as_mut() else {
            return;
        };

        if !has_text_to_copy(&view.path) {
            return;
        }

        view.show_text = on;
        cx.notify();

        if !on || view.text != DocText::Idle {
            return;
        }

        view.text = DocText::Loading;

        let path = view.path.clone();
        let options = extractor_options();

        cx.spawn(async move |this, cx| {
            let file = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { read_text(&file, &options) })
                .await;

            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this.file_view.as_mut().filter(|view| view.path == path) {
                    view.text = match result {
                        Ok((text, _)) => DocText::Ready(text),
                        Err(reason) => DocText::Failed(reason),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The file's text when "Text" is chosen and it has been read.
    pub(super) fn file_text_shown(&self) -> Option<(&Path, &str)> {
        let view = self.file_view.as_ref().filter(|view| view.show_text)?;

        match &view.text {
            DocText::Ready(text) => Some((view.path.as_path(), text.as_str())),
            _ => None,
        }
    }

    /// Read the text of the selected PDF or picture and put it on the clipboard.
    pub(super) fn copy_file_text(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.file_view.as_mut() else {
            return;
        };

        if view.copy == CopyText::Working || !has_text_to_copy(&view.path) {
            return;
        }

        view.copy = CopyText::Working;
        cx.notify();

        let path = view.path.clone();
        let options = extractor_options();

        cx.spawn(async move |this, cx| {
            let file = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { read_text(&file, &options) })
                .await;

            let _ = this.update(cx, |this, cx| {
                let outcome = match result {
                    Ok((text, how)) => {
                        let count = text.chars().count();

                        crate::snip::write_clipboard(cx, ClipboardItem::new_string(text));

                        CopyText::Done(format!("Copied {} characters{how}", thousands(count)))
                    }
                    Err(reason) => CopyText::Failed(reason),
                };

                if let Some(view) = this.file_view.as_mut().filter(|view| view.path == path) {
                    view.copy = outcome;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// How text is read from pictures, as the Text Extractor settings say.
fn extractor_options() -> aujar_text_extractor::Options {
    let settings = aujar_config::Settings::load_or_default().text_extractor;

    aujar_text_extractor::Options {
        engine: settings.engine.parse().unwrap_or_default(),
        languages: settings.languages,
        single_line: false,
        backend: aujar_text_extractor::Backend::Auto,
    }
}

/// The text of a PDF or a picture, and how it was found (said after "Copied N characters").
/// Blocking.
fn read_text(
    path: &Path,
    options: &aujar_text_extractor::Options,
) -> Result<(String, String), String> {
    let ocr = |picture: &Path| {
        aujar_text_extractor::extract_from_file(picture, options)
            .map(|extracted| extracted.text)
            .map_err(|error| format!("{error:#}"))
    };

    if thumbs::extension_of(path) != "pdf" {
        let text = ocr(path)?;

        return if text.trim().is_empty() {
            Err("No text found in this picture.".to_owned())
        } else {
            Ok((text, String::new()))
        };
    }

    if let Some(text) = pdf_pages::text_layer(path) {
        return Ok((text, String::new()));
    }

    // A scan: read the pictures of its first pages.
    if !pdf_pages::supported() {
        return Err("This PDF is a scan; reading it needs poppler-utils.".to_owned());
    }

    let rendered = pdf_pages::for_file(path, OCR_PAGES)?;
    let mut parts = Vec::new();

    for page in &rendered.pages {
        let text = ocr(page)?;

        if !text.trim().is_empty() {
            parts.push(text);
        }
    }

    if parts.is_empty() {
        return Err("No text found in this PDF.".to_owned());
    }

    let read = rendered.pages.len();
    let how = match rendered.total {
        Some(total) if total > read => format!(" from the scan (pages 1\u{2013}{read} of {total})"),
        _ => " from the scan".to_owned(),
    };

    Ok((parts.join("\n\n"), how))
}

/// `12,345`.
fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }

        out.push(digit);
    }

    out
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_get_separators() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn text_is_offered_for_pdfs_and_pictures() {
        assert!(has_text_to_copy(Path::new("/a/Report.PDF")));
        assert!(has_text_to_copy(Path::new("/a/shot.png")));
        assert!(has_text_to_copy(Path::new("/a/id card.jpeg")));
        assert!(!has_text_to_copy(Path::new("/a/notes.txt")));
        assert!(!has_text_to_copy(Path::new("/a/movie.mp4")));
    }

    /// Reads a real file: `AUJAR_TEST_TEXT_FILE=/path/doc.pdf cargo test -- --ignored`.
    #[test]
    #[ignore = "needs poppler or Tesseract and a file"]
    fn a_real_file_is_read() {
        let Ok(path) = std::env::var("AUJAR_TEST_TEXT_FILE") else {
            return;
        };

        let started = std::time::Instant::now();
        let result = read_text(Path::new(&path), &aujar_text_extractor::Options::default());

        match result {
            Ok((text, how)) => println!(
                "{} characters{how} in {:?}: {:?}",
                text.chars().count(),
                started.elapsed(),
                text.chars().take(160).collect::<String>()
            ),
            Err(reason) => println!("failed: {reason}"),
        }
    }
}

// endregion: --- Tests
