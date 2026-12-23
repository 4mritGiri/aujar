//! Recognising text: from the screen, a file or a picture, with the native engine or
//! Tesseract.

use crate::{
    Backend, Engine, capture, languages as langs, layout, mixed, native, ocr, redact, tidy,
};
use anyhow::{Context, Result};
use image::DynamicImage;
use std::path::Path;

/// What to recognise, and how.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// Tesseract language codes (`eng`, `nep`), or `auto` (English and Nepali, whichever are
    /// installed; also what empty means).
    pub languages: Vec<String>,
    /// Join the result into one line.
    pub single_line: bool,
    /// How the area is selected on screen.
    pub backend: Backend,
    /// Which engine reads the text.
    pub engine: Engine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    /// The recognised text, tidied. Empty when the area held no readable text.
    pub text: String,
    /// The languages the engine used (Tesseract codes, or the native engine's tags).
    pub languages: Vec<String>,
    /// `Tesseract`, `Windows OCR` or `Apple Vision`.
    pub engine: &'static str,
}

fn native_unavailable(languages: &[String]) -> anyhow::Error {
    anyhow::anyhow!(
        "{} cannot read {}; set `[text_extractor] engine = \"auto\"` or \"tesseract\"",
        native::native_name().unwrap_or("This platform has no built-in OCR and"),
        if languages.is_empty() {
            "English".to_owned()
        } else {
            languages.join("+")
        }
    )
}

/// The words in `picture` with their boxes in `picture` pixels: the native engine when `engine`
/// allows and it reads the languages, else Tesseract. Also the languages and engine used.
fn words_in(
    picture: &image::RgbaImage,
    languages: &[String],
    engine: Engine,
) -> Result<(Vec<ocr::Word>, Vec<String>, &'static str)> {
    let languages = &langs::effective(languages, engine);

    if engine != Engine::Tesseract {
        match native::recognize(picture, languages) {
            Ok(Some((words, used))) => {
                return Ok((words, used, native::native_name().unwrap_or("native")));
            }
            Ok(None) if engine == Engine::Native => return Err(native_unavailable(languages)),
            Err(error) if engine == Engine::Native => return Err(error),
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "native OCR failed; using Tesseract");
            }
            Ok(None) => {}
        }
    }

    let languages = ocr::resolve_languages(languages, &ocr::languages()?)?;
    let dynamic = DynamicImage::ImageRgba8(picture.clone());
    let (png, factor) = ocr::prepare_scaled(&dynamic)?;
    // Rows, left to right (see `extract_from_image`): a label and its value share a line, which
    // Auto-Redact's `PASSWORD: ...` rule relies on.
    let mut words = mixed::parse_scored(&ocr::recognize_tsv(&png, &languages, ocr::PSM_ROWS)?);

    if words.is_empty() {
        // Sparse text: find as much as possible in no particular order.
        words = mixed::parse_scored(&ocr::recognize_tsv(&png, &languages, 11)?);
    }

    if let Some(scripts) = mixed::devanagari_part(&languages) {
        if let Err(error) = mixed::correct(&png, &mut words, &scripts) {
            tracing::warn!(error = %format!("{error:#}"), "could not check mixed-script words");
        }
    }

    let mut words: Vec<ocr::Word> = words.into_iter().map(|scored| scored.word).collect();

    // Back from the enlarged picture's pixels.
    for word in &mut words {
        word.left /= factor;
        word.top /= factor;
        word.width = word.width.div_ceil(factor);
        word.height = word.height.div_ceil(factor);
    }

    Ok((words, languages, "Tesseract"))
}

/// Recognise the text in a picture (blocking).
pub fn extract_from_image(picture: &DynamicImage, options: &Options) -> Result<Extracted> {
    let options = &Options {
        languages: langs::effective(&options.languages, options.engine),
        ..options.clone()
    };

    if options.engine != Engine::Tesseract {
        match native::recognize(&picture.to_rgba8(), &options.languages) {
            Ok(Some((words, languages))) => {
                return Ok(Extracted {
                    text: tidy(&native::words_to_text(&words), options.single_line),
                    languages,
                    engine: native::native_name().unwrap_or("native"),
                });
            }
            Ok(None) if options.engine == Engine::Native => {
                return Err(native_unavailable(&options.languages));
            }
            Err(error) if options.engine == Engine::Native => return Err(error),
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "native OCR failed; using Tesseract");
            }
            Ok(None) => {}
        }
    }

    // Tesseract's own text output keeps its layout better than words joined back together.
    // Check Tesseract and the languages before the user's picture is processed.
    let languages = ocr::resolve_languages(&options.languages, &ocr::languages()?)?;
    let png = ocr::prepare(picture)?;

    // Read in rows, left to right, as the eye does on a screen: Tesseract's automatic layout
    // (psm 3) splits a form's labels and values into separate columns and can drop coloured
    // values on dark boxes. A small or sparse area can come back empty, so try once more as
    // one uniform block of text.
    let mut raw = ocr::recognize(&png, &languages, ocr::PSM_ROWS)?;

    let mut psm = ocr::PSM_ROWS;

    if raw.trim().is_empty() {
        psm = 6;
        raw = ocr::recognize(&png, &languages, psm)?;
    }

    // Nepali words misread as Latin letters beside Nepali ones: read them again.
    if let Some(scripts) = mixed::devanagari_part(&languages)
        && mixed::has_devanagari(&raw)
    {
        match ocr::recognize_tsv(&png, &languages, psm)
            .map(|tsv| mixed::parse_scored(&tsv))
            .and_then(|mut words| mixed::correct(&png, &mut words, &scripts))
        {
            Ok(fixes) => raw = mixed::apply(&raw, &fixes),
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "could not check mixed-script words");
            }
        }
    }

    Ok(Extracted {
        text: tidy(&raw, options.single_line),
        languages,
        engine: "Tesseract",
    })
}

/// Read `picture` keeping its layout: indented lines and the box of each ([`layout`]). For
/// code and SQL, where indentation matters, and to show what was recognised. Blocking.
pub fn read_layout(
    picture: &image::RgbaImage,
    languages: &[String],
    engine: Engine,
) -> Result<layout::Reading> {
    let (words, languages, engine) = words_in(picture, languages, engine)?;
    let (text, lines) = layout::lay_out(&words);

    Ok(layout::Reading {
        text,
        lines,
        languages,
        engine,
    })
}

/// Cover what looks like secrets or personal data in `picture` ([`redact`]). Returns the
/// covered copy and how many words were covered. Blocking.
pub fn redact_image(
    picture: &image::RgbaImage,
    languages: &[String],
    engine: Engine,
    style: redact::CoverStyle,
) -> Result<(image::RgbaImage, usize)> {
    let (words, _, _) = words_in(picture, languages, engine)?;
    let covers = redact::covers(&words);
    let mut covered = picture.clone();

    redact::apply(&mut covered, &covers, style);

    Ok((covered, covers.len()))
}

/// Recognise the text in a picture file (PNG, JPEG, WebP, ...). Blocking.
pub fn extract_from_file(path: &Path, options: &Options) -> Result<Extracted> {
    let picture = image::open(path)
        .with_context(|| format!("could not read the picture {}", path.display()))?;

    extract_from_image(&picture, options)
}

/// Let the user select an area of the screen and recognise its text.
///
/// Fails with [`Cancelled`](crate::Cancelled) (find it with `error.downcast_ref`) when the user
/// closes the selection without choosing an area.
pub async fn extract_from_screen(options: Options) -> Result<Extracted> {
    tokio::task::spawn_blocking(move || {
        // Fail before the user drags an area that cannot be read afterwards (the native engine
        // needs no Tesseract for the languages it reads).
        let languages = langs::effective(&options.languages, options.engine);
        let native_reads = options.engine != Engine::Tesseract
            && native::native_name().is_some()
            && !langs::needs_tesseract(&languages);
        let languages = if native_reads {
            languages
        } else {
            ocr::resolve_languages(&languages, &ocr::languages()?)?
        };
        let picture = capture::select_area(options.backend)?;

        extract_from_image(
            &picture,
            &Options {
                languages,
                ..options
            },
        )
    })
    .await
    .context("the text extraction task failed")?
}
