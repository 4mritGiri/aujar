//! The visible footer that `[snip] watermark` adds below every saved or copied snip: a dark
//! strip the width of the picture with one line of text, cut short with an ellipsis when the
//! picture is too narrow for all of it. The picture itself is left untouched above the strip.

use image::{Rgba, RgbaImage};

use crate::markup::{Rgb, draw_text, text_extent};

const BACKGROUND: Rgba<u8> = Rgba([0x18, 0x18, 0x1b, 0xff]);
const TEXT: Rgb = [0xe4, 0xe4, 0xe7];

/// Font size for a picture `width` pixels wide: readable on a small snip, quiet on a large one.
fn font_size(width: u32) -> f32 {
    (width as f32 / 60.0).clamp(11.0, 20.0)
}

/// `picture` with the footer below it. An empty `text` leaves the picture as it is.
pub(crate) fn with_footer(picture: &RgbaImage, text: &str) -> RgbaImage {
    // One line: anything a filled-in name might carry is shown as a space.
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim();

    if text.is_empty() {
        return picture.clone();
    }

    let (width, height) = picture.dimensions();
    let size = font_size(width);
    let (_, line_height) = text_extent("", size);
    let padding = (size * 0.6).round();
    let footer = (line_height + 2.0 * padding).ceil() as u32;

    let mut marked = RgbaImage::from_pixel(width, height + footer, BACKGROUND);

    image::imageops::replace(&mut marked, picture, 0, 0);

    let shown = fit(text, size, width as f32 - 2.0 * padding);

    draw_text(
        &mut marked,
        (padding, height as f32 + padding),
        &shown,
        TEXT,
        size,
    );

    marked
}

/// `text`, or as much of it as fits in `room` pixels at `size` followed by an ellipsis.
fn fit(text: &str, size: f32, room: f32) -> String {
    let width = |text: &str| text_extent(text, size).0.first().copied().unwrap_or(0.0);

    if width(text) <= room {
        return text.to_owned();
    }

    let mut chars: Vec<char> = text.chars().collect();

    while !chars.is_empty() {
        chars.pop();

        let shortened = format!("{}\u{2026}", chars.iter().collect::<String>().trim_end());

        if width(&shortened) <= room {
            return shortened;
        }
    }

    String::new()
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba([0x80, 0x80, 0x80, 0xff]))
    }

    #[test]
    fn the_footer_goes_below_an_untouched_picture() {
        let picture = grey(600, 200);
        let marked = with_footer(&picture, "CONFIDENTIAL · asha@desk-7");

        assert_eq!(marked.width(), 600);
        assert!(marked.height() > 200);

        for (x, y, pixel) in picture.enumerate_pixels() {
            assert_eq!(marked.get_pixel(x, y), pixel);
        }

        // The text is drawn: some footer pixels are not the background.
        let drawn = (200..marked.height())
            .flat_map(|y| (0..600).map(move |x| (x, y)))
            .any(|(x, y)| *marked.get_pixel(x, y) != BACKGROUND);

        assert!(drawn);
    }

    #[test]
    fn no_text_means_no_footer() {
        let picture = grey(40, 30);

        assert_eq!(with_footer(&picture, ""), picture);
        assert_eq!(with_footer(&picture, " \n\t "), picture);
    }

    #[test]
    fn long_text_is_cut_short_to_fit() {
        let size = font_size(120);
        let long = "CONFIDENTIAL · someone with a long name@a machine with a long name";
        let shown = fit(long, size, 100.0);

        assert!(shown.ends_with('\u{2026}'), "{shown}");
        assert!(text_extent(&shown, size).0[0] <= 100.0);
        assert_eq!(fit("ok", size, 100.0), "ok");
        assert_eq!(fit(long, size, 0.0), "");
    }

    #[test]
    fn the_text_size_follows_the_picture_within_bounds() {
        assert_eq!(font_size(100), 11.0);
        assert_eq!(font_size(900), 15.0);
        assert_eq!(font_size(4000), 20.0);
    }
}

// endregion: --- Tests
