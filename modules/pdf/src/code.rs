//! QR codes in what the camera sees.

use crate::{Picture, scan::Point};

pub struct Code {
    pub words: String,
    /// Where it is, as parts of the width and height: at its top left, then clockwise.
    pub corners: [Point; 4],
}

/// The first code that can be read: black on white, or else white on black when that is wanted `too`. It takes as
/// long again.
pub fn read(photo: &Picture, too: bool) -> Option<Code> {
    look(photo, false).or_else(|| too.then(|| look(photo, true)).flatten())
}

fn look(photo: &Picture, other_way: bool) -> Option<Code> {
    let gray = |x: usize, y: usize| {
        let at = (y * photo.wide + x) * 4;
        let dot = &photo.dots[at..at + 3];
        let light =
            (u32::from(dot[0]) * 77 + u32::from(dot[1]) * 151 + u32::from(dot[2]) * 28) >> 8;

        if other_way {
            255 - light as u8
        } else {
            light as u8
        }
    };

    rqrr::PreparedImage::prepare_from_greyscale(photo.wide, photo.high, gray)
        .detect_grids()
        .iter()
        .find_map(|grid| {
            let (_, words) = grid.decode().ok()?;

            (!words.is_empty()).then(|| Code {
                words,
                corners: grid.bounds.map(|at| {
                    (
                        (at.x as f32 / photo.wide as f32).clamp(0.0, 1.0),
                        (at.y as f32 / photo.high as f32).clamp(0.0, 1.0),
                    )
                }),
            })
        })
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// A code of `words`, at 60 from the left and 40 from the top.
    fn picture(words: &str, black: u8, white: u8) -> Picture {
        const DOT: usize = 6;

        let code = qrcode::QrCode::new(words).unwrap();
        let side = code.width();
        let (wide, high) = (side * DOT + 160, side * DOT + 120);
        let mut dots = vec![white; wide * high * 4];

        for y in 0..side * DOT {
            for x in 0..side * DOT {
                if code[(x / DOT, y / DOT)] == qrcode::Color::Dark {
                    let at = ((y + 40) * wide + x + 60) * 4;

                    dots[at..at + 3].fill(black);
                }
            }
        }

        Picture::new(wide, high, dots).unwrap()
    }

    #[test]
    fn codes_are_read_where_they_are() {
        for (black, white) in [(20, 235), (240, 30)] {
            let photo = picture("WIFI:T:WPA;S:Sita's home;P:चिया;;", black, white);
            let code = read(&photo, true).unwrap();

            assert_eq!(code.words, "WIFI:T:WPA;S:Sita's home;P:चिया;;");
            assert!((code.corners[0].0 * photo.wide as f32 - 60.0).abs() < 6.0);
            assert!((code.corners[0].1 * photo.high as f32 - 40.0).abs() < 6.0);
        }
    }

    #[test]
    fn paper_without_a_code_has_none() {
        let empty = Picture::new(200, 200, vec![230; 200 * 200 * 4]).unwrap();

        assert!(read(&empty, true).is_none());
    }
}

// endregion: --- Tests
