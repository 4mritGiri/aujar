//! `cut MODEL FROM TO`: take the background out of one picture.

use aujar_cutout::{Cutter, Size};
use std::{error::Error, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args().skip(1);
    let mut next = || words.next().ok_or("cut MODEL FROM TO");
    let cutter = Cutter::new(std::fs::read(next()?)?)?;
    let mut picture = image::open(next()?)?.to_rgba8();
    let size = Size {
        wide: picture.width() as usize,
        high: picture.height() as usize,
    };
    let start = Instant::now();

    cutter.cut(&mut picture, size)?;
    eprintln!("{} ms", start.elapsed().as_millis());
    picture.save(next()?)?;
    Ok(())
}
