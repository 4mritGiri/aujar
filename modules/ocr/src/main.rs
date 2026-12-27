//! Reads one picture for the Android app. In come six numbers of four bytes, how long each of the four models is
//! and how wide and how high the picture, then the models and the dots. Out go the words as JSON. As a program of
//! its own it uses all processors, and gives all its memory back.

use aujar_ocr::{Models, Page, Reader};
use std::{
    error::Error,
    io::{Read, Write},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut from = std::io::stdin().lock();
    let mut number = || {
        let mut bytes = [0; 4];

        from.read_exact(&mut bytes)
            .map(|()| u32::from_be_bytes(bytes) as usize)
    };
    let sizes = [number()?, number()?, number()?, number()?];
    let (wide, high) = (number()?, number()?);
    let mut next = |long: usize| {
        let mut bytes = Vec::with_capacity(long.min(1 << 26));

        (&mut from)
            .take(long as u64)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    };
    let models = Models {
        find: next(sizes[0])?,
        quick: next(sizes[1])?,
        sure: next(sizes[2])?,
        numerals: next(sizes[3])?,
    };
    let dots = next(wide.saturating_mul(high).saturating_mul(4))?;
    let words = Reader::new(models)?.read(Page::new(wide, high, &dots)?)?;

    std::io::stdout().write_all(&serde_json::to_vec(&words)?)?;
    Ok(())
}
