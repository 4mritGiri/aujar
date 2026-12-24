//! Mark-up for a snip: pen, highlighter, arrow, line, box, ellipse, numbered step, text,
//! magnify and hide (blur) marks, a crop, and an optional backdrop (the picture on a gradient, with rounded corners
//! and a shadow), drawn onto the picture so Copy, Save and Pin hand over what the user sees.
//!
//! Marks are kept as a list in the picture's own pixels (not window pixels), so undo is just
//! dropping the last change and the result does not depend on how large the window was. Each
//! mark is drawn into a small coverage mask the size of its own bounds (tiny-skia, anti-aliased)
//! and blended onto the picture, so adding one mark costs about its own size, not the picture's.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use aujar_text_extractor::redact::{self, Cover, CoverStyle};
use image::{Rgba, RgbaImage};
use std::sync::OnceLock;
use tiny_skia::{
    FillRule, FilterQuality, GradientStop, IntSize, LineCap, LineJoin, LinearGradient, Mask, Paint,
    PathBuilder, Pattern, Pixmap, PixmapPaint, PremultipliedColorU8, SpreadMode, Stroke, Transform,
};

/// A point in picture pixels.
pub(crate) type Point = (f32, f32);

/// An RGB colour.
pub(crate) type Rgb = [u8; 3];

/// The colours offered for marks; the first is the default.
pub(crate) const COLORS: [Rgb; 6] = [
    [0xef, 0x44, 0x44], // red
    [0xd9, 0x77, 0x06], // amber
    [0x22, 0xc5, 0x5e], // green
    [0x3b, 0x82, 0xf6], // blue
    [0xa8, 0x55, 0xf7], // purple
    [0xe4, 0xe4, 0xe7], // light grey
];

/// The backdrops' gradients, from the top-left corner to the bottom-right one.
pub(crate) const BACKDROPS: [(Rgb, Rgb); 4] = [
    ([0x63, 0x66, 0xf1], [0xec, 0x48, 0x99]), // indigo to pink
    ([0x38, 0xbd, 0xf8], [0x1d, 0x4e, 0xd8]), // sky to blue
    ([0x2d, 0xd4, 0xbf], [0x13, 0x4e, 0x4a]), // teal to deep green
    ([0xfb, 0xbf, 0x24], [0xea, 0x58, 0x0c]), // amber to orange
];

/// The largest backdrop padding and corner roundness, in picture pixels.
pub(crate) const MAX_PADDING: u32 = 160;
pub(crate) const MAX_ROUNDNESS: u32 = 40;

/// How the picture sits on a backdrop. Sizes are in picture pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Backdrop {
    /// Which of [`BACKDROPS`].
    pub(crate) preset: usize,
    /// Space between the picture and the backdrop's edge.
    pub(crate) padding: u32,
    /// Radius of the picture's corners.
    pub(crate) roundness: u32,
    /// How dark the shadow under the picture is, 0 to 100.
    pub(crate) shadow: u32,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self {
            preset: 0,
            padding: 48,
            roundness: 12,
            shadow: 60,
        }
    }
}

impl Backdrop {
    pub(crate) fn colors(self) -> (Rgb, Rgb) {
        BACKDROPS[self.preset % BACKDROPS.len()]
    }

    /// Radius of the backdrop's own corners.
    pub(crate) fn outer_radius(self) -> f32 {
        self.roundness as f32 + self.padding as f32 * 0.4
    }

    /// The shadow's blur, how far down it falls and its opacity (0 to 1).
    pub(crate) fn shadow_shape(self) -> (f32, f32, f32) {
        let blur = (self.padding as f32 * 0.5).max(2.0);

        (blur, blur * 0.5, self.shadow.min(100) as f32 / 100.0 * 0.85)
    }
}

/// The highlighter's colour (multiplied, so dark text stays readable under it).
pub(crate) const HIGHLIGHT: Rgb = [0xfd, 0xe0, 0x47];

/// Sizes in window pixels; turned into picture pixels with the zoom the picture is shown at,
/// so a mark looks the same however large the picture is.
pub(crate) const PEN_WIDTH: f32 = 3.0;
pub(crate) const HIGHLIGHT_WIDTH: f32 = 18.0;
pub(crate) const TEXT_SIZE: f32 = 20.0;
pub(crate) const STEP_RADIUS: f32 = 13.0;
/// How much a magnify mark enlarges what is under it.
pub(crate) const MAGNIFY_ZOOM: f32 = 2.0;

/// The mark sizes on offer: (name, factor on the widths, text size and step size above).
pub(crate) const SIZES: [(&str, f32); 3] = [("Thin", 0.6), ("Medium", 1.0), ("Thick", 1.8)];

/// Areas smaller than this (picture pixels) are taken as a stray click, not a drag.
const MIN_AREA: u32 = 3;

pub(crate) static FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.otf");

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
    Line,
    Box,
    Ellipse,
    Step,
    Text,
    /// Enlarge what is under a box, in place.
    Magnify,
    Hide,
    Crop,
}

impl Tool {
    pub(crate) const ALL: [Tool; 11] = [
        Tool::Arrow,
        Tool::Line,
        Tool::Box,
        Tool::Ellipse,
        Tool::Pen,
        Tool::Highlighter,
        Tool::Step,
        Tool::Text,
        Tool::Magnify,
        Tool::Hide,
        Tool::Crop,
    ];

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Tool::Pen => "icons/pen.svg",
            Tool::Highlighter => "icons/highlighter.svg",
            Tool::Arrow => "icons/arrow-up-right.svg",
            Tool::Line => "icons/line.svg",
            Tool::Box => "icons/square.svg",
            Tool::Ellipse => "icons/ellipse.svg",
            Tool::Magnify => "icons/zoom-in.svg",
            Tool::Step => "icons/step.svg",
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
            Tool::Line => "Line",
            Tool::Box => "Box",
            Tool::Ellipse => "Ellipse",
            Tool::Magnify => "Magnify",
            Tool::Step => "Step",
            Tool::Text => "Text",
            Tool::Hide => "Hide",
            Tool::Crop => "Crop",
        }
    }

    /// The tool picked with key `key`: 1 = Arrow ... 9 = Magnify, 0 = Hide, C = Crop.
    pub(crate) fn for_key(key: &str) -> Option<Tool> {
        match key {
            "0" => Some(Tool::Hide),
            "c" => Some(Tool::Crop),
            _ => {
                let index = key.parse::<usize>().ok()?.checked_sub(1)?;

                Self::ALL.get(index).copied().filter(|_| index < 9)
            }
        }
    }

    /// Its tooltip, with the key that picks it.
    pub(crate) fn tip(self) -> &'static str {
        match self {
            Tool::Arrow => "Arrow (1)",
            Tool::Line => "Line (2)",
            Tool::Box => "Box (3)",
            Tool::Ellipse => "Ellipse (4)",
            Tool::Pen => "Pen (5)",
            Tool::Highlighter => "Highlighter (6)",
            Tool::Step => "Numbered step (7)",
            Tool::Text => "Text (8)",
            Tool::Magnify => "Magnify: drag a box to enlarge what is in it (9)",
            Tool::Hide => "Hide (0)",
            Tool::Crop => "Crop (C)",
        }
    }

    /// Whether the tool draws in the chosen colour.
    pub(crate) fn uses_color(self) -> bool {
        matches!(
            self,
            Tool::Pen
                | Tool::Arrow
                | Tool::Line
                | Tool::Box
                | Tool::Ellipse
                | Tool::Step
                | Tool::Text
                | Tool::Magnify
        )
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
    Line {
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
    Ellipse {
        area: Area,
        color: Rgb,
        width: f32,
    },
    /// What is in the middle of `area`, enlarged `zoom` times to fill it, framed.
    Magnify {
        area: Area,
        zoom: f32,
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
    /// A numbered circle, for steps to follow in order.
    Step {
        /// The circle's centre.
        at: Point,
        number: u32,
        color: Rgb,
        radius: f32,
    },
    /// Covered the way Auto-Redact covers (solid or pixelated, per the setting).
    Hide(Area),
}

impl Mark {
    /// The tool that makes this kind of mark.
    pub(crate) fn tool(&self) -> Tool {
        match self {
            Mark::Pen { .. } => Tool::Pen,
            Mark::Highlight { .. } => Tool::Highlighter,
            Mark::Arrow { .. } => Tool::Arrow,
            Mark::Line { .. } => Tool::Line,
            Mark::Box { .. } => Tool::Box,
            Mark::Ellipse { .. } => Tool::Ellipse,
            Mark::Magnify { .. } => Tool::Magnify,
            Mark::Text { .. } => Tool::Text,
            Mark::Step { .. } => Tool::Step,
            Mark::Hide(_) => Tool::Hide,
        }
    }

    /// What the layers list calls it.
    pub(crate) fn label(&self) -> String {
        match self {
            Mark::Step { number, .. } => format!("Step {number}"),
            Mark::Text { text, .. } => {
                let first = text.lines().next().unwrap_or_default();
                let short: String = first.chars().take(24).collect();

                if short.len() < first.len() || text.contains('\n') {
                    format!("\u{201c}{short}\u{2026}\u{201d}")
                } else {
                    format!("\u{201c}{short}\u{201d}")
                }
            }
            other => other.tool().name().to_owned(),
        }
    }

    pub(crate) fn color(&self) -> Option<Rgb> {
        match self {
            Mark::Pen { color, .. }
            | Mark::Arrow { color, .. }
            | Mark::Line { color, .. }
            | Mark::Box { color, .. }
            | Mark::Ellipse { color, .. }
            | Mark::Magnify { color, .. }
            | Mark::Text { color, .. }
            | Mark::Step { color, .. } => Some(*color),
            Mark::Highlight { .. } => Some(HIGHLIGHT),
            Mark::Hide(_) => None,
        }
    }

    /// The box the mark covers (left, top, right, bottom), in picture pixels.
    pub(crate) fn extent(&self) -> (f32, f32, f32, f32) {
        let of_area = |area: &Area| {
            (
                area.left as f32,
                area.top as f32,
                area.right() as f32,
                area.bottom() as f32,
            )
        };

        match self {
            Mark::Pen { points, width, .. } | Mark::Highlight { points, width } => {
                bounds_of(points, width / 2.0)
            }
            Mark::Arrow {
                from, to, width, ..
            } => bounds_of(&[*from, *to], width * 3.0),
            Mark::Line {
                from, to, width, ..
            } => bounds_of(&[*from, *to], width / 2.0),
            Mark::Box { area, .. }
            | Mark::Ellipse { area, .. }
            | Mark::Magnify { area, .. }
            | Mark::Hide(area) => of_area(area),
            Mark::Text { at, text, size, .. } => {
                let (widths, line) = text_extent(text, *size);
                let width = widths.iter().copied().fold(0.0, f32::max);

                (at.0, at.1, at.0 + width, at.1 + line * widths.len() as f32)
            }
            Mark::Step { at, radius, .. } => {
                (at.0 - radius, at.1 - radius, at.0 + radius, at.1 + radius)
            }
        }
    }
}

/// Everything done to the picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Edits {
    pub(crate) marks: Vec<Mark>,
    /// Marks turned off in the layers list, by index in `marks`.
    pub(crate) hidden: Vec<usize>,
    /// The part of the picture kept, in the full picture's pixels.
    pub(crate) crop: Option<Area>,
}

impl Edits {
    /// The number the next step mark gets.
    pub(crate) fn next_step(&self) -> u32 {
        let steps = self
            .marks
            .iter()
            .filter(|mark| matches!(mark, Mark::Step { .. }))
            .count();

        u32::try_from(steps).unwrap_or(u32::MAX - 1) + 1
    }

    pub(crate) fn is_hidden(&self, index: usize) -> bool {
        self.hidden.contains(&index)
    }

    /// The marks drawn (not turned off).
    pub(crate) fn shown_marks(&self) -> impl Iterator<Item = &Mark> {
        self.marks
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.is_hidden(*index))
            .map(|(_, mark)| mark)
    }

    /// Turn mark `index` off, or on again.
    pub(crate) fn toggle_hidden(&mut self, index: usize) {
        if self.is_hidden(index) {
            self.hidden.retain(|hidden| *hidden != index);
        } else if index < self.marks.len() {
            self.hidden.push(index);
        }
    }

    /// Delete mark `index`.
    pub(crate) fn remove(&mut self, index: usize) {
        if index >= self.marks.len() {
            return;
        }

        self.marks.remove(index);
        self.hidden.retain(|hidden| *hidden != index);

        for hidden in &mut self.hidden {
            if *hidden > index {
                *hidden -= 1;
            }
        }
    }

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
pub(crate) fn draw_all<'a>(
    base: &RgbaImage,
    marks: impl IntoIterator<Item = &'a Mark>,
    hide: CoverStyle,
) -> RgbaImage {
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
        Mark::Line {
            from,
            to,
            color,
            width,
        } => {
            if let Some(path) = polyline(&[*from, *to]) {
                let stroke = round_stroke(*width);

                blend_shape(
                    picture,
                    bounds_of(&[*from, *to], *width),
                    *color,
                    Blend::Over,
                    |mask, t| mask.stroke_path(&path, &white(), &stroke, t, None),
                );
            }
        }
        Mark::Ellipse { area, color, width } => {
            let half = width / 2.0;
            let Some(oval) = tiny_skia::Rect::from_ltrb(
                area.left as f32 + half,
                area.top as f32 + half,
                (area.right() as f32 - half).max(area.left as f32 + half + 0.5),
                (area.bottom() as f32 - half).max(area.top as f32 + half + 0.5),
            )
            .and_then(PathBuilder::from_oval) else {
                return;
            };
            let stroke = Stroke {
                width: *width,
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
                |mask, t| mask.stroke_path(&oval, &white(), &stroke, t, None),
            );
        }
        Mark::Magnify {
            area,
            zoom,
            color,
            width,
        } => {
            magnify(picture, *area, *zoom);
            draw(
                picture,
                &Mark::Box {
                    area: *area,
                    color: *color,
                    width: *width,
                },
                hide,
            );
        }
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
        Mark::Step {
            at,
            number,
            color,
            radius,
        } => draw_step(picture, *at, *number, *color, *radius),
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

/// Enlarge the middle of `area` `zoom` times so it fills `area` (in place).
pub(crate) fn magnify(picture: &mut RgbaImage, area: Area, zoom: f32) {
    let (width, height) = picture.dimensions();
    let area = Area {
        left: area.left.min(width.saturating_sub(1)),
        top: area.top.min(height.saturating_sub(1)),
        width: area.width.min(width.saturating_sub(area.left)),
        height: area.height.min(height.saturating_sub(area.top)),
    };

    if area.width < 2 || area.height < 2 {
        return;
    }

    let zoom = zoom.max(1.0);
    let inner_w = ((area.width as f32 / zoom).round() as u32).clamp(1, area.width);
    let inner_h = ((area.height as f32 / zoom).round() as u32).clamp(1, area.height);
    let inner = image::imageops::crop_imm(
        picture,
        area.left + (area.width - inner_w) / 2,
        area.top + (area.height - inner_h) / 2,
        inner_w,
        inner_h,
    )
    .to_image();
    let enlarged = image::imageops::resize(
        &inner,
        area.width,
        area.height,
        image::imageops::FilterType::CatmullRom,
    );

    image::imageops::replace(
        picture,
        &enlarged,
        i64::from(area.left),
        i64::from(area.top),
    );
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

fn draw_step(picture: &mut RgbaImage, at: Point, number: u32, color: Rgb, radius: f32) {
    let Some(circle) = PathBuilder::from_circle(at.0, at.1, radius) else {
        return;
    };
    let corners = [
        (at.0 - radius, at.1 - radius),
        (at.0 + radius, at.1 + radius),
    ];

    blend_shape(
        picture,
        bounds_of(&corners, 1.0),
        color,
        Blend::Over,
        |mask, t| mask.fill_path(&circle, &white(), FillRule::Winding, t, None),
    );

    let label = number.to_string();
    let size = radius * if label.len() > 1 { 1.05 } else { 1.25 };
    let (widths, _) = text_extent(&label, size);
    let width = widths.first().copied().unwrap_or(0.0);
    // Digits are about 0.73 of the size tall; centre them on the circle.
    let top = at.1 + 0.365 * size - ascent(size);

    draw_text(
        picture,
        (at.0 - width / 2.0, top),
        &label,
        contrast_on(color),
        size,
    );
}

/// White, or near-black on light colours.
pub(crate) fn contrast_on(color: Rgb) -> Rgb {
    let luma =
        0.299 * f32::from(color[0]) + 0.587 * f32::from(color[1]) + 0.114 * f32::from(color[2]);

    if luma > 170.0 {
        [0x18, 0x18, 0x1b]
    } else {
        [0xff, 0xff, 0xff]
    }
}

fn ascent(size: f32) -> f32 {
    font().map_or(size * 0.97, |font| {
        font.as_scaled(PxScale::from(size)).ascent()
    })
}

/// `picture` on `backdrop`: a gradient with rounded corners (outside them is transparent),
/// the picture's own corners rounded, and a soft shadow under it.
pub(crate) fn backdrop(picture: &RgbaImage, backdrop: Backdrop) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let pad = backdrop.padding;
    let (outer_w, outer_h) = (width + 2 * pad, height + 2 * pad);
    let Some(mut canvas) = Pixmap::new(outer_w, outer_h) else {
        return picture.clone();
    };
    let (from, to) = backdrop.colors();
    let outer = rounded_rect(
        0.0,
        0.0,
        outer_w as f32,
        outer_h as f32,
        backdrop.outer_radius(),
    );
    let gradient = LinearGradient::new(
        tiny_skia::Point::from_xy(0.0, 0.0),
        tiny_skia::Point::from_xy(outer_w as f32, outer_h as f32),
        vec![
            GradientStop::new(0.0, skia_color(from)),
            GradientStop::new(1.0, skia_color(to)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    );

    if let (Some(shader), Some(outer)) = (gradient, &outer) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };

        canvas.fill_path(
            outer,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    let radius = backdrop.roundness as f32;
    let (x, y) = (pad as f32, pad as f32);

    if backdrop.shadow > 0
        && pad > 0
        && let Some(outer) = &outer
    {
        draw_shadow(
            &mut canvas,
            backdrop,
            outer,
            (x, y, width as f32, height as f32),
        );
    }

    if let (Some(inner), Some(source)) = (
        rounded_rect(x, y, width as f32, height as f32, radius),
        to_pixmap(picture),
    ) {
        let paint = Paint {
            shader: Pattern::new(
                source.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Nearest,
                1.0,
                Transform::from_translate(x, y),
            ),
            anti_alias: true,
            ..Paint::default()
        };

        canvas.fill_path(
            &inner,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    from_pixmap(&canvas)
}

/// A blurred dark copy of the picture's shape, a little lower, kept inside the backdrop.
fn draw_shadow(
    canvas: &mut Pixmap,
    backdrop: Backdrop,
    outer: &tiny_skia::Path,
    (x, y, w, h): (f32, f32, f32, f32),
) {
    let (blur, drop, opacity) = backdrop.shadow_shape();
    let (Some(mut shade), Some(mut clip), Some(shape)) = (
        Pixmap::new(canvas.width(), canvas.height()),
        Mask::new(canvas.width(), canvas.height()),
        rounded_rect(x, y + drop, w, h, backdrop.roundness as f32),
    ) else {
        return;
    };
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    paint.set_color(
        tiny_skia::Color::from_rgba(0.0, 0.0, 0.0, opacity).unwrap_or(tiny_skia::Color::BLACK),
    );
    shade.fill_path(
        &shape,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    // Three box blurs come close to a Gaussian one.
    blur_alpha(&mut shade, (blur / 2.0).round() as usize, 3);
    clip.fill_path(outer, FillRule::Winding, true, Transform::identity());
    canvas.draw_pixmap(
        0,
        0,
        shade.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&clip),
    );
}

/// Blur a black pixmap (only its alpha varies) with `passes` box blurs of `radius`.
fn blur_alpha(pixmap: &mut Pixmap, radius: usize, passes: usize) {
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);

    if radius == 0 || w == 0 || h == 0 {
        return;
    }

    let mut alpha: Vec<u8> = pixmap
        .data()
        .chunks_exact(4)
        .map(|pixel| pixel[3])
        .collect();
    let mut turned = vec![0u8; w * h];

    for _ in 0..passes {
        blur_rows(&mut alpha, w, radius);
        transpose(&alpha, &mut turned, w, h);
        blur_rows(&mut turned, h, radius);
        transpose(&turned, &mut alpha, h, w);
    }

    for (pixel, value) in pixmap.data_mut().chunks_exact_mut(4).zip(alpha) {
        // Black, premultiplied: the colour channels stay 0.
        pixel[3] = value;
    }
}

/// Box-blur each row of `width` values (outside the row counts as 0).
fn blur_rows(values: &mut [u8], width: usize, radius: usize) {
    let span = (2 * radius + 1) as u32;
    let mut row = vec![0u8; width];

    for line in values.chunks_exact_mut(width) {
        row.copy_from_slice(line);

        let mut sum: u32 = row[..=radius.min(width - 1)]
            .iter()
            .map(|v| u32::from(*v))
            .sum();

        for x in 0..width {
            line[x] = (sum / span) as u8;

            if let Some(next) = row.get(x + radius + 1) {
                sum += u32::from(*next);
            }
            if x >= radius {
                sum -= u32::from(row[x - radius]);
            }
        }
    }
}

/// `from` (rows of `width`) turned so its columns are rows, into `to`.
fn transpose(from: &[u8], to: &mut [u8], width: usize, height: usize) {
    for y in 0..height {
        for x in 0..width {
            to[x * height + y] = from[y * width + x];
        }
    }
}

fn skia_color(color: Rgb) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(color[0], color[1], color[2], 255)
}

/// A rectangle with rounded corners of `radius`.
fn rounded_rect(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<tiny_skia::Path> {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    // Control point distance that makes a cubic close to a quarter circle.
    let c = r * 0.552_284_8;
    let mut path = PathBuilder::new();

    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.cubic_to(x + w - r + c, y, x + w, y + r - c, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.cubic_to(x + w, y + h - r + c, x + w - r + c, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.cubic_to(x + r - c, y + h, x, y + h - r + c, x, y + h - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    path.close();
    path.finish()
}

fn to_pixmap(picture: &RgbaImage) -> Option<Pixmap> {
    let (width, height) = picture.dimensions();
    let mut data = picture.as_raw().clone();

    for pixel in data.chunks_exact_mut(4) {
        let alpha = u16::from(pixel[3]);

        for channel in &mut pixel[..3] {
            *channel = (u16::from(*channel) * alpha / 255) as u8;
        }
    }

    Pixmap::from_vec(data, IntSize::from_wh(width, height)?)
}

fn from_pixmap(pixmap: &Pixmap) -> RgbaImage {
    let mut picture = RgbaImage::new(pixmap.width(), pixmap.height());

    for (target, source) in picture.pixels_mut().zip(pixmap.pixels()) {
        let color = PremultipliedColorU8::demultiply(source);

        *target = Rgba([color.red(), color.green(), color.blue(), color.alpha()]);
    }

    picture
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

pub(crate) fn draw_text(picture: &mut RgbaImage, at: Point, text: &str, color: Rgb, size: f32) {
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

    const BLACK: Rgb = [0x11, 0x11, 0x11];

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
                color: BLACK,
                size: 30.0,
            },
        ] {
            draw(&mut picture, &mark, CoverStyle::Solid);
        }
    }

    #[test]
    fn lines_and_ellipses_are_drawn_in_their_colour() {
        let mut picture = white_picture();

        draw(
            &mut picture,
            &Mark::Line {
                from: (5.0, 50.0),
                to: (95.0, 50.0),
                color: BLACK,
                width: 4.0,
            },
            CoverStyle::Solid,
        );

        assert_eq!(picture.get_pixel(50, 50).0, [0x11, 0x11, 0x11, 255]);
        assert_eq!(picture.get_pixel(50, 40).0, [255, 255, 255, 255]);

        let mut picture = white_picture();
        let area = Area {
            left: 10,
            top: 10,
            width: 60,
            height: 40,
        };

        draw(
            &mut picture,
            &Mark::Ellipse {
                area,
                color: BLACK,
                width: 4.0,
            },
            CoverStyle::Solid,
        );

        // On the left of the oval, not in its corner or its middle.
        assert_eq!(picture.get_pixel(12, 30).0, [0x11, 0x11, 0x11, 255]);
        assert_eq!(picture.get_pixel(11, 11).0, [255, 255, 255, 255]);
        assert_eq!(picture.get_pixel(40, 30).0, [255, 255, 255, 255]);
    }

    #[test]
    fn magnify_enlarges_the_middle_of_its_area() {
        // A black dot of 4 x 4 in the middle of a 40 x 40 area.
        let mut picture = RgbaImage::from_fn(60, 60, |x, y| {
            if (28..32).contains(&x) && (28..32).contains(&y) {
                Rgba([0, 0, 0, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        });
        let area = Area {
            left: 10,
            top: 10,
            width: 40,
            height: 40,
        };

        magnify(&mut picture, area, 2.0);

        // Twice as large: about 8 x 8 now, so (26, 30) is dark and was white before.
        assert!(picture.get_pixel(26, 30).0[0] < 64);
        assert!(picture.get_pixel(30, 30).0[0] < 64);
        assert_eq!(picture.get_pixel(5, 5).0, [255, 255, 255, 255]);
        // An area off the picture is left alone.
        magnify(
            &mut picture,
            Area {
                left: 59,
                top: 59,
                width: 30,
                height: 30,
            },
            2.0,
        );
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
                color: BLACK,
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
                color: BLACK,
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
        assert_eq!(Tool::for_key("1"), Some(Tool::Arrow));
        assert_eq!(Tool::for_key("7"), Some(Tool::Step));
        assert_eq!(Tool::for_key("9"), Some(Tool::Magnify));
        assert_eq!(Tool::for_key("0"), Some(Tool::Hide));
        assert_eq!(Tool::for_key("c"), Some(Tool::Crop));
        assert_eq!(Tool::for_key("x"), None);

        // Every tool's tooltip names the key that picks it.
        for tool in Tool::ALL {
            let key = tool
                .tip()
                .rsplit_once('(')
                .map(|(_, key)| key.trim_end_matches(')').to_lowercase());

            assert_eq!(
                key.as_deref().and_then(Tool::for_key),
                Some(tool),
                "{tool:?}"
            );
        }
    }

    #[test]
    fn steps_are_numbered_in_order_with_a_readable_number() {
        let mut edits = Edits::default();

        assert_eq!(edits.next_step(), 1);

        let step = |number| Mark::Step {
            at: (30.0, 30.0),
            number,
            color: COLORS[0],
            radius: 14.0,
        };

        edits.marks.push(step(1));
        edits.marks.push(Mark::Hide(Area {
            left: 0,
            top: 0,
            width: 4,
            height: 4,
        }));
        assert_eq!(edits.next_step(), 2);

        let mut picture = white_picture();

        draw(&mut picture, &step(7), CoverStyle::Solid);

        let red = COLORS[0];

        // The circle's edge is the colour, its middle has the white number.
        assert_eq!(picture.get_pixel(30, 18).0, [red[0], red[1], red[2], 255]);
        assert!(
            (14..46)
                .flat_map(|x| (20..40).map(move |y| (x, y)))
                .any(|(x, y)| picture.get_pixel(x, y).0[1] > 200)
        );
        assert_eq!(contrast_on(COLORS[5]), [0x18, 0x18, 0x1b]);
        assert_eq!(contrast_on(COLORS[3]), [0xff, 0xff, 0xff]);
    }

    #[test]
    fn the_backdrop_surrounds_the_picture_with_a_gradient_and_a_shadow() {
        let picture = RgbaImage::from_pixel(200, 100, Rgba([10, 20, 30, 255]));
        let flat = Backdrop {
            shadow: 0,
            ..Backdrop::default()
        };
        let plain = backdrop(&picture, flat);
        let pad = flat.padding;

        assert_eq!(plain.dimensions(), (200 + 2 * pad, 100 + 2 * pad));
        // The picture, untouched, in the middle.
        assert_eq!(plain.get_pixel(pad + 100, pad + 50).0, [10, 20, 30, 255]);
        // Its corner is rounded: the backdrop shows there.
        assert_ne!(plain.get_pixel(pad, pad).0, [10, 20, 30, 255]);
        // The outer corner is transparent; the edges are opaque gradient.
        assert_eq!(plain.get_pixel(0, 0).0[3], 0);

        let left = plain.get_pixel(2, plain.height() / 2).0;

        assert_eq!(left[3], 255);
        assert!(left[2] > left[1], "indigo-ish on the left: {left:?}");

        // The shadow darkens the backdrop just under the picture.
        let shadowed = backdrop(&picture, Backdrop::default());
        let under = (pad + 100, pad + 100 + 8);
        let sum = |p: [u8; 4]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);

        assert!(
            sum(shadowed.get_pixel(under.0, under.1).0) + 30
                < sum(plain.get_pixel(under.0, under.1).0)
        );
        // The picture itself is not shaded.
        assert_eq!(shadowed.get_pixel(pad + 100, pad + 50).0, [10, 20, 30, 255]);
    }

    #[test]
    fn marks_can_be_turned_off_and_deleted() {
        let mark = |n| {
            Mark::Hide(Area {
                left: n,
                top: 0,
                width: 5,
                height: 5,
            })
        };
        let mut edits = Edits {
            marks: vec![mark(0), mark(1), mark(2)],
            ..Edits::default()
        };

        edits.toggle_hidden(2);
        assert_eq!(edits.shown_marks().count(), 2);

        // Deleting an earlier mark keeps the same mark turned off.
        edits.remove(0);
        assert_eq!(edits.hidden, vec![1]);
        assert_eq!(
            edits.shown_marks().cloned().collect::<Vec<_>>(),
            vec![mark(1)]
        );

        edits.toggle_hidden(1);
        assert!(edits.hidden.is_empty());
        assert_eq!(edits.marks[1].label(), "Hide");
    }
}
