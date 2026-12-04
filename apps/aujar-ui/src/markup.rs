//! Mark-up for a snip: pen, highlighter, arrow, box, text and hide (blur) marks, and a crop,
//! drawn onto the picture so Copy, Save and Pin hand over what the user sees.
//!
//! Marks are kept as a list in the picture's own pixels (not window pixels), so undo is just
//! dropping the last change and the result does not depend on how large the window was. Each
//! mark is drawn into a small coverage mask the size of its own bounds (tiny-skia, anti-aliased)
//! and blended onto the picture, so adding one mark costs about its own size, not the picture's.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use aujar_text_extractor::redact::{self, Cover, CoverStyle};
use image::{Rgba, RgbaImage};
use std::sync::OnceLock;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// A point in picture pixels.
pub(crate) type Point = (f32, f32);

/// An RGB colour.
pub(crate) type Rgb = [u8; 3];

/// The colours offered for marks; the first is the default.
pub(crate) const COLORS: [Rgb; 6] = [
    [0xef, 0x44, 0x44], // red
    [0xf5, 0x9e, 0x0b], // amber
    [0x22, 0xc5, 0x5e], // green
    [0x3b, 0x82, 0xf6], // blue
    [0x11, 0x11, 0x11], // black
    [0xff, 0xff, 0xff], // white
];

/// The highlighter's colour (multiplied, so dark text stays readable under it).
pub(crate) const HIGHLIGHT: Rgb = [0xfd, 0xe0, 0x47];

/// Sizes in window pixels; turned into picture pixels with the zoom the picture is shown at,
/// so a mark looks the same however large the picture is.
pub(crate) const PEN_WIDTH: f32 = 3.0;
pub(crate) const HIGHLIGHT_WIDTH: f32 = 18.0;
pub(crate) const TEXT_SIZE: f32 = 20.0;

/// Areas smaller than this (picture pixels) are taken as a stray click, not a drag.
const MIN_AREA: u32 = 3;

static FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.otf");

fn font() -> Option<&'static FontRef<'static>> {
    static FONT: OnceLock<Option<FontRef<'static>>> = OnceLock::new();

    FONT.get_or_init(|| FontRef::try_from_slice(FONT_BYTES).ok())
        .as_ref()
}

/// What a drag on the picture does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Pen,
    Highlighter,
    Arrow,
    Box,
    Text,
    Hide,
    Crop,
}

impl Tool {
    pub(crate) const ALL: [Tool; 7] = [
        Tool::Pen,
        Tool::Highlighter,
        Tool::Arrow,
        Tool::Box,
        Tool::Text,
        Tool::Hide,
        Tool::Crop,
    ];

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Tool::Pen => "icons/pen.svg",
            Tool::Highlighter => "icons/highlighter.svg",
            Tool::Arrow => "icons/arrow-up-right.svg",
            Tool::Box => "icons/square.svg",
            Tool::Text => "icons/type.svg",
            Tool::Hide => "icons/eye-off.svg",
            Tool::Crop => "icons/crop.svg",
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Tool::Pen => "Pen",
            Tool::Highlighter => "Highlighter",
            Tool::Arrow => "Arrow",
            Tool::Box => "Box",
            Tool::Text => "Text",
            Tool::Hide => "Hide",
            Tool::Crop => "Crop",
        }
    }

    /// The tool picked with the digit key `key` (1 = Pen ... 7 = Crop).
    pub(crate) fn for_key(key: &str) -> Option<Tool> {
        let index = key.parse::<usize>().ok()?.checked_sub(1)?;

        Self::ALL.get(index).copied()
    }

    /// Whether the tool draws in the chosen colour.
    pub(crate) fn uses_color(self) -> bool {
        matches!(self, Tool::Pen | Tool::Arrow | Tool::Box | Tool::Text)
    }
}

/// A rectangle in picture pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) left: u32,
    pub(crate) top: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Area {
    pub(crate) fn of(picture: &RgbaImage) -> Self {
        let (width, height) = picture.dimensions();

        Self {
            left: 0,
            top: 0,
            width,
            height,
        }
    }

    /// The area between two corners, inside `within`; `None` when it is too small to mean
    /// anything (a click rather than a drag).
    pub(crate) fn between(a: Point, b: Point, within: Area) -> Option<Self> {
        let clamp_x = |x: f32| (x.round().max(0.0) as u32).clamp(within.left, within.right());
        let clamp_y = |y: f32| (y.round().max(0.0) as u32).clamp(within.top, within.bottom());
        let (left, right) = (clamp_x(a.0.min(b.0)), clamp_x(a.0.max(b.0)));
        let (top, bottom) = (clamp_y(a.1.min(b.1)), clamp_y(a.1.max(b.1)));

        (right - left >= MIN_AREA && bottom - top >= MIN_AREA).then_some(Self {
            left,
            top,
            width: right - left,
            height: bottom - top,
        })
    }

    pub(crate) fn right(self) -> u32 {
        self.left + self.width
    }

    pub(crate) fn bottom(self) -> u32 {
        self.top + self.height
    }
}

/// One mark, in picture pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mark {
    Pen {
        points: Vec<Point>,
        color: Rgb,
        width: f32,
    },
    Highlight {
        points: Vec<Point>,
        width: f32,
    },
    Arrow {
        from: Point,
        to: Point,
        color: Rgb,
        width: f32,
    },
    Box {
        area: Area,
        color: Rgb,
        width: f32,
    },
    Text {
        /// Top-left corner of the first line.
        at: Point,
        text: String,
        color: Rgb,
        size: f32,
    },
    /// Covered the way Auto-Redact covers (solid or pixelated, per the setting).
    Hide(Area),
}

/// Everything done to the picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Edits {
    pub(crate) marks: Vec<Mark>,
    /// The part of the picture kept, in the full picture's pixels.
    pub(crate) crop: Option<Area>,
}

impl Edits {
    /// The part of a `picture` that is shown.
    pub(crate) fn shown_area(&self, picture: &RgbaImage) -> Area {
        self.crop.unwrap_or_else(|| Area::of(picture))
    }
}

/// The edits with undo and redo.
#[derive(Debug, Default)]
pub(crate) struct History {
    now: Edits,
    past: Vec<Edits>,
    future: Vec<Edits>,
}

impl History {
    pub(crate) fn now(&self) -> &Edits {
        &self.now
    }

    /// Make a change (undoable as one step).
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Edits)) {
        let before = self.now.clone();

        change(&mut self.now);

        if self.now != before {
            self.past.push(before);
            self.future.clear();
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Go back one change; false when there is nothing to undo.
    pub(crate) fn undo(&mut self) -> bool {
        match self.past.pop() {
            Some(before) => {
                self.future.push(std::mem::replace(&mut self.now, before));
                true
            }
            None => false,
        }
    }

    /// Make the last undone change again; false when there is none.
    pub(crate) fn redo(&mut self) -> bool {
        match self.future.pop() {
            Some(after) => {
                self.past.push(std::mem::replace(&mut self.now, after));
                true
            }
            None => false,
        }
    }
}

/// `base` with every mark drawn, uncropped.
pub(crate) fn draw_all(base: &RgbaImage, marks: &[Mark], hide: CoverStyle) -> RgbaImage {
    let mut picture = base.clone();

    for mark in marks {
        draw(&mut picture, mark, hide);
    }

    picture
}

/// The part of `picture` in `area`.
pub(crate) fn crop(picture: &RgbaImage, area: Option<Area>) -> RgbaImage {
    match area {
        Some(area) => {
            image::imageops::crop_imm(picture, area.left, area.top, area.width, area.height)
                .to_image()
        }
        None => picture.clone(),
    }
}

/// Draw one `mark` onto `picture`.
pub(crate) fn draw(picture: &mut RgbaImage, mark: &Mark, hide: CoverStyle) {
    match mark {
        Mark::Pen {
            points,
            color,
            width,
        } => {
            if let Some(path) = polyline(points) {
                let stroke = round_stroke(*width);

                blend_shape(
                    picture,
                    bounds_of(points, *width),
                    *color,
                    Blend::Over,
                    |mask, t| {
                        mask.stroke_path(&path, &white(), &stroke, t, None);
                    },
                );
            }
        }
        Mark::Highlight { points, width } => {
            if let Some(path) = polyline(points) {
                let stroke = Stroke {
                    width: *width,
                    line_cap: LineCap::Square,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };

                blend_shape(
                    picture,
                    bounds_of(points, *width),
                    HIGHLIGHT,
                    Blend::Multiply,
                    |mask, t| mask.stroke_path(&path, &white(), &stroke, t, None),
                );
            }
        }
        Mark::Arrow {
            from,
            to,
            color,
            width,
        } => draw_arrow(picture, *from, *to, *color, *width),
        Mark::Box { area, color, width } => {
            let half = width / 2.0;
            let Some(rect) = tiny_skia::Rect::from_ltrb(
                area.left as f32 + half,
                area.top as f32 + half,
                (area.right() as f32 - half).max(area.left as f32 + half + 0.5),
                (area.bottom() as f32 - half).max(area.top as f32 + half + 0.5),
            ) else {
                return;
            };
            let path = PathBuilder::from_rect(rect);
            let stroke = Stroke {
                width: *width,
                line_join: LineJoin::Miter,
                ..Stroke::default()
            };
            let corners = [
                (area.left as f32, area.top as f32),
                (area.right() as f32, area.bottom() as f32),
            ];

            blend_shape(
                picture,
                bounds_of(&corners, 2.0),
                *color,
                Blend::Over,
                |mask, t| {
                    mask.stroke_path(&path, &white(), &stroke, t, None);
                },
            );
        }
        Mark::Text {
            at,
            text,
            color,
            size,
        } => draw_text(picture, *at, text, *color, *size),
        Mark::Hide(area) => redact::apply(
            picture,
            &[Cover {
                left: area.left,
                top: area.top,
                width: area.width,
                height: area.height,
            }],
            hide,
        ),
    }
}

/// The arrow's head: its tip and two back corners, for an arrow from `from` to `to`.
pub(crate) fn arrow_head(from: Point, to: Point, width: f32) -> [Point; 3] {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / length, dy / length);
    // Never longer than the arrow itself.
    let head = (width * 4.5).max(10.0).min(length);
    let half = head * 0.5;
    let base = (to.0 - ux * head, to.1 - uy * head);

    [
        to,
        (base.0 - uy * half, base.1 + ux * half),
        (base.0 + uy * half, base.1 - ux * half),
    ]
}

fn draw_arrow(picture: &mut RgbaImage, from: Point, to: Point, color: Rgb, width: f32) {
    let head = arrow_head(from, to, width);
    // The shaft stops inside the head, so its round end does not poke out of the tip.
    let shaft_end = ((head[1].0 + head[2].0) / 2.0, (head[1].1 + head[2].1) / 2.0);
    let Some(shaft) = polyline(&[from, shaft_end]) else {
        return;
    };
    let Some(tip) = polygon(&head) else {
        return;
    };
    let stroke = round_stroke(width);
    let mut points = head.to_vec();

    points.push(from);

    blend_shape(
        picture,
        bounds_of(&points, width),
        color,
        Blend::Over,
        |mask, t| {
            mask.stroke_path(&shaft, &white(), &stroke, t, None);
            mask.fill_path(&tip, &white(), FillRule::Winding, t, None);
        },
    );
}

/// Width of each line of `text` drawn at `size`, and the line height.
pub(crate) fn text_extent(text: &str, size: f32) -> (Vec<f32>, f32) {
    let Some(font) = font() else {
        return (vec![0.0], size);
    };
    let scaled = font.as_scaled(PxScale::from(size));
    let widths = text
        .split('\n')
        .map(|line| {
            let mut x = 0.0;
            let mut previous = None;

            for c in line.chars() {
                let id = scaled.glyph_id(c);

                if let Some(previous) = previous {
                    x += scaled.kern(previous, id);
                }
                x += scaled.h_advance(id);
                previous = Some(id);
            }

            x
        })
        .collect();

    (widths, scaled.height() + scaled.line_gap())
}

fn draw_text(picture: &mut RgbaImage, at: Point, text: &str, color: Rgb, size: f32) {
    let Some(font) = font() else {
        return;
    };
    let scaled = font.as_scaled(PxScale::from(size));
    let line_height = scaled.height() + scaled.line_gap();
    let (width, height) = picture.dimensions();

    for (row, line) in text.split('\n').enumerate() {
        let baseline = at.1 + scaled.ascent() + row as f32 * line_height;
        let mut x = at.0;
        let mut previous = None;

        for c in line.chars() {
            let id = scaled.glyph_id(c);

            if let Some(previous) = previous {
                x += scaled.kern(previous, id);
            }

            let glyph = id.with_scale_and_position(size, point(x, baseline));

            x += scaled.h_advance(id);
            previous = Some(id);

            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();

            outline.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i64 + i64::from(gx);
                let py = bounds.min.y as i64 + i64::from(gy);

                if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                    let pixel = picture.get_pixel_mut(px as u32, py as u32);

                    over(pixel, color, coverage.clamp(0.0, 1.0));
                }
            });
        }
    }
}

#[derive(Clone, Copy)]
enum Blend {
    /// Paint the colour over the picture.
    Over,
    /// Multiply the picture by the colour (a highlighter).
    Multiply,
}

/// Draw a shape into a mask covering `bounds` (picture pixels, may reach outside the
/// picture), then blend `color` onto the picture through it.
fn blend_shape(
    picture: &mut RgbaImage,
    bounds: (f32, f32, f32, f32),
    color: Rgb,
    blend: Blend,
    paint: impl FnOnce(&mut Pixmap, Transform),
) {
    let (width, height) = picture.dimensions();
    let left = bounds.0.floor().max(0.0) as u32;
    let top = bounds.1.floor().max(0.0) as u32;
    let right = (bounds.2.ceil().max(0.0) as u32).min(width);
    let bottom = (bounds.3.ceil().max(0.0) as u32).min(height);

    if right <= left || bottom <= top {
        return;
    }

    let Some(mut mask) = Pixmap::new(right - left, bottom - top) else {
        return;
    };

    paint(
        &mut mask,
        Transform::from_translate(-(left as f32), -(top as f32)),
    );

    let mask_width = (right - left) as usize;

    for (index, pixel) in mask.pixels().iter().enumerate() {
        let alpha = pixel.alpha();

        if alpha == 0 {
            continue;
        }

        let x = left + (index % mask_width) as u32;
        let y = top + (index / mask_width) as u32;
        let target = picture.get_pixel_mut(x, y);
        let coverage = f32::from(alpha) / 255.0;

        match blend {
            Blend::Over => over(target, color, coverage),
            Blend::Multiply => {
                let multiplied =
                    [0, 1, 2].map(|c| (u16::from(target.0[c]) * u16::from(color[c]) / 255) as u8);

                over(target, multiplied, coverage);
            }
        }
    }
}

fn over(pixel: &mut Rgba<u8>, color: Rgb, coverage: f32) {
    for c in 0..3 {
        let below = f32::from(pixel.0[c]);

        pixel.0[c] = (below + (f32::from(color[c]) - below) * coverage).round() as u8;
    }
    pixel.0[3] = (f32::from(pixel.0[3]) + (255.0 - f32::from(pixel.0[3])) * coverage).round() as u8;
}

fn white() -> Paint<'static> {
    let mut paint = Paint::default();

    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    paint
}

fn round_stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// A path through `points`; a single point (a click) becomes a dot.
fn polyline(points: &[Point]) -> Option<tiny_skia::Path> {
    let (first, rest) = points.split_first()?;
    let mut path = PathBuilder::new();

    path.move_to(first.0, first.1);

    if rest.is_empty() {
        path.line_to(first.0 + 0.01, first.1);
    }

    for point in rest {
        path.line_to(point.0, point.1);
    }

    path.finish()
}

fn polygon(points: &[Point]) -> Option<tiny_skia::Path> {
    let (first, rest) = points.split_first()?;
    let mut path = PathBuilder::new();

    path.move_to(first.0, first.1);

    for point in rest {
        path.line_to(point.0, point.1);
    }

    path.close();
    path.finish()
}

/// The box around `points`, grown by `width` on every side.
fn bounds_of(points: &[Point], width: f32) -> (f32, f32, f32, f32) {
    let grow = width + 2.0;

    points.iter().fold(
        (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
        |(l, t, r, b), &(x, y)| {
            (
                l.min(x - grow),
                t.min(y - grow),
                r.max(x + grow),
                b.max(y + grow),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white_picture() -> RgbaImage {
        RgbaImage::from_pixel(100, 60, Rgba([255, 255, 255, 255]))
    }

    #[test]
    fn areas_are_ordered_clamped_and_ignore_clicks() {
        let within = Area {
            left: 10,
            top: 10,
            width: 50,
            height: 30,
        };
        let area = Area::between((80.0, 5.0), (20.0, 25.0), within).expect("an area");

        assert_eq!(
            (area.left, area.top, area.right(), area.bottom()),
            (20, 10, 60, 25)
        );
        assert_eq!(Area::between((30.0, 30.0), (31.0, 31.0), within), None);
    }

    #[test]
    fn pen_marks_colour_the_line_and_leave_the_rest() {
        let mut picture = white_picture();
        let red = COLORS[0];

        draw(
            &mut picture,
            &Mark::Pen {
                points: vec![(10.0, 30.0), (90.0, 30.0)],
                color: red,
                width: 4.0,
            },
            CoverStyle::Solid,
        );

        assert_eq!(picture.get_pixel(50, 30).0, [red[0], red[1], red[2], 255]);
        assert_eq!(picture.get_pixel(50, 5).0, [255, 255, 255, 255]);
    }

    #[test]
    fn the_highlighter_keeps_dark_pixels_dark() {
        let mut picture = white_picture();

        picture.put_pixel(50, 30, Rgba([0, 0, 0, 255]));
        draw(
            &mut picture,
            &Mark::Highlight {
                points: vec![(10.0, 30.0), (90.0, 30.0)],
                width: 10.0,
            },
            CoverStyle::Solid,
        );

        assert_eq!(picture.get_pixel(50, 30).0, [0, 0, 0, 255]);
        assert_eq!(
            picture.get_pixel(40, 30).0,
            [HIGHLIGHT[0], HIGHLIGHT[1], HIGHLIGHT[2], 255]
        );
    }

    #[test]
    fn marks_partly_outside_the_picture_are_clipped() {
        let mut picture = white_picture();

        for mark in [
            Mark::Arrow {
                from: (-50.0, -50.0),
                to: (150.0, 90.0),
                color: COLORS[3],
                width: 6.0,
            },
            Mark::Pen {
                points: vec![(-500.0, 30.0)],
                color: COLORS[3],
                width: 6.0,
            },
            Mark::Text {
                at: (90.0, 50.0),
                text: "outside\nlines".to_owned(),
                color: COLORS[4],
                size: 30.0,
            },
        ] {
            draw(&mut picture, &mark, CoverStyle::Solid);
        }
    }

    #[test]
    fn boxes_outline_without_filling() {
        let mut picture = white_picture();
        let area = Area {
            left: 10,
            top: 10,
            width: 40,
            height: 30,
        };

        draw(
            &mut picture,
            &Mark::Box {
                area,
                color: COLORS[4],
                width: 4.0,
            },
            CoverStyle::Solid,
        );

        assert_eq!(picture.get_pixel(11, 20).0, [0x11, 0x11, 0x11, 255]);
        assert_eq!(picture.get_pixel(30, 25).0, [255, 255, 255, 255]);
    }

    #[test]
    fn text_is_drawn_and_measured() {
        let mut picture = white_picture();

        draw(
            &mut picture,
            &Mark::Text {
                at: (5.0, 5.0),
                text: "Hi".to_owned(),
                color: COLORS[4],
                size: 30.0,
            },
            CoverStyle::Solid,
        );

        assert!(picture.pixels().any(|p| p.0[0] < 128));

        let (widths, line) = text_extent("Hi\nthere", 30.0);

        assert_eq!(widths.len(), 2);
        assert!(widths[1] > widths[0] && widths[0] > 10.0);
        assert!(line >= 30.0);
    }

    #[test]
    fn hide_covers_the_area_like_auto_redact() {
        let mut picture = white_picture();

        draw(
            &mut picture,
            &Mark::Hide(Area {
                left: 0,
                top: 0,
                width: 20,
                height: 20,
            }),
            CoverStyle::Solid,
        );

        assert_eq!(picture.get_pixel(5, 5).0, [17, 17, 17, 255]);
        assert_eq!(picture.get_pixel(30, 30).0, [255, 255, 255, 255]);
    }

    #[test]
    fn history_undoes_and_redoes_whole_changes() {
        let mut history = History::default();
        let hide = Mark::Hide(Area {
            left: 0,
            top: 0,
            width: 5,
            height: 5,
        });

        history.change(|edits| edits.marks.push(hide.clone()));
        history.change(|edits| {
            edits.crop = Some(Area {
                left: 1,
                top: 1,
                width: 10,
                height: 10,
            })
        });
        // A change that changes nothing is not a step.
        history.change(|_| {});

        assert!(history.undo());
        assert_eq!(history.now().crop, None);
        assert_eq!(history.now().marks, vec![hide.clone()]);
        assert!(history.undo());
        assert_eq!(history.now(), &Edits::default());
        assert!(!history.undo());
        assert!(history.redo());
        assert_eq!(history.now().marks, vec![hide]);
        // A new change drops what could be redone.
        history.change(|edits| edits.marks.clear());
        assert!(!history.can_redo());
    }

    #[test]
    fn crop_keeps_the_area() {
        let mut picture = white_picture();

        picture.put_pixel(20, 10, Rgba([1, 2, 3, 255]));

        let cropped = crop(
            &picture,
            Some(Area {
                left: 20,
                top: 10,
                width: 30,
                height: 5,
            }),
        );

        assert_eq!(cropped.dimensions(), (30, 5));
        assert_eq!(cropped.get_pixel(0, 0).0, [1, 2, 3, 255]);
    }

    #[test]
    fn digit_keys_pick_tools() {
        assert_eq!(Tool::for_key("1"), Some(Tool::Pen));
        assert_eq!(Tool::for_key("7"), Some(Tool::Crop));
        assert_eq!(Tool::for_key("0"), None);
        assert_eq!(Tool::for_key("8"), None);
    }
}
