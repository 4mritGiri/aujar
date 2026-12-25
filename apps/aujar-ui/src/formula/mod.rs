//! Formulas as in a book: LaTeX is read (`aujar_math::tex`), laid out by TeX's rules with KaTeX's fonts
//! (`layout`), and drawn here, once for each size and color, as a picture.

mod layout;

use ab_glyph::OutlineCurve;
use aujar_math::tex;
use gpui::{
    AnyElement, App, Bounds, Corners, Hsla, IntoElement, ParentElement, Pixels, Point, RenderImage,
    Rgba, Styled, Window, canvas, div, point, px, size,
};
use image::{Frame, Rgba as Pixel, RgbaImage};
use layout::{Mark, Piece};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};
use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Transform};

/// Formulas remembered; past it all are forgotten, and those on screen made again.
const KEPT: usize = 600;
/// Longer ones are not laid out.
const LONGEST: usize = 8_000;
/// The widest and tallest picture, in pixels of the screen.
const LARGEST: f32 = 8_000.;
/// Room for what leans over the edges, in em.
const EDGE: f32 = 0.1;

/// How much room a formula takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub wide: f32,
    /// Over the line of text, and under it.
    pub high: f32,
    pub deep: f32,
}

/// The LaTeX, and whether it stands on its own.
type Key = (String, bool);
/// Its size and the screen's scale, and its color.
type Shade = (u32, u32, u32);

#[derive(Default)]
struct Kept {
    laid: HashMap<Key, Option<Rc<Piece>>>,
    drawn: HashMap<(Key, Shade), Arc<RenderImage>>,
}

thread_local! {
    static KEEP: RefCell<Kept> = RefCell::default();
}

fn laid(text: &str, display: bool) -> Option<Rc<Piece>> {
    let key = (text.to_owned(), display);

    if let Some(known) = KEEP.with_borrow(|kept| kept.laid.get(&key).cloned()) {
        return known;
    }

    let piece = (text.len() <= LONGEST)
        .then(|| layout::whole(&tex::parse(text), display))
        .flatten()
        .filter(|piece| piece.wide > 0. && piece.wide.is_finite())
        .map(Rc::new);

    KEEP.with_borrow_mut(|kept| {
        if kept.laid.len() >= KEPT {
            kept.laid.clear();
        }

        kept.laid.insert(key, piece.clone());
    });
    piece
}

/// The room `text` takes with letters of `size`; `None` when it cannot be shown as a formula
/// (it has letters that no formula font has).
pub fn room(text: &str, display: bool, size: f32) -> Option<Room> {
    let piece = laid(text, display)?;

    Some(Room {
        wide: piece.wide * size,
        high: piece.high * size,
        deep: piece.deep * size,
    })
}

/// The outline of one glyph, `unit` pixels for each of its units, with its start at `x`, `y`.
fn outlined(
    curves: &[OutlineCurve],
    (x, y): (f32, f32),
    (unit_x, unit_y): (f32, f32),
) -> Option<Path> {
    let at = |point: &ab_glyph::Point| (x + point.x * unit_x, y - point.y * unit_y);
    let mut path = PathBuilder::new();
    let mut last = None;

    for curve in curves {
        let (from, to) = match curve {
            OutlineCurve::Line(from, to)
            | OutlineCurve::Quad(from, _, to)
            | OutlineCurve::Cubic(from, _, _, to) => (from, to),
        };

        if last != Some(*from) {
            if last.is_some() {
                path.close();
            }

            let (x, y) = at(from);

            path.move_to(x, y);
        }

        let (end_x, end_y) = at(to);

        match curve {
            OutlineCurve::Line(..) => path.line_to(end_x, end_y),
            OutlineCurve::Quad(_, by, _) => {
                let (x, y) = at(by);

                path.quad_to(x, y, end_x, end_y);
            }
            OutlineCurve::Cubic(_, a, b, _) => {
                let ((ax, ay), (bx, by)) = (at(a), at(b));

                path.cubic_to(ax, ay, bx, by, end_x, end_y);
            }
        }

        last = Some(*to);
    }

    path.close();
    path.finish()
}

/// The formula as a picture with nothing behind it, `em` pixels large; also how far into it the
/// line of text starts.
fn draw(piece: &Piece, em: f32, [red, green, blue, alpha]: [u8; 4]) -> Option<RgbaImage> {
    let edge = (EDGE * em).ceil();
    let (wide, high) = (
        (piece.wide * em).ceil() + edge * 2.,
        (piece.high * em).ceil() + (piece.deep * em).ceil() + edge * 2.,
    );

    if !(1. ..=LARGEST).contains(&wide) || !(1. ..=LARGEST).contains(&high) {
        return None;
    }

    let mut map = Pixmap::new(wide as u32, high as u32)?;
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let line = edge + (piece.high * em).ceil();

    // Only how much of each pixel is covered counts.
    paint.set_color_rgba8(255, 255, 255, 255);

    for mark in &piece.marks {
        match mark {
            Mark::Glyph {
                face,
                glyph,
                x,
                y,
                size,
                stretch,
            } => {
                let Some((outline, units)) = layout::outline(*face, *glyph) else {
                    continue;
                };
                let unit = size * em / units;

                if let Some(path) = outlined(
                    &outline.curves,
                    (edge + x * em, line + y * em),
                    (unit * stretch.0, unit * stretch.1),
                ) {
                    map.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            // On whole pixels: a thin line between two would be gray.
            Mark::Rule { x, y, wide, high } => {
                let (wide, high) = ((wide * em).round().max(1.), (high * em).round().max(1.));

                if let Some(rect) =
                    Rect::from_xywh((edge + x * em).round(), (line + y * em).round(), wide, high)
                {
                    map.fill_rect(rect, &paint, Transform::identity(), None);
                }
            }
            Mark::Shape(points) => {
                let mut path = PathBuilder::new();

                for (at, (x, y)) in points.iter().enumerate() {
                    let (x, y) = (edge + x * em, line + y * em);

                    if at == 0 {
                        path.move_to(x, y);
                    } else {
                        path.line_to(x, y);
                    }
                }

                path.close();

                if let Some(path) = path.finish() {
                    map.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
    }

    let mut picture = RgbaImage::new(map.width(), map.height());

    for (pixel, covered) in picture.pixels_mut().zip(map.pixels()) {
        let alpha = u16::from(covered.alpha()) * u16::from(alpha) / 255;

        *pixel = Pixel([red, green, blue, alpha as u8]);
    }

    Some(picture)
}

/// Draw `text` with its line of text starting at `start`.
pub fn paint(
    text: &str,
    display: bool,
    (letters, color): (f32, Hsla),
    start: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(piece) = laid(text, display) else {
        return;
    };
    let scale = window.scale_factor();
    let em = letters * scale;
    let color = Rgba::from(color);
    let [red, green, blue, alpha] =
        [color.r, color.g, color.b, color.a].map(|part| (part * 255.).round() as u8);
    let shade = (
        letters.to_bits(),
        scale.to_bits(),
        u32::from_be_bytes([red, green, blue, alpha]),
    );
    let key = ((text.to_owned(), display), shade);
    let known = KEEP.with_borrow(|kept| kept.drawn.get(&key).cloned());
    let picture = match known {
        Some(picture) => picture,
        None => {
            // The screen's order of colors.
            let Some(picture) = draw(&piece, em, [blue, green, red, alpha]) else {
                return;
            };
            let picture = Arc::new(RenderImage::new([Frame::new(picture)]));
            let old = KEEP.with_borrow_mut(|kept| {
                let old = if kept.drawn.len() >= KEPT {
                    std::mem::take(&mut kept.drawn)
                } else {
                    HashMap::new()
                };

                kept.drawn.insert(key, picture.clone());
                old
            });

            for picture in old.into_values() {
                cx.drop_image(picture, Some(window));
            }

            picture
        }
    };
    let edge = (EDGE * em).ceil();
    // On whole pixels, or it would be blurred.
    let snapped = |at: Pixels, back: f32| px(((f32::from(at) * scale).round() - back) / scale);
    let pixels = picture.size(0);
    let bounds = Bounds::new(
        point(
            snapped(start.x, edge),
            snapped(start.y, edge + (piece.high * em).ceil()),
        ),
        size(
            px(pixels.width.0 as f32 / scale),
            px(pixels.height.0 as f32 / scale),
        ),
    );

    let _ = window.paint_image(bounds, bounds, Corners::default(), picture, 0, false);
}

/// The formula on its own, as large as it is.
pub fn block(text: &str, letters: f32, color: Hsla) -> Option<AnyElement> {
    let room = room(text, true, letters)?;
    let text = text.to_owned();

    Some(
        div()
            .flex_shrink_0()
            .w(px(room.wide.ceil()))
            .h(px((room.high + room.deep).ceil()))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let start = bounds.origin + point(px(0.), px(room.high));

                        paint(&text, true, (letters, color), start, window, cx);
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

/// The formula at the start of `text` between `$` and `$`: how long all of it is. A price is
/// none: no space after the first one or before the last, and no digit after that.
pub fn inline(text: &str) -> Option<usize> {
    let inner = text.strip_prefix('$')?;

    if inner.starts_with(|c: char| c.is_whitespace() || c == '$') {
        return None;
    }

    let mut escaped = false;

    for (at, letter) in inner.char_indices() {
        match letter {
            '\n' => return None,
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '$' => {
                let after = inner[at + 1..].chars().next();
                let price = inner[..at].ends_with(char::is_whitespace)
                    || after.is_some_and(|c| c.is_ascii_digit());

                return (!price).then_some(at + 2);
            }
            _ => {}
        }
    }

    None
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    const FORMULAS: [&str; 24] = [
        r"E_X = \frac{RT}{zF}\ln\frac{[X]_o}{[X]_i}",
        r"RT/F \approx 26.7",
        r"C_m \frac{dV}{dt} = -\bar{g}_{Na} m^3 h (V - E_{Na}) - \bar{g}_K n^4 (V - E_K) - g_L (V - E_L) + I",
        r"\frac{dx}{dt} = \alpha_x(V)(1-x) - \beta_x(V)x, \quad x \in \{m, h, n\}",
        r"\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}",
        r"\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}",
        r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
        r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad-bc} \begin{bmatrix} d & -b \\ -c & a \end{bmatrix}",
        r"f(x) = \begin{cases} x^2 & \text{if } x \geq 0 \\ -x & \text{otherwise} \end{cases}",
        r"\begin{aligned} a &= b + c \\ &= \frac{d}{e} + f \end{aligned}",
        r"\left( \frac{\partial^2 u}{\partial x^2} \right)_{t} \neq \left\| \vec{v} \right\|",
        r"\hat{H}\psi = E\psi, \quad \widehat{abc}, \tilde{x}, \dot{x}, \ddot{x}, \overline{z+1}",
        r"\lim_{x \to 0} \frac{\sin x}{x} = 1",
        r"\sqrt[3]{\frac{a}{b}} + \sqrt{\frac{\frac{1}{2}}{x}}",
        r"\underbrace{a + b + c}_{\text{three}} + \overbrace{x + y}^{2}",
        r"\mathbb{R}^n, \mathcal{L}, \mathbf{F} = m\mathbf{a}, \mathrm{d}x",
        r"\ce{2H2 + O2 -> 2H2O}, \xrightarrow{\text{heat}} \binom{n}{k}",
        r"\boxed{E = mc^2} \quad a \notin B",
        r"\nabla \times \mathbf{E} = -\frac{\partial \mathbf{B}}{\partial t}",
        r"\oint_C \mathbf{B} \cdot d\mathbf{l} = \mu_0 I",
        r"f'(x) = \lim_{h\to0} \frac{f(x+h)-f(x)}{h}",
        r"\langle \psi | \phi \rangle = \int \psi^* \phi \, dV",
        r"P(A \mid B) = \frac{P(B \mid A)\,P(A)}{P(B)}",
        r"a \over b",
    ];

    #[test]
    fn formulas_are_laid_out() {
        for text in FORMULAS {
            for display in [true, false] {
                let room = room(text, display, 16.).unwrap_or_else(|| panic!("{text}"));

                assert!(room.wide > 8. && room.high > 4., "{text}: {room:?}");
            }
        }
    }

    /// `AUJAR_FORMULAS=<file.png> cargo test ... formulas_can_be_looked_at` draws them all.
    #[test]
    fn formulas_can_be_looked_at() {
        let pictures: Vec<RgbaImage> = FORMULAS
            .iter()
            .map(|text| draw(&laid(text, true).unwrap(), 34., [20, 20, 30, 255]).unwrap())
            .collect();

        assert!(
            pictures
                .iter()
                .all(|picture| picture.pixels().any(|pixel| pixel.0[3] > 200))
        );

        if let Some(path) = std::env::var_os("AUJAR_FORMULAS") {
            let mut page = RgbaImage::from_pixel(1800, 1500, Pixel([255, 255, 255, 255]));
            let (mut x, mut y, mut low) = (10, 10, 0);

            for picture in pictures {
                if x + picture.width() > page.width() {
                    x = 10;
                    y += low + 14;
                    low = 0;
                }

                image::imageops::overlay(&mut page, &picture, i64::from(x), i64::from(y));
                x += picture.width() + 40;
                low = low.max(picture.height());
            }

            page.save(path).unwrap();
        }
    }

    #[test]
    fn fractions_are_taller_than_their_parts() {
        let of = |text| room(text, true, 10.).unwrap();

        assert!(of(r"\frac{a}{b}").high > of("a").high * 1.5);
        assert!(of(r"\frac{a}{b}").deep > of("a").deep);
        assert!(of("x^2").high > of("x").high);
        assert!(of("a+b").wide > of("a").wide + of("+").wide + of("b").wide);
        // In a text it is lower.
        assert!(room(r"\frac{a}{b}", false, 10.).unwrap().high < of(r"\frac{a}{b}").high);
    }

    #[test]
    fn what_is_half_written_is_shown_too() {
        for text in [
            r"\frac{a}{",
            r"\frac",
            "x^",
            "_",
            "{",
            "}x",
            r"\left(x",
            r"x\right)",
            r"\begin{matrix} a & b",
            r"\end{x} y",
            r"\sqrt[",
            r"\unknown{x}",
            "a & b",
            r"\\",
            r"\",
            r"\text{never closed",
            "$x$",
            r"\over",
            r"x^\frac12",
            r"\not",
            "a % only a remark",
        ] {
            let _ = room(text, true, 16.);
        }

        // Deep ones end.
        for part in [
            "{",
            r"\sqrt",
            r"\frac{",
            r"\not",
            "x^{",
            r"\left(",
            r"\begin{matrix}",
        ] {
            let _ = room(&part.repeat(900), true, 16.);
        }

        // No font has these: they stay as text.
        assert_eq!(room("\u{928}\u{947}", true, 16.), None);
        assert_eq!(room("", true, 16.), None);
    }

    #[test]
    fn a_price_is_no_formula() {
        assert_eq!(inline("$x^2$ is"), Some(5));
        assert_eq!(inline(r"$a\$b$"), Some(6));

        for text in [
            "$5 and $10",
            "$ x$",
            "$x $",
            "$$x$$",
            "$x",
            "x",
            "$a\nb$",
            "$20,$30",
        ] {
            assert_eq!(inline(text), None, "{text}");
        }
    }
}

// endregion: --- Tests
