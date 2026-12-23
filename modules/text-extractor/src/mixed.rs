//! Mixed Nepali and English: Tesseract reading `eng+nep` sometimes takes a Devanagari word for
//! Latin letters (`मिति` comes out as `fafa`), because English is weighed first. In a picture that
//! holds Devanagari, each Latin word Tesseract was unsure of is read again on its own with only
//! the Devanagari languages, and the Devanagari reading replaces it when Tesseract is surer of
//! it (clearly). Only used when both scripts are being read and some Devanagari was found.

use crate::ocr::{self, Word};
use anyhow::{Context, Result};
use image::{GenericImageView, ImageFormat};

/// Tesseract language codes written in Devanagari.
const DEVANAGARI_LANGUAGES: [&str; 4] = ["nep", "hin", "mar", "san"];

/// A Latin word at least this sure (0 to 100) is kept: real English in a Nepali line (`PAN`,
/// `Bank`, `NPR`) usually is.
const SURE: f32 = 88.0;

/// Read again at most this many words per picture, so a large mixed page stays quick.
const MAX_RETRIES: usize = 24;

/// One word from Tesseract's TSV, with how sure Tesseract was.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Scored {
    pub word: Word,
    pub confidence: f32,
}

/// A word read again: `from` (as first read) becomes `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fix {
    pub from: String,
    pub to: String,
}

pub(crate) fn is_devanagari(c: char) -> bool {
    ('\u{0900}'..='\u{097F}').contains(&c) || ('\u{A8E0}'..='\u{A8FF}').contains(&c)
}

pub(crate) fn has_devanagari(text: &str) -> bool {
    text.chars().any(is_devanagari)
}

/// Devanagari letters and signs, not only its digits (`०` is no word).
fn has_devanagari_letters(text: &str) -> bool {
    text.chars()
        .any(|c| is_devanagari(c) && !('\u{0964}'..='\u{096F}').contains(&c))
}

/// The languages being read, split by script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scripts {
    pub devanagari: Vec<String>,
    pub other: Vec<String>,
}

/// `languages` split by script, when Devanagari is read together with another script.
pub(crate) fn devanagari_part(languages: &[String]) -> Option<Scripts> {
    let (devanagari, other): (Vec<String>, Vec<String>) = languages
        .iter()
        .cloned()
        .partition(|code| DEVANAGARI_LANGUAGES.contains(&code.as_str()));

    (!devanagari.is_empty() && !other.is_empty()).then_some(Scripts { devanagari, other })
}

/// Parse Tesseract's TSV keeping each word's confidence.
pub(crate) fn parse_scored(tsv: &str) -> Vec<Scored> {
    let words = ocr::parse_tsv(tsv);
    let confidences = tsv.lines().skip(1).filter_map(|row| {
        let columns: Vec<&str> = row.splitn(12, '\t').collect();

        (columns.len() == 12 && columns[0] == "5" && !columns[11].trim().is_empty())
            .then(|| columns[10].trim().parse::<f32>().unwrap_or(0.0))
    });

    words
        .into_iter()
        .zip(confidences)
        .map(|(word, confidence)| Scored { word, confidence })
        .collect()
}

/// Letters only from the Latin alphabet (punctuation around them allowed), so a candidate
/// for a misread Devanagari word.
fn looks_misread(text: &str) -> bool {
    let core = text.trim_matches(|c: char| !c.is_alphanumeric());

    core.chars().count() >= 2 && core.chars().all(|c| c.is_ascii_alphabetic())
}

/// The Latin words Tesseract was unsure of, when the picture holds Devanagari. Not only on
/// lines with Devanagari: a label misread as Latin (`बैंक:` as `aa:`) can be the only Nepali
/// word on its line.
pub(crate) fn suspects(words: &[Scored]) -> Vec<usize> {
    if !words.iter().any(|scored| has_devanagari(&scored.word.text)) {
        return Vec::new();
    }

    let mut found: Vec<usize> = (0..words.len())
        .filter(|&i| words[i].confidence < SURE && looks_misread(&words[i].word.text))
        .collect();

    // The least sure first, if there are too many.
    found.sort_by(|&a, &b| words[a].confidence.total_cmp(&words[b].confidence));
    found.truncate(MAX_RETRIES);
    found.sort_unstable();
    found
}

/// `word`'s box in `picture`, with a margin, as PNG for Tesseract.
fn crop(picture: &image::DynamicImage, word: &Word) -> Result<Option<Vec<u8>>> {
    let (width, height) = picture.dimensions();
    let pad = (word.height / 3).max(4);
    let left = word.left.saturating_sub(pad);
    let top = word.top.saturating_sub(pad);
    let right = (word.left + word.width + pad).min(width);
    let bottom = (word.top + word.height + pad).min(height);

    if right <= left || bottom <= top {
        return Ok(None);
    }

    let mut png = Vec::new();
    picture
        .crop_imm(left, top, right - left, bottom - top)
        .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
        .context("could not encode a word for Tesseract")?;

    Ok(Some(png))
}

/// Tesseract modes a word is read again in: 8, one word, and 7, one line. Either can fail on a
/// given font where the other reads it well.
const WORD_MODES: [u8; 2] = [8, 7];

/// Read one word's picture with `languages` alone in mode `psm`: the text and how sure
/// Tesseract is (0 when it found nothing).
fn read_word(png: &[u8], languages: &[String], psm: u8) -> Result<(String, f32)> {
    let read = parse_scored(&ocr::recognize_tsv(png, languages, psm)?);

    if read.is_empty() {
        return Ok((String::new(), 0.0));
    }

    let text = read
        .iter()
        .map(|scored| scored.word.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let confidence = read.iter().map(|scored| scored.confidence).sum::<f32>() / read.len() as f32;

    Ok((text, confidence))
}

/// Whether a word's Devanagari reading beats its Latin one. Both come from the same picture
/// in the same mode, so their confidences compare; across runs they do not.
fn devanagari_wins(devanagari: &(String, f32), latin: &(String, f32)) -> bool {
    let (text, sure) = devanagari;

    has_devanagari_letters(text)
        && !text.chars().any(|c| c.is_ascii_alphabetic())
        && *sure >= MIN_DEVANAGARI
        && *sure > latin.1 + MARGIN
}

/// How much surer the Devanagari reading must be than the Latin one, and how sure at least.
const MARGIN: f32 = 5.0;
const MIN_DEVANAGARI: f32 = 60.0;

/// Read the suspect words in `png` again (see the module docs) and correct them in `words`.
/// Returns what changed.
pub(crate) fn correct(png: &[u8], words: &mut [Scored], scripts: &Scripts) -> Result<Vec<Fix>> {
    let suspects = suspects(words);

    if suspects.is_empty() {
        return Ok(Vec::new());
    }

    let picture = image::load_from_memory(png).context("could not decode the prepared picture")?;
    let mut fixes = Vec::new();

    for index in suspects {
        let scored = &mut words[index];
        let Some(word_png) = crop(&picture, &scored.word)? else {
            continue;
        };
        // The surer Devanagari reading of the two modes, then English in that same mode.
        let mut best: Option<(u8, (String, f32))> = None;

        for psm in WORD_MODES {
            let read = read_word(&word_png, &scripts.devanagari, psm)?;

            if devanagari_wins(&read, &(String::new(), 0.0))
                && best.as_ref().is_none_or(|(_, (_, sure))| read.1 > *sure)
            {
                best = Some((psm, read));
            }
        }

        let Some((psm, devanagari)) = best else {
            continue;
        };
        let latin = read_word(&word_png, &scripts.other, psm)?;

        if devanagari_wins(&devanagari, &latin) {
            tracing::debug!(
                from = %scored.word.text,
                to = %devanagari.0,
                devanagari = devanagari.1,
                latin = latin.1,
                "read again as Devanagari"
            );
            fixes.push(Fix {
                from: std::mem::replace(&mut scored.word.text, devanagari.0.clone()),
                to: devanagari.0,
            });
            scored.confidence = devanagari.1;
        }
    }

    Ok(fixes)
}

/// Apply `fixes` to Tesseract's text output: each word that was read again is replaced where
/// it first appears, in reading order.
pub(crate) fn apply(text: &str, fixes: &[Fix]) -> String {
    let mut pending: std::collections::VecDeque<&Fix> = fixes.iter().collect();
    let mut out = Vec::new();

    for line in text.split('\n') {
        let fixed: Vec<String> = line
            .split(' ')
            .map(|token| match pending.front() {
                Some(fix) if fix.from == token => {
                    let to = fix.to.clone();
                    pending.pop_front();
                    to
                }
                _ => token.to_owned(),
            })
            .collect();

        out.push(fixed.join(" "));
    }

    out.join("\n")
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn scored(text: &str, line: u32, confidence: f32) -> Scored {
        Scored {
            word: Word {
                left: 0,
                top: 0,
                width: 10,
                height: 10,
                line: (1, 1, line),
                text: text.to_owned(),
            },
            confidence,
        }
    }

    #[test]
    fn unsure_latin_words_are_suspects_when_there_is_devanagari() {
        let words = [
            scored("fafa", 1, 41.0),
            scored("२०८१/०१/०५", 1, 80.0),
            scored("PAN", 1, 95.0),
            scored("aa:", 2, 30.0),
            scored("Nepal", 2, 97.0),
            scored("12", 3, 20.0),
        ];

        // `PAN` and `Nepal` are sure; `12` is not letters.
        assert_eq!(suspects(&words), [0, 3]);
        // English alone: nothing to look at again.
        assert!(suspects(&[scored("hello", 1, 30.0)]).is_empty());
    }

    #[test]
    fn both_scripts_needed_for_a_second_look() {
        let codes = |list: &[&str]| {
            list.iter()
                .map(|code| (*code).to_owned())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            devanagari_part(&codes(&["eng", "nep"])),
            Some(Scripts {
                devanagari: codes(&["nep"]),
                other: codes(&["eng"]),
            })
        );
        assert_eq!(devanagari_part(&codes(&["nep"])), None);
        assert_eq!(devanagari_part(&codes(&["eng"])), None);
    }

    #[test]
    fn fixes_replace_words_in_reading_order() {
        let fix = |from: &str, to: &str| Fix {
            from: from.to_owned(),
            to: to.to_owned(),
        };
        let fixes = [fix("fafa", "मिति"), fix("aa:", "बैंक:")];

        assert_eq!(
            apply("fafa २०८१\nनाम: Sita\naa: Nepal Bank fafa", &fixes),
            "मिति २०८१\nनाम: Sita\nबैंक: Nepal Bank fafa"
        );
    }

    #[test]
    fn devanagari_must_clearly_beat_latin() {
        let read = |text: &str, sure: f32| (text.to_owned(), sure);

        // Measured on rendered `बैंक:` and `जम्मा` that `eng+nep` read as `adm:` and `OFT`.
        assert!(devanagari_wins(&read("बैंक:", 71.2), &read("aa:", 53.1)));
        assert!(devanagari_wins(&read("जमूमा", 89.4), &read("rs", 41.4)));
        // Real English: Nepali alone makes something up, unsure.
        assert!(!devanagari_wins(&read("का.", 0.0), &read("Sita", 96.2)));
        assert!(!devanagari_wins(&read("1111", 35.9), &read("Nepal", 96.9)));
        // Too close to call, or not Devanagari at all.
        assert!(!devanagari_wins(&read("नाम", 70.0), &read("nam", 67.0)));
        assert!(!devanagari_wins(&read("abc", 90.0), &read("", 0.0)));
        assert!(!devanagari_wins(&read("०", 64.7), &read("", 0.0)));
    }

    #[test]
    fn parses_confidence_from_tsv() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t10\t20\t30\t40\t41.5\tfafa\n\
                   5\t1\t1\t1\t1\t2\t50\t20\t30\t40\t-1\t\n\
                   5\t1\t1\t1\t1\t3\t90\t20\t30\t40\t92\tनाम\n";
        let words = parse_scored(tsv);

        assert_eq!(words.len(), 2);
        assert_eq!(words[0].confidence, 41.5);
        assert_eq!(words[1].word.text, "नाम");
    }
}

// endregion: --- Tests
