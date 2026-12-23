//! Text Extractor (PowerToys' Text Extractor): select part of the screen and get the text in
//! it, recognised by the operating system's OCR ([`native`]: Windows OCR, Apple Vision) or by
//! Tesseract (Linux, and languages the native engine does not read).
//!
//! [`extract_from_screen`] lets the user drag an area with the desktop's own selection
//! ([`capture`]), enlarges and grays the picture, runs Tesseract on it ([`ocr`]) and tidies
//! the result ([`tidy`]). [`extract_from_file`] does the same for a picture on disk.
//! Copying to the clipboard is left to the caller, which runs in the user's session.

// region:    --- Modules

pub mod codes;
pub mod languages;
pub mod layout;
pub mod native;
pub mod ocr;
pub mod redact;

mod extract;
mod mixed;
mod module;
mod text;

/// Screen capture, window positions and the capture permission now live in `aujar-screen`;
/// they are re-exported here for existing callers.
pub use aujar_screen::{Backend, Cancelled, capture, permission, windows};
pub use extract::{
    Extracted, Options, extract_from_file, extract_from_image, extract_from_screen, read_layout,
    redact_image,
};
pub use module::TextExtractorModule;
pub use native::Engine;
pub use text::tidy;

// endregion: --- Modules
