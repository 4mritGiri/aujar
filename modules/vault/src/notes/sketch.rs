//! A note's drawing: shapes, not pixels, so it stays sharp, small, and editable.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// The drawing area's height in pixels.
pub const HEIGHTS: std::ops::RangeInclusive<u16> = 120..=620;
const HEIGHT: u16 = 240;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    #[default]
    Pen,
    Highlighter,
    Rect,
    Ellipse,
    Diamond,
    Arrow,
    Line,
    Text,
}

/// A point in tenths of a pixel.
pub type At = (i32, i32);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub tool: Tool,
    /// `0xRRGGBB`; `None` is the theme's text color.
    pub color: Option<u32>,
    /// The line's width in tenths of a pixel.
    pub width: u16,
    /// Every point of a stroke, both corners of a shape, or where a text starts.
    pub points: Vec<At>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sketch {
    pub height: u16,
    pub shapes: Vec<Shape>,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            height: HEIGHT,
            shapes: Vec::new(),
        }
    }
}

/// How far `p` is from the line from `a` to `b`, squared.
fn distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let along = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + along * dx - p.0, a.1 + along * dy - p.1);

    x * x + y * y
}

fn float((x, y): At) -> (f64, f64) {
    (f64::from(x), f64::from(y))
}

impl Shape {
    fn is_stroke(&self) -> bool {
        matches!(self.tool, Tool::Pen | Tool::Highlighter)
    }

    /// The first and the last point.
    pub fn ends(&self) -> Option<(At, At)> {
        Some((*self.points.first()?, *self.points.last()?))
    }

    /// The lines to draw, as chains of points. An ellipse is a many-sided chain; a text has none.
    pub fn chains(&self) -> Vec<Vec<(f64, f64)>> {
        const SIDES: u32 = 48;

        let Some((from, to)) = self.ends() else {
            return Vec::new();
        };
        let ((ax, ay), (bx, by)) = (float(from), float(to));
        let (mx, my) = ((ax + bx) / 2.0, (ay + by) / 2.0);

        match self.tool {
            Tool::Pen | Tool::Highlighter => {
                vec![self.points.iter().copied().map(float).collect()]
            }
            Tool::Rect => vec![vec![(ax, ay), (bx, ay), (bx, by), (ax, by), (ax, ay)]],
            Tool::Diamond => vec![vec![(mx, ay), (bx, my), (mx, by), (ax, my), (mx, ay)]],
            Tool::Line => vec![vec![(ax, ay), (bx, by)]],
            Tool::Arrow => {
                let angle = (by - ay).atan2(bx - ax);
                let head = 100.0 + f64::from(self.width);
                let side = |turn: f64| {
                    (
                        bx - head * (angle + turn).cos(),
                        by - head * (angle + turn).sin(),
                    )
                };

                vec![
                    vec![(ax, ay), (bx, by)],
                    vec![side(0.48), (bx, by), side(-0.48)],
                ]
            }
            Tool::Ellipse => {
                let (rx, ry) = ((bx - ax).abs() / 2.0, (by - ay).abs() / 2.0);

                vec![
                    (0..=SIDES)
                        .map(|side| {
                            let turn = f64::from(side) / f64::from(SIDES) * std::f64::consts::TAU;

                            (mx + rx * turn.cos(), my + ry * turn.sin())
                        })
                        .collect(),
                ]
            }
            Tool::Text => Vec::new(),
        }
    }

    fn is_touched(&self, at: At, radius: i32) -> bool {
        if self.tool == Tool::Text {
            // About how large it is drawn: 14 px letters.
            let Some(&(x, y)) = self.points.first() else {
                return true;
            };
            let width = i32::try_from(self.text.chars().count()).unwrap_or(i32::MAX / 80) * 80;

            return (x - radius..=x + width + radius).contains(&at.0)
                && (y - 100 - radius..=y + 100 + radius).contains(&at.1);
        }

        let reach = f64::from(radius) + f64::from(self.width) / 2.0;

        self.chains().iter().any(|chain| match chain.as_slice() {
            [only] => distance(float(at), *only, *only) <= reach * reach,
            chain => chain
                .windows(2)
                .any(|pair| distance(float(at), pair[0], pair[1]) <= reach * reach),
        })
    }
}

impl Sketch {
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    /// Rub out what is within `radius` of `at` (tenths of a pixel): strokes lose the part that
    /// is touched, other shapes and texts go whole. Returns whether anything changed.
    pub fn erase(&mut self, at: At, radius: i32) -> bool {
        if !self.shapes.iter().any(|shape| shape.is_touched(at, radius)) {
            return false;
        }

        let mut kept = Vec::with_capacity(self.shapes.len() + 1);

        for shape in std::mem::take(&mut self.shapes) {
            if !shape.is_touched(at, radius) {
                kept.push(shape);
            } else if shape.is_stroke() {
                let reach = f64::from(radius) + f64::from(shape.width) / 2.0;
                let near = |p: (f64, f64)| distance(float(at), p, p) <= reach * reach;
                let mut part: Vec<At> = Vec::new();
                let mut parts = Vec::new();

                for (index, &point) in shape.points.iter().enumerate() {
                    // A long straight piece is cut even when neither of its ends is touched.
                    let crossed = index
                        .checked_sub(1)
                        .and_then(|before| shape.points.get(before))
                        .is_some_and(|&before| {
                            distance(float(at), float(before), float(point)) <= reach * reach
                        });

                    if crossed || near(float(point)) {
                        parts.push(std::mem::take(&mut part));
                    }

                    if !near(float(point)) {
                        part.push(point);
                    }
                }

                parts.push(part);
                kept.extend(
                    parts
                        .into_iter()
                        .filter(|part| part.len() > 1)
                        .map(|points| Shape {
                            points,
                            ..shape.clone()
                        }),
                );
            }
        }

        self.shapes = kept;
        true
    }

    /// The drawing as an SVG picture `width` pixels wide, with `ink` (`0xRRGGBB`) for the
    /// theme's text color on `paper`.
    pub fn to_svg(&self, width: u32, ink: u32, paper: u32) -> String {
        let height = self.height;
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
             viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" \
             fill=\"#{paper:06x}\"/>"
        );

        for shape in &self.shapes {
            let color = shape.color.unwrap_or(ink) & 0xff_ff_ff;

            if shape.tool == Tool::Text {
                if let Some(&(x, y)) = shape.points.first() {
                    let _ = write!(
                        svg,
                        "<text x=\"{}\" y=\"{}\" font-family=\"Inter, sans-serif\" \
                         font-size=\"14\" font-weight=\"500\" fill=\"#{color:06x}\">{}</text>",
                        f64::from(x) / 10.0,
                        f64::from(y) / 10.0 + 5.0,
                        escape(&shape.text)
                    );
                }

                continue;
            }

            for chain in shape.chains() {
                let _ = write!(
                    svg,
                    "<polyline fill=\"none\" stroke=\"#{color:06x}\" stroke-width=\"{}\" \
                     stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-opacity=\"{}\" \
                     points=\"",
                    f64::from(shape.width) / 10.0,
                    if shape.tool == Tool::Highlighter {
                        0.28
                    } else {
                        1.0
                    }
                );

                for (x, y) in chain {
                    let _ = write!(svg, "{:.1},{:.1} ", x / 10.0, y / 10.0);
                }

                svg.push_str("\"/>");
            }
        }

        svg.push_str("</svg>");
        svg
    }
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .fold(String::new(), |mut out, c| {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }

            out
        })
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(tool: Tool, points: &[At]) -> Shape {
        Shape {
            tool,
            width: 20,
            points: points.to_vec(),
            ..Shape::default()
        }
    }

    fn sketch(shape: Shape) -> Sketch {
        Sketch {
            shapes: vec![shape],
            ..Sketch::default()
        }
    }

    #[test]
    fn the_eraser_cuts_a_stroke_in_two() {
        let points: Vec<At> = (0..=20).map(|x| (x * 50, 0)).collect();
        let mut drawing = sketch(shape(Tool::Pen, &points));

        assert!(!drawing.erase((500, 400), 60));
        assert!(drawing.erase((500, 0), 60));
        assert_eq!(drawing.shapes.len(), 2);
        assert_eq!(drawing.shapes[0].points[0], (0, 0));
        assert_eq!(drawing.shapes[1].points.last(), Some(&(1000, 0)));
    }

    #[test]
    fn the_eraser_takes_shapes_whole_and_only_by_their_lines() {
        let mut drawing = sketch(shape(Tool::Rect, &[(0, 0), (1000, 1000)]));

        assert!(!drawing.erase((500, 500), 60), "inside the box is empty");
        assert!(drawing.erase((1000, 500), 60));
        assert!(drawing.is_empty());

        let mut long = sketch(shape(Tool::Pen, &[(0, 0), (1000, 0)]));

        assert!(long.erase((500, 0), 60));
        assert!(long.is_empty(), "nothing with two points is left");
    }

    #[test]
    fn the_picture_has_every_shape_and_safe_text() {
        let mut drawing = sketch(shape(Tool::Arrow, &[(0, 0), (500, 0)]));

        drawing.shapes.push(Shape {
            text: "a<b> & c".to_owned(),
            ..shape(Tool::Text, &[(10, 10)])
        });

        let svg = drawing.to_svg(300, 0x11_18_27, 0xff_ff_ff);

        assert_eq!(svg.matches("<polyline").count(), 2);
        assert!(svg.contains("a&lt;b&gt; &amp; c"));
        assert!(svg.contains("#111827"));
    }
}

// endregion: --- Tests
