//! A whiteboard. It is kept as Excalidraw's own format, so a board can be opened there and one
//! from there here; what this does not know is kept as it is.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;

pub type At = (f64, f64);

/// The ground sticky notes have.
pub const STICKY: &str = "#ffec99";
const NONE: &str = "transparent";
/// Between a shape and the arrow that points at it.
const GAP: f64 = 6.;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Binding {
    pub element_id: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Element {
    pub id: String,
    /// `rectangle`, `diamond`, `ellipse`, `arrow`, `line`, `freedraw`, `text`, `frame`, ...
    #[serde(rename = "type")]
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub angle: f64,
    pub stroke_color: String,
    pub background_color: String,
    pub fill_style: String,
    pub stroke_width: f64,
    /// `solid`, `dashed` or `dotted`.
    pub stroke_style: String,
    pub roughness: f64,
    /// 0 to 100.
    pub opacity: f64,
    pub seed: f64,
    pub is_deleted: bool,
    /// Round corners, when not null.
    pub roundness: Option<Value>,
    /// Of lines, from `x`, `y`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Vec<f64>>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub font_size: f64,
    /// The shape a text is the label of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_binding: Option<Binding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_binding: Option<Binding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_arrowhead: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_arrowhead: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde wants a reference")]
fn is_zero(number: &f64) -> bool {
    *number == 0.
}

impl Default for Element {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: String::new(),
            x: 0.,
            y: 0.,
            width: 0.,
            height: 0.,
            angle: 0.,
            stroke_color: "#1e1e1e".to_owned(),
            background_color: NONE.to_owned(),
            fill_style: "solid".to_owned(),
            stroke_width: 2.,
            stroke_style: "solid".to_owned(),
            roughness: 0.,
            opacity: 100.,
            seed: 1.,
            is_deleted: false,
            roundness: None,
            points: Vec::new(),
            text: String::new(),
            font_size: 0.,
            container_id: None,
            start_binding: None,
            end_binding: None,
            start_arrowhead: None,
            end_arrowhead: None,
            rest: Map::new(),
        }
    }
}

/// `#ff8800` as a number.
pub fn color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;

    match digits.len() {
        6 | 8 => u32::from_str_radix(digits.get(..6)?, 16).ok(),
        3 => {
            let short = u32::from_str_radix(digits, 16).ok()?;

            Some(
                ((short >> 8) & 15) * 0x11_00_00
                    + ((short >> 4) & 15) * 0x11_00
                    + (short & 15) * 0x11,
            )
        }
        _ => None,
    }
}

fn turned((x, y): At, (cx, cy): At, angle: f64) -> At {
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (x - cx, y - cy);

    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}

fn to_segment(p: At, a: At, b: At) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0. {
        0.
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0., 1.)
    };

    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

impl Element {
    pub fn is_line(&self) -> bool {
        matches!(self.kind.as_str(), "arrow" | "line" | "freedraw")
    }

    /// Something a label or an arrow can go on.
    pub fn is_shape(&self) -> bool {
        matches!(self.kind.as_str(), "rectangle" | "diamond" | "ellipse")
    }

    /// Left, top, right, bottom, before it is turned.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        if self.is_line() && !self.points.is_empty() {
            let mut bounds = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);

            for (x, y) in self.path() {
                bounds.0 = bounds.0.min(x);
                bounds.1 = bounds.1.min(y);
                bounds.2 = bounds.2.max(x);
                bounds.3 = bounds.3.max(y);
            }

            return bounds;
        }

        (
            self.x.min(self.x + self.width),
            self.y.min(self.y + self.height),
            self.x.max(self.x + self.width),
            self.y.max(self.y + self.height),
        )
    }

    pub fn center(&self) -> At {
        let (left, top, right, bottom) = self.bounds();

        (f64::midpoint(left, right), f64::midpoint(top, bottom))
    }

    /// A line's points on the board.
    pub fn path(&self) -> Vec<At> {
        self.points
            .iter()
            .filter_map(|point| Some((self.x + point.first()?, self.y + point.get(1)?)))
            .collect()
    }

    /// Give a line these points.
    pub fn set_path(&mut self, path: &[At]) {
        let Some((x, y)) = path.first().copied() else {
            return;
        };

        self.x = x;
        self.y = y;
        self.points = path.iter().map(|p| vec![p.0 - x, p.1 - y]).collect();

        let (left, top, right, bottom) = self.bounds();

        self.width = right - left;
        self.height = bottom - top;
    }

    /// The closed outline of a shape.
    fn outline(&self) -> Vec<At> {
        let (left, top, right, bottom) = self.bounds();
        let (cx, cy) = self.center();
        let (w, h) = (right - left, bottom - top);

        match self.kind.as_str() {
            "ellipse" => (0..48)
                .map(|step| {
                    let angle = f64::from(step) / 48. * std::f64::consts::TAU;

                    (cx + angle.cos() * w / 2., cy + angle.sin() * h / 2.)
                })
                .collect(),
            "diamond" => vec![(cx, top), (right, cy), (cx, bottom), (left, cy)],
            "rectangle" if self.roundness.is_some() => {
                let radius = (w.min(h) * 0.25).min(16.);
                let corners = [
                    (right - radius, top + radius, -0.25),
                    (right - radius, bottom - radius, 0.),
                    (left + radius, bottom - radius, 0.25),
                    (left + radius, top + radius, 0.5),
                ];

                corners
                    .into_iter()
                    .flat_map(|(x, y, from)| {
                        (0..=6).map(move |step| {
                            let angle = (from + f64::from(step) / 24.) * std::f64::consts::TAU;

                            (x + angle.cos() * radius, y + angle.sin() * radius)
                        })
                    })
                    .collect()
            }
            _ => vec![(left, top), (right, top), (right, bottom), (left, bottom)],
        }
    }

    /// The closed area its background fills, turned.
    pub fn ground(&self) -> Option<(Vec<At>, u32)> {
        let color = color(&self.background_color).filter(|_| self.is_shape())?;
        let center = self.center();
        let outline = self
            .outline()
            .into_iter()
            .map(|at| turned(at, center, self.angle))
            .collect();

        Some((outline, color))
    }

    /// The lines to draw it with, turned. A hand-drawn one shakes a little, always the same.
    pub fn strokes(&self) -> Vec<Vec<At>> {
        let mut chains = Vec::new();

        if self.is_shape() || self.kind == "frame" {
            let mut outline = self.outline();

            outline.extend(outline.first().copied());
            chains.push(outline);
        } else if self.is_line() {
            let path = self.path();

            for (head, end, before) in [
                (&self.start_arrowhead, path.first(), path.get(1)),
                (&self.end_arrowhead, path.last(), path.iter().nth_back(1)),
            ] {
                if let (Some(_), Some(end), Some(before)) = (head, end, before) {
                    let length = (end.0 - before.0).hypot(end.1 - before.1);
                    let size = (10. + self.stroke_width * 3.).min(length / 2.);
                    let back = (before.1 - end.1).atan2(before.0 - end.0);
                    let tip = |turn: f64| {
                        (
                            end.0 + (back + turn).cos() * size,
                            end.1 + (back + turn).sin() * size,
                        )
                    };

                    chains.push(vec![tip(0.45), *end, tip(-0.45)]);
                }
            }

            chains.insert(
                0,
                if self.roundness.is_some() && path.len() > 2 {
                    smooth(&path)
                } else {
                    path
                },
            );
        }

        if self.roughness > 0. && self.kind != "freedraw" {
            chains = chains
                .iter()
                .enumerate()
                .flat_map(|(at, chain)| {
                    [0, 1].map(|pass| {
                        shaken(chain, self.roughness, self.seed + (at * 2 + pass) as f64)
                    })
                })
                .collect();
        }

        if self.angle != 0. {
            let center = self.center();

            for point in chains.iter_mut().flatten() {
                *point = turned(*point, center, self.angle);
            }
        }

        chains
    }

    /// Whether `at` is on it: anywhere in a filled or labelled shape, else near its line.
    pub fn is_at(&self, at: At, near: f64, filled: bool) -> bool {
        let at = turned(at, self.center(), -self.angle);
        let near = near + self.stroke_width / 2.;
        let (left, top, right, bottom) = self.bounds();
        let inside_box = at.0 >= left - near
            && at.0 <= right + near
            && at.1 >= top - near
            && at.1 <= bottom + near;

        if !inside_box {
            return false;
        }

        let on = |path: &[At]| match path {
            [only] => (at.0 - only.0).hypot(at.1 - only.1) <= near,
            path => path
                .windows(2)
                .any(|pair| to_segment(at, pair[0], pair[1]) <= near),
        };

        if self.is_line() {
            return on(&self.path());
        }

        if !self.is_shape() && self.kind != "frame" {
            return true;
        }

        let mut outline = self.outline();

        outline.extend(outline.first().copied());

        let solid = self.kind != "frame" && (filled || color(&self.background_color).is_some());

        on(&outline) || (solid && is_inside(at, &outline))
    }

    /// Where a line from its middle to `toward` leaves it, a little outside.
    fn edge(&self, toward: At) -> At {
        let center = self.center();
        let aim = turned(toward, center, -self.angle);
        let (dx, dy) = (aim.0 - center.0, aim.1 - center.1);
        let length = dx.hypot(dy);

        if length < 1. {
            return center;
        }

        let (left, top, right, bottom) = self.bounds();
        let (half_w, half_h) = (((right - left) / 2.).max(1.), ((bottom - top) / 2.).max(1.));
        let (ux, uy) = (dx / length, dy / length);
        let reach = match self.kind.as_str() {
            "ellipse" => 1. / (ux / half_w).hypot(uy / half_h),
            "diamond" => 1. / (ux.abs() / half_w + uy.abs() / half_h),
            _ => (half_w / ux.abs().max(1e-9)).min(half_h / uy.abs().max(1e-9)),
        } + GAP;

        turned(
            (center.0 + ux * reach, center.1 + uy * reach),
            center,
            self.angle,
        )
    }

    fn move_by(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }
}

fn is_inside(at: At, outline: &[At]) -> bool {
    outline.windows(2).fold(false, |inside, pair| {
        let (a, b) = (pair[0], pair[1]);
        let crosses =
            (a.1 > at.1) != (b.1 > at.1) && at.0 < (b.0 - a.0) * (at.1 - a.1) / (b.1 - a.1) + a.0;

        inside != crosses
    })
}

/// A curve through the points.
fn smooth(path: &[At]) -> Vec<At> {
    let point = |at: isize| path[at.clamp(0, path.len() as isize - 1) as usize];
    let mut out = Vec::with_capacity(path.len() * 8);

    for at in 0..path.len() as isize - 1 {
        let (a, b, c, d) = (point(at - 1), point(at), point(at + 1), point(at + 2));

        for step in 0..8 {
            let t = f64::from(step) / 8.;
            let mix = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * (2. * b
                    + (c - a) * t
                    + (2. * a - 5. * b + 4. * c - d) * t * t
                    + (3. * b - a - 3. * c + d) * t * t * t)
            };

            out.push((mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1)));
        }
    }

    out.extend(path.last().copied());
    out
}

/// `path` as a hand would draw it.
fn shaken(path: &[At], roughness: f64, seed: f64) -> Vec<At> {
    let mut state = (seed.abs() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut wobble = |size: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 11) as f64 / (1_u64 << 53) as f64 - 0.5) * size
    };
    let mut out = Vec::with_capacity(path.len() * 2);

    for (index, pair) in path.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let size = roughness * (length / 60.).clamp(0.3, 1.8);

        if index == 0 {
            out.push((a.0 + wobble(size), a.1 + wobble(size)));
        }

        if length > 30. {
            out.push((
                f64::midpoint(a.0, b.0) + wobble(size * 1.6),
                f64::midpoint(a.1, b.1) + wobble(size * 1.6),
            ));
        }

        out.push((b.0 + wobble(size), b.1 + wobble(size)));
    }

    if out.is_empty() {
        path.to_vec()
    } else {
        smooth(&out)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    pub elements: Vec<Element>,
    /// Everything else in the file.
    rest: Map<String, Value>,
}

impl Board {
    /// Read a note's text; none is an empty board. Anything else that is no board is an error,
    /// so that it is not written over.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }

        let error = |error: serde_json::Error| format!("not a board: {error}");
        let mut rest: Map<String, Value> = serde_json::from_str(text).map_err(error)?;
        let elements = rest
            .remove("elements")
            .ok_or_else(|| "not a board: it has no elements".to_owned())?;
        let mut elements: Vec<Element> = serde_json::from_value(elements).map_err(error)?;

        elements.retain(|element| !element.is_deleted);
        Ok(Self { elements, rest })
    }

    pub fn to_text(&self) -> String {
        if self.elements.is_empty() {
            return String::new();
        }

        let mut file = self.rest.clone();

        for (key, value) in [
            ("type", json!("excalidraw")),
            ("version", json!(2)),
            ("source", json!("https://github.com/4mritGiri/aujar")),
        ] {
            file.entry(key).or_insert(value);
        }

        file.insert("elements".to_owned(), json!(self.elements));
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// The words on it, one text to a line.
    pub fn words(&self) -> String {
        let words: Vec<&str> = self
            .elements
            .iter()
            .map(|element| element.text.trim())
            .filter(|text| !text.is_empty())
            .collect();

        words.join("\n")
    }

    /// The color to draw `element` with. Words on a shape in a color of its own have to be read
    /// on that, whatever the theme is.
    pub fn ink_of(&self, element: &Element, ink: u32) -> Option<u32> {
        let own = shown(&element.stroke_color, ink)?;
        let ground = element
            .container_id
            .as_deref()
            .filter(|_| shown(&element.stroke_color, !own & 0xff_ffff) != Some(own))
            .and_then(|id| self.get(id))
            .and_then(|shape| shape.ground());

        Some(match ground {
            Some((_, ground)) => {
                let part = |shift: u32| (ground >> shift) & 0xff;
                let bright = part(16) * 30 + part(8) * 59 + part(0) * 11;

                if bright > 128 * 100 {
                    0x1e1e1e
                } else {
                    0xf4f6fb
                }
            }
            None => own,
        })
    }

    pub fn get(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|element| element.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Element> {
        self.elements.iter_mut().find(|element| element.id == id)
    }

    /// Put an element on top; returns its id.
    pub fn add(&mut self, mut element: Element) -> String {
        let highest = self
            .elements
            .iter()
            .filter_map(|element| element.id.strip_prefix("aujar-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);

        element.id = format!("aujar-{}", highest + 1);
        element.seed = (highest * 7 + 1) as f64;

        let id = element.id.clone();

        self.elements.push(element);
        id
    }

    /// The label of a shape.
    pub fn label(&self, id: &str) -> Option<&Element> {
        self.elements
            .iter()
            .find(|element| element.container_id.as_deref() == Some(id))
    }

    /// The topmost element at a place. A label is part of its shape.
    pub fn hit(&self, at: At, near: f64) -> Option<&str> {
        self.elements
            .iter()
            .rev()
            .filter(|element| element.is_at(at, near, self.label(&element.id).is_some()))
            .map(|element| element.container_id.as_deref().unwrap_or(&element.id))
            .find(|id| self.get(id).is_some())
    }

    /// What lies wholly in the box between two corners.
    pub fn within(&self, a: At, b: At) -> Vec<String> {
        let (left, right) = (a.0.min(b.0), a.0.max(b.0));
        let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));

        self.elements
            .iter()
            .filter(|element| element.container_id.is_none())
            .filter(|element| {
                let (l, t, r, b) = element.bounds();

                l >= left && r <= right && t >= top && b <= bottom
            })
            .map(|element| element.id.clone())
            .collect()
    }

    /// The box around these elements, or around all when `ids` is empty.
    pub fn around(&self, ids: &[String]) -> Option<(f64, f64, f64, f64)> {
        self.elements
            .iter()
            .filter(|element| ids.is_empty() || ids.contains(&element.id))
            .map(|element| {
                let (left, top, right, bottom) = element.bounds();
                let center = element.center();
                let corners = [(left, top), (right, top), (right, bottom), (left, bottom)]
                    .map(|at| turned(at, center, element.angle));

                corners.iter().fold(
                    (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                    |(l, t, r, b), (x, y)| (l.min(*x), t.min(*y), r.max(*x), b.max(*y)),
                )
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    pub fn move_by(&mut self, ids: &[String], dx: f64, dy: f64) {
        for element in &mut self.elements {
            let with = |id: &String| ids.contains(id);

            if with(&element.id) || element.container_id.as_ref().is_some_and(with) {
                element.move_by(dx, dy);
            }
        }

        self.tie();
    }

    /// Stretch these elements from one box into another.
    pub fn resize(&mut self, ids: &[String], from: (f64, f64, f64, f64), to: (f64, f64, f64, f64)) {
        let sx = (to.2 - to.0) / (from.2 - from.0).max(1e-6);
        let sy = (to.3 - to.1) / (from.3 - from.1).max(1e-6);
        let place = |(x, y): At| (to.0 + (x - from.0) * sx, to.1 + (y - from.1) * sy);

        for element in &mut self.elements {
            if !ids.contains(&element.id) {
                continue;
            }

            if element.is_line() {
                let path: Vec<At> = element.path().into_iter().map(place).collect();

                element.set_path(&path);
                continue;
            }

            (element.x, element.y) = place((element.x, element.y));
            element.width *= sx;
            element.height *= sy;

            if element.kind == "text" {
                element.font_size = (element.font_size * sy.abs()).clamp(6., 400.);
            }
        }

        self.tie();
    }

    /// Bring labels to the middle of their shapes and arrows to the edges of theirs.
    pub fn tie(&mut self) {
        let shapes: Vec<Element> = self
            .elements
            .iter()
            .filter(|element| element.container_id.is_none())
            .cloned()
            .collect();
        let find = |id: &str| shapes.iter().find(|shape| shape.id == id);

        for element in &mut self.elements {
            if let Some(shape) = element.container_id.as_deref().and_then(find) {
                let (x, y) = shape.center();

                element.x = x - element.width / 2.;
                element.y = y - element.height / 2.;
                continue;
            }

            let bound = |binding: &Option<Binding>| {
                binding
                    .as_ref()
                    .and_then(|binding| find(&binding.element_id))
                    .filter(|shape| !shape.is_line())
            };
            let (start, end) = (bound(&element.start_binding), bound(&element.end_binding));

            if start.is_none() && end.is_none() {
                continue;
            }

            let mut path = element.path();
            let count = path.len();

            if count < 2 {
                continue;
            }

            // With only two points each end looks at the middle of the other shape.
            let first = end.filter(|_| count == 2).map_or(path[1], Element::center);
            let last = start
                .filter(|_| count == 2)
                .map_or(path[count - 2], Element::center);

            if let Some(shape) = start {
                path[0] = shape.edge(first);
            }

            if let Some(shape) = end {
                path[count - 1] = shape.edge(last);
            }

            element.set_path(&path);
        }
    }

    pub fn remove(&mut self, ids: &[String]) {
        self.elements.retain(|element| {
            !ids.contains(&element.id)
                && !element
                    .container_id
                    .as_ref()
                    .is_some_and(|id| ids.contains(id))
        });

        for element in &mut self.elements {
            for binding in [&mut element.start_binding, &mut element.end_binding] {
                if binding
                    .as_ref()
                    .is_some_and(|binding| ids.contains(&binding.element_id))
                {
                    *binding = None;
                }
            }
        }
    }

    /// These elements with their labels, to paste somewhere.
    pub fn copy(&self, ids: &[String]) -> Vec<Element> {
        self.elements
            .iter()
            .filter(|element| {
                ids.contains(&element.id)
                    || element
                        .container_id
                        .as_ref()
                        .is_some_and(|id| ids.contains(id))
            })
            .cloned()
            .collect()
    }

    /// Put copies on the board, `by` further right and down; returns the new ones that are not
    /// labels.
    pub fn paste(&mut self, elements: &[Element], by: f64) -> Vec<String> {
        let first = self.elements.len();
        let names: Vec<(String, String)> = elements
            .iter()
            .map(|element| {
                let mut copy = element.clone();

                copy.move_by(by, by);
                (element.id.clone(), self.add(copy))
            })
            .collect();
        let renamed = |old: &str| {
            names
                .iter()
                .find(|(from, _)| from == old)
                .map(|(_, to)| to.clone())
        };

        for element in &mut self.elements[first..] {
            element.container_id = element.container_id.as_deref().and_then(renamed);

            // Tied only to what came along.
            for binding in [&mut element.start_binding, &mut element.end_binding] {
                *binding = binding.take().and_then(|binding| {
                    renamed(&binding.element_id).map(|element_id| Binding {
                        element_id,
                        ..binding
                    })
                });
            }
        }

        self.elements[first..]
            .iter()
            .filter(|element| element.container_id.is_none())
            .map(|element| element.id.clone())
            .collect()
    }

    /// Draw these above everything else, or (`back`) under it.
    pub fn stack(&mut self, ids: &[String], back: bool) {
        let mine = |element: &Element| {
            ids.contains(&element.id)
                || element
                    .container_id
                    .as_ref()
                    .is_some_and(|id| ids.contains(id))
        };

        self.elements.sort_by_key(|element| mine(element) != back);
    }

    /// The whole board as a picture. `ink` is what black is drawn with, `paper` the ground.
    pub fn to_svg(&self, ink: u32, paper: u32) -> Option<String> {
        const MARGIN: f64 = 24.;

        let (left, top, right, bottom) = self.around(&[])?;
        let (width, height) = (right - left + 2. * MARGIN, bottom - top + 2. * MARGIN);
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.1}\" height=\"{height:.1}\" \
             viewBox=\"{:.1} {:.1} {width:.1} {height:.1}\">\
             <rect x=\"{0:.1}\" y=\"{1:.1}\" width=\"100%\" height=\"100%\" fill=\"#{paper:06x}\"/>",
            left - MARGIN,
            top - MARGIN,
        );
        let path = |chain: &[At]| {
            let mut out = String::new();

            for (at, (x, y)) in chain.iter().enumerate() {
                let _ = write!(out, "{}{x:.1} {y:.1}", if at == 0 { 'M' } else { 'L' });
            }

            // A dot.
            if chain.len() == 1 {
                out.push_str("h0.1");
            }

            out
        };

        for element in &self.elements {
            let opacity = element.opacity.clamp(0., 100.) / 100.;

            if let Some((ground, color)) = element.ground() {
                let _ = write!(
                    svg,
                    "<path d=\"{}Z\" fill=\"#{color:06x}\" fill-opacity=\"{opacity}\"/>",
                    path(&ground)
                );
            }

            let Some(color) = self.ink_of(element, ink) else {
                continue;
            };

            for chain in element.strokes() {
                let _ = write!(
                    svg,
                    "<path d=\"{}\" fill=\"none\" stroke=\"#{color:06x}\" stroke-width=\"{}\" \
                     stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-opacity=\"{opacity}\"",
                    path(&chain),
                    element.stroke_width,
                );

                if let Some((on, off)) = element.dash() {
                    let _ = write!(svg, " stroke-dasharray=\"{on} {off}\"");
                }

                svg.push_str("/>");
            }

            for (line, text) in element.text.lines().enumerate() {
                let middle = element.container_id.is_some();
                let x = if middle {
                    element.center().0
                } else {
                    element.x
                };
                let y = element.y + element.font_size * (1. + LINE * line as f64);
                let words = text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");

                let _ = write!(
                    svg,
                    "<text x=\"{x:.1}\" y=\"{y:.1}\" font-family=\"sans-serif\" font-size=\"{}\" \
                     fill=\"#{color:06x}\" fill-opacity=\"{opacity}\"{}>{words}</text>",
                    element.font_size,
                    if middle {
                        " text-anchor=\"middle\""
                    } else {
                        ""
                    },
                );
            }
        }

        svg.push_str("</svg>");
        Some(svg)
    }
}

/// How far apart the lines of a text are, in font sizes.
pub const LINE: f64 = 1.25;

/// The color to draw with: Excalidraw's black is the theme's ink.
pub fn shown(text: &str, ink: u32) -> Option<u32> {
    match text {
        "#1e1e1e" | "#000000" | "#000" | "black" => Some(ink),
        _ => color(text),
    }
}

impl Element {
    /// The lengths of a dash and the space after it.
    pub fn dash(&self) -> Option<(f64, f64)> {
        match self.stroke_style.as_str() {
            "dashed" => Some((8. + self.stroke_width, 6. + self.stroke_width)),
            "dotted" => Some((0.5 + self.stroke_width / 2., 5. + self.stroke_width)),
            _ => None,
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(kind: &str, x: f64, y: f64) -> Element {
        Element {
            kind: kind.to_owned(),
            x,
            y,
            width: 100.,
            height: 60.,
            ..Element::default()
        }
    }

    fn arrow(from: &str, to: &str) -> Element {
        let tied = |id: &str| {
            Some(Binding {
                element_id: id.to_owned(),
                ..Binding::default()
            })
        };
        let mut arrow = shape("arrow", 0., 0.);

        arrow.set_path(&[(0., 0.), (1., 1.)]);
        arrow.start_binding = tied(from);
        arrow.end_binding = tied(to);
        arrow.end_arrowhead = Some("arrow".to_owned());
        arrow
    }

    #[test]
    fn arrows_follow_the_shapes_they_join() {
        let mut board = Board::default();
        let a = board.add(shape("rectangle", 0., 0.));
        let b = board.add(shape("ellipse", 300., 0.));
        let line = board.add(arrow(&a, &b));

        board.tie();
        assert_eq!(board.get(&line).unwrap().path(), [(106., 30.), (294., 30.)]);
        board.move_by(std::slice::from_ref(&b), 0., 200.);
        assert!(board.get(&line).unwrap().path()[1].1 > 150.);
        board.remove(std::slice::from_ref(&a));
        assert!(board.get(&line).unwrap().start_binding.is_none());
        assert_eq!(board.elements.len(), 2);
    }

    #[test]
    fn a_label_belongs_to_its_shape() {
        let mut board = Board::default();
        let a = board.add(shape("diamond", 0., 0.));
        let label = board.add(Element {
            container_id: Some(a.clone()),
            text: "Tea?".to_owned(),
            font_size: 16.,
            width: 40.,
            height: 20.,
            ..shape("text", 0., 0.)
        });

        board.tie();
        assert_eq!(board.get(&label).unwrap().center(), (50., 30.));
        assert_eq!(board.hit((50., 30.), 4.), Some(a.as_str()));
        assert_eq!(board.hit((2., 2.), 1.), None, "beside the diamond");

        let new = board.paste(&board.copy(std::slice::from_ref(&a)), 10.);

        assert_eq!(new.len(), 1);
        assert_eq!(board.label(&new[0]).unwrap().text, "Tea?");
        board.remove(&[a]);
        assert_eq!(board.elements.len(), 2);
    }

    #[test]
    fn an_empty_shape_is_picked_by_its_edge() {
        let mut board = Board::default();
        let a = board.add(shape("rectangle", 0., 0.));

        assert_eq!(board.hit((50., 30.), 4.), None);
        assert_eq!(board.hit((50., 1.), 4.), Some(a.as_str()));
        board.get_mut(&a).unwrap().background_color = STICKY.to_owned();
        assert_eq!(board.hit((50., 30.), 4.), Some(a.as_str()));
        assert_eq!(board.within((-1., -1.), (101., 61.)), [a.as_str()]);
        assert!(board.within((-1., -1.), (99., 61.)).is_empty());
        board.resize(
            std::slice::from_ref(&a),
            (0., 0., 100., 60.),
            (0., 0., 200., 30.),
        );
        assert_eq!(board.get(&a).unwrap().bounds(), (0., 0., 200., 30.));
    }

    #[test]
    fn what_excalidraw_wrote_is_kept() {
        let text = r##"{"type":"excalidraw","version":2,"appState":{"gridSize":20},"files":{},
            "elements":[{"id":"q","type":"image","x":1,"y":2,"width":3,"height":4,"fileId":"f1",
            "boundElements":null,"roundness":null,"startBinding":null,"index":"a0"},
            {"id":"gone","type":"line","isDeleted":true},
            {"id":"r","type":"arrow","points":[[0,0],[5,5]],
             "endBinding":{"elementId":"q","focus":0.1,"gap":4}}]}"##;
        let board = Board::parse(text).unwrap();
        let again: Value = serde_json::from_str(&board.to_text()).unwrap();

        assert_eq!(board.elements.len(), 2);
        assert_eq!(again["appState"]["gridSize"], 20);
        assert_eq!(again["elements"][0]["fileId"], "f1");
        assert_eq!(again["elements"][1]["endBinding"]["focus"], 0.1);
        assert_eq!(
            Board::parse(&board.to_text()).unwrap().elements,
            board.elements
        );
        assert!(Board::parse("hello").is_err());
        assert!(Board::parse("{}").is_err());
        assert_eq!(Board::default().to_text(), "");
    }

    #[test]
    fn words_on_a_colored_shape_can_be_read_in_both_themes() {
        let mut board = Board::default();
        let mut label = |ground: &str, stroke: &str| {
            let id = board.add(Element {
                background_color: ground.to_owned(),
                ..shape("rectangle", 0., 0.)
            });

            board.add(Element {
                text: "a".to_owned(),
                stroke_color: stroke.to_owned(),
                container_id: Some(id),
                ..shape("text", 0., 0.)
            })
        };
        let labels = [
            label("#ffc9c9", "#1e1e1e"),
            label("#1864ab", "#1e1e1e"),
            label("transparent", "#1e1e1e"),
            label("#ffc9c9", "#e03131"),
        ];
        let inks = labels.map(|id| board.ink_of(board.get(&id).unwrap(), 0xffffff));

        assert_eq!(
            inks,
            [
                Some(0x1e1e1e),
                Some(0xf4f6fb),
                Some(0xffffff),
                Some(0xe03131)
            ]
        );
    }

    #[test]
    fn a_board_becomes_a_picture() {
        let mut board = Board::default();

        assert_eq!(board.to_svg(0, 0xffffff), None);
        board.add(Element {
            roughness: 1.,
            stroke_style: "dashed".to_owned(),
            background_color: STICKY.to_owned(),
            ..shape("rectangle", 0., 0.)
        });
        board.add(Element {
            text: "a < b".to_owned(),
            font_size: 20.,
            ..shape("text", 0., 0.)
        });

        let svg = board.to_svg(0x112233, 0xffffff).unwrap();

        assert!(svg.contains("a &lt; b") && svg.contains("#112233") && svg.contains("dasharray"));
        assert_eq!(color("#abc"), Some(0xaabbcc));
        assert_eq!(color("transparent"), None);
    }
}

// endregion: --- Tests
