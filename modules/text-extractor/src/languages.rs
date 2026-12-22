//! Which languages to read: `auto` (the default) is English and Nepali together, so a screen
//! that mixes them (a Nepali bank statement, a form, a news page) comes out whole.
//!
//! The operating systems' own engines (Windows OCR, Apple Vision) cannot read Devanagari, so
//! Nepali always goes to Tesseract. `auto` never fails for want of it: without Tesseract's
//! Nepali data (or without Tesseract), it reads English, with the native engine where there is
//! one. Languages named on purpose (`eng+nep`, `hin`) are kept, so a missing one is reported.

use crate::{Engine, native, ocr};

/// The setting that means "English and Nepali, whatever of them can be read".
pub const AUTO: &str = "auto";

/// What `auto` stands for, in Tesseract's codes; English first (it is the most common on
/// screen, and Tesseract weighs the first language most).
pub const AUTO_LANGUAGES: [&str; 2] = ["eng", "nep"];

/// The language codes in `requested` (`eng+nep`, separate entries or both), in order.
pub fn codes(requested: &[String]) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();

    for code in requested
        .iter()
        .flat_map(|entry| entry.split(['+', ',', ' ']))
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        let code = code.to_owned();

        if !codes.contains(&code) {
            codes.push(code);
        }
    }

    codes
}

/// Whether `requested` asks for `auto` (as does asking for nothing).
pub fn is_auto(requested: &[String]) -> bool {
    let codes = codes(requested);

    codes.is_empty() || codes.iter().any(|code| code.eq_ignore_ascii_case(AUTO))
}

/// The languages to read, `auto` worked out. `installed` is Tesseract's languages, `None`
/// without Tesseract. Never empty.
pub fn expand(requested: &[String], installed: Option<&[String]>, engine: Engine) -> Vec<String> {
    let mut chosen: Vec<String> = codes(requested)
        .into_iter()
        .filter(|code| !code.eq_ignore_ascii_case(AUTO))
        .collect();

    if is_auto(requested) {
        for code in AUTO_LANGUAGES {
            // What `auto` adds must be readable: the native engine's languages when only it may
            // be used, else what Tesseract has (English alone without Tesseract: the native
            // engine reads it).
            let readable = match (engine, installed) {
                (Engine::Native, _) => native::native_language(code).is_some(),
                (_, Some(installed)) => installed.iter().any(|have| have == code),
                (_, None) => native::native_language(code).is_some(),
            };

            if readable && !chosen.iter().any(|have| have == code) {
                chosen.push(code.to_owned());
            }
        }
    }

    if chosen.is_empty() {
        chosen.push(ocr::DEFAULT_LANGUAGE.to_owned());
    }

    chosen
}

/// [`expand`] with the Tesseract installed here (asked only when `auto` needs to know).
pub fn effective(requested: &[String], engine: Engine) -> Vec<String> {
    if !is_auto(requested) || engine == Engine::Native {
        return expand(requested, None, engine);
    }

    let installed = ocr::languages().ok();

    expand(requested, installed.as_deref(), engine)
}

/// Whether `languages` include a script the native engine cannot read (so Tesseract must).
pub fn needs_tesseract(languages: &[String]) -> bool {
    native::native_tags(languages).is_empty()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn auto_is_english_and_nepali_when_installed() {
        let installed = strings(&["eng", "hin", "nep"]);

        assert_eq!(
            expand(&strings(&["auto"]), Some(&installed), Engine::Auto),
            ["eng", "nep"]
        );
        // Nothing asked for is auto too.
        assert_eq!(expand(&[], Some(&installed), Engine::Auto), ["eng", "nep"]);
        // Extra languages stay, first.
        assert_eq!(
            expand(&strings(&["hin+auto"]), Some(&installed), Engine::Tesseract),
            ["hin", "eng", "nep"]
        );
    }

    #[test]
    fn auto_reads_what_it_can() {
        // No Nepali data: English.
        assert_eq!(
            expand(&strings(&["auto"]), Some(&strings(&["eng"])), Engine::Auto),
            ["eng"]
        );
        // No Tesseract (Windows, macOS): English, for the native engine.
        assert_eq!(expand(&strings(&["auto"]), None, Engine::Auto), ["eng"]);
        // Only the native engine allowed: what it reads.
        assert_eq!(
            expand(
                &strings(&["auto"]),
                Some(&strings(&["eng", "nep"])),
                Engine::Native
            ),
            ["eng"]
        );
        // Only Nepali installed.
        assert_eq!(
            expand(&strings(&["auto"]), Some(&strings(&["nep"])), Engine::Auto),
            ["nep"]
        );
    }

    #[test]
    fn languages_named_on_purpose_are_kept() {
        // Reported as missing later, rather than quietly dropped.
        assert_eq!(
            expand(
                &strings(&["eng+nep"]),
                Some(&strings(&["eng"])),
                Engine::Auto
            ),
            ["eng", "nep"]
        );
        assert_eq!(
            expand(&strings(&["eng", "eng"]), None, Engine::Auto),
            ["eng"]
        );
        assert!(!is_auto(&strings(&["eng"])));
        assert!(is_auto(&strings(&["AUTO"])));
    }

    #[test]
    fn nepali_needs_tesseract() {
        assert!(needs_tesseract(&strings(&["eng", "nep"])));
        assert!(!needs_tesseract(&strings(&["eng"])));
    }
}

// endregion: --- Tests
