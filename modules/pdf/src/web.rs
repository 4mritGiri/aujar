//! What the page of the phone calls.

use crate::{
    Fault, Picture, code, edit, missed, read, ruled, scan, totals,
    words::{self, Word},
};
use wasm_bindgen::prelude::*;

fn failed(fault: impl std::fmt::Display) -> JsError {
    JsError::new(&fault.to_string())
}

/// Dots for a canvas.
#[wasm_bindgen]
pub struct Dots(Picture);

#[wasm_bindgen]
impl Dots {
    #[wasm_bindgen(getter)]
    pub fn wide(&self) -> usize {
        self.0.wide
    }

    #[wasm_bindgen(getter)]
    pub fn high(&self) -> usize {
        self.0.high
    }

    pub fn take(self) -> Vec<u8> {
        self.0.dots
    }
}

#[wasm_bindgen]
pub struct Book(read::Book);

#[wasm_bindgen]
impl Book {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>, password: &str) -> Result<Book, JsError> {
        read::Book::open(bytes, password).map(Self).map_err(failed)
    }

    /// Width and height of each page, one after the other.
    pub fn sizes(&self) -> Vec<f32> {
        self.0
            .sizes()
            .into_iter()
            .flat_map(|(wide, high)| [wide, high])
            .collect()
    }

    pub fn draw(&self, at: usize, wide: f32) -> Result<Dots, JsError> {
        self.0.draw(at, wide).map(Dots).map_err(failed)
    }
}

#[wasm_bindgen]
#[derive(Default)]
pub struct Making(edit::Making);

#[wasm_bindgen]
impl Making {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Making {
        Self::default()
    }

    pub fn file(&mut self, bytes: &[u8], password: &str) -> Result<usize, JsError> {
        self.0.add_file(bytes, password).map_err(failed)
    }

    pub fn jpeg(&mut self, bytes: Vec<u8>) -> Result<usize, JsError> {
        self.0.add_jpeg(bytes).map_err(failed)
    }

    pub fn dots(&mut self, dots: Vec<u8>, wide: usize, high: usize) -> Result<usize, JsError> {
        let picture = Picture::new(wide, high, dots).ok_or_else(|| failed(Fault::Picture))?;

        self.0.add_picture(&picture).map_err(failed)
    }

    /// `plan` is an [`edit::Plan`] as JSON.
    pub fn finish(self, plan: &str) -> Result<Vec<u8>, JsError> {
        let plan = serde_json::from_str(plan).map_err(failed)?;

        self.0.finish(&plan).map_err(failed)
    }
}

/// A photo of paper.
#[wasm_bindgen]
pub struct Photo(Picture);

#[wasm_bindgen]
impl Photo {
    #[wasm_bindgen(constructor)]
    pub fn new(dots: Vec<u8>, wide: usize, high: usize) -> Result<Photo, JsError> {
        Picture::new(wide, high, dots)
            .map(Self)
            .ok_or_else(|| failed(Fault::Picture))
    }

    /// Four times left and top, as parts of the photo. `hint` is where the camera saw the paper just before.
    pub fn corners(&self, hint: Option<Vec<f32>>) -> Vec<f32> {
        let hint = match hint.as_deref() {
            Some(&[a, b, c, d, e, f, g, h]) => Some([(a, b), (c, d), (e, f), (g, h)]),
            _ => None,
        };

        scan::corners_near(&self.0, hint)
            .into_iter()
            .flat_map(|(x, y)| [x, y])
            .collect()
    }

    pub fn page(
        &self,
        corners: &[f32],
        look: &str,
        turns: usize,
        largest: usize,
    ) -> Result<Dots, JsError> {
        let &[a, b, c, d, e, f, g, h] = corners else {
            return Err(failed(Fault::Picture));
        };
        let mut corners = [(a, b), (c, d), (e, f), (g, h)];

        // A quarter to the right: what was at the bottom left is at the top left.
        corners.rotate_right(turns % 4);

        let mut page = scan::flatten(&self.0, corners, largest);

        scan::clean(
            &mut page,
            match look {
                "clean" => scan::Look::Clean,
                "gray" => scan::Look::Gray,
                "ink" => scan::Look::Ink,
                _ => scan::Look::Photo,
            },
        );
        Ok(Dots(page))
    }
}

/// What was read on a page, made ready.
#[wasm_bindgen]
pub struct Reading {
    text: String,
    words: String,
}

#[wasm_bindgen]
impl Reading {
    /// As Markdown.
    #[wasm_bindgen(getter)]
    pub fn text(&self) -> String {
        self.text.clone()
    }

    /// A list of [`words::Word`] as JSON.
    #[wasm_bindgen(getter)]
    pub fn words(&self) -> String {
        self.words.clone()
    }
}

/// The longer side of a page with a table, as it is read.
const READ_TABLE: usize = 2600;

/// A page for reading, without the lines of its tables ([`ruled`]), and what was read badly ([`missed`]).
#[wasm_bindgen]
pub struct Paper {
    page: Picture,
    lines: Vec<[f32; 4]>,
    words: Vec<Word>,
    places: Vec<missed::Place>,
    own_digits: bool,
}

#[wasm_bindgen]
impl Paper {
    #[wasm_bindgen(constructor)]
    pub fn new(dots: Vec<u8>, wide: usize, high: usize) -> Result<Paper, JsError> {
        let page = Picture::new(wide, high, dots).ok_or_else(|| failed(Fault::Picture))?;
        let (page, lines) = ruled::for_reading(page, READ_TABLE);

        Ok(Self {
            page,
            lines,
            words: Vec::new(),
            places: Vec::new(),
            own_digits: false,
        })
    }

    pub fn page(&self) -> Dots {
        Dots(self.page.clone())
    }

    /// From where to where the tables with lines go down the page, one after the other.
    pub fn tables(&self) -> Vec<f32> {
        ruled::tables(&self.page, &self.lines)
    }

    /// Both have a list of [`words::Word`] for each part of the page, from above, as JSON: read with Latin
    /// letters, and with Devanagari. What comes back has to be read too, if there is something.
    pub fn read(&mut self, latin: &str, devanagari: &str) -> Result<Option<Dots>, JsError> {
        let parts = |json: &str| serde_json::from_str::<Vec<Vec<Word>>>(json).map_err(failed);

        let devanagari = parts(devanagari)?;

        self.own_digits = words::has_own_digits(&devanagari.concat());
        self.words = parts(latin)?
            .into_iter()
            .zip(devanagari)
            .flat_map(|(latin, devanagari)| words::merge_of(latin, devanagari, self.own_digits))
            .collect();

        Ok(
            missed::sheet(&self.page, &self.words, &self.lines).map(|(sheet, places)| {
                self.places = places;
                Dots(sheet)
            }),
        )
    }

    /// Whether what [`Self::read`] gave is to be read with Devanagari.
    pub fn is_devanagari(&self) -> bool {
        self.own_digits
    }

    /// The words of what [`Self::read`] gave.
    pub fn more(&mut self, words: &str) -> Result<(), JsError> {
        let more = serde_json::from_str(words).map_err(failed)?;

        self.words = missed::with(std::mem::take(&mut self.words), more, &self.places);
        Ok(())
    }

    pub fn reading(&self) -> Result<Reading, JsError> {
        Ok(Reading {
            text: words::text_of(&self.words, self.page.wide as f32, &self.lines),
            words: serde_json::to_string(&words::clear(&self.words)).map_err(failed)?,
        })
    }
}

/// The sums in the tables of a text: a list of [`totals::Check`] as JSON.
#[wasm_bindgen]
pub fn sums(text: &str) -> Result<String, JsError> {
    serde_json::to_string(&totals::check(text)).map_err(failed)
}

/// The text with another number in a cell of a table.
#[wasm_bindgen]
pub fn put_number(text: &str, table: usize, row: usize, column: usize, new: &str) -> String {
    totals::put(text, table, row, column, new)
}

/// How light it is, and where the paper is when it is in sight: what the camera sees, looked at many
/// times a second. `before` is where it was the last time, or nothing.
#[wasm_bindgen]
pub fn look(dots: Vec<u8>, wide: usize, high: usize, before: &[f32]) -> Vec<f32> {
    let Some(seen) = Picture::new(wide, high, dots) else {
        return Vec::new();
    };
    let mut out = vec![scan::light(&seen)];

    let before = match before {
        &[a, b, c, d, e, f, g, h] => Some([(a, b), (c, d), (e, f), (g, h)]),
        _ => None,
    };

    out.extend(
        scan::find_again(&seen, before)
            .into_iter()
            .flatten()
            .flat_map(|(x, y)| [x, y]),
    );
    out
}

/// A QR code in what the camera sees.
#[wasm_bindgen]
pub struct Code(code::Code);

#[wasm_bindgen]
impl Code {
    #[wasm_bindgen(getter)]
    pub fn words(&self) -> String {
        self.0.words.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn corners(&self) -> Vec<f32> {
        self.0.corners.iter().flat_map(|(x, y)| [*x, *y]).collect()
    }
}

#[wasm_bindgen]
pub fn read_code(dots: Vec<u8>, wide: usize, high: usize, too: bool) -> Option<Code> {
    code::read(&Picture::new(wide, high, dots)?, too).map(Code)
}

/// What makes the paper white that was found: how many hundredths of it are in a shadow, and then the dots of a
/// picture as large as the one that was given.
#[wasm_bindgen]
pub fn shade(dots: Vec<u8>, wide: usize, high: usize, corners: &[f32]) -> Vec<u8> {
    let &[a, b, c, d, e, f, g, h] = corners else {
        return Vec::new();
    };

    Picture::new(wide, high, dots)
        .and_then(|seen| scan::shade(&seen, &[(a, b), (c, d), (e, f), (g, h)]))
        .map(|(map, share)| {
            let mut out = vec![(share * 100.0) as u8];

            out.extend(map.dots);
            out
        })
        .unwrap_or_default()
}
