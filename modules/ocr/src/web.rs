//! What the page of the phone calls in a browser, and in the app where the program does not run.

use crate::{Line, Models, Page, Reader};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Eyes(Reader);

fn told(fault: impl std::fmt::Display) -> JsError {
    JsError::new(&fault.to_string())
}

#[wasm_bindgen]
impl Eyes {
    /// The files of `models/`.
    #[wasm_bindgen(constructor)]
    pub fn new(find: Vec<u8>, quick: Vec<u8>, sure: Vec<u8>) -> Result<Eyes, JsError> {
        Reader::new(Models { find, quick, sure })
            .map(Self)
            .map_err(told)
    }

    /// Where lines are: five numbers for each, the sides and whether it begins a line. Several workers can read
    /// a part of them each.
    pub fn find(&self, dots: &[u8], wide: usize, high: usize) -> Result<Vec<f32>, JsError> {
        let page = Page::new(wide, high, dots).map_err(told)?;
        let lines = self.0.find(page).map_err(told)?;

        Ok(lines
            .iter()
            .flat_map(
                |Line {
                     at: [left, top, right, bottom],
                     start,
                 }| { [*left, *top, *right, *bottom, f32::from(u8::from(*start))] },
            )
            .collect())
    }

    /// For each line of [`Self::find`] a list of [`crate::Word`], as JSON.
    pub fn words(
        &self,
        dots: &[u8],
        wide: usize,
        high: usize,
        lines: &[f32],
    ) -> Result<String, JsError> {
        let (lines, _) = lines.as_chunks();
        let lines: Vec<Line> = lines
            .iter()
            .map(|&[left, top, right, bottom, start]| Line {
                at: [left, top, right, bottom],
                start: start > 0.5,
            })
            .collect();
        let page = Page::new(wide, high, dots).map_err(told)?;

        serde_json::to_string(&self.0.words(page, &lines).map_err(told)?).map_err(told)
    }
}
