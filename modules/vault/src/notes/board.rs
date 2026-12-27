//! A whiteboard. It is kept as Excalidraw's own format, so a board can be opened there and one
//! from there here; what this does not know is kept as it is.

use super::arrange::{Area, DAY, Face, PAD, Side};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fmt::Write as _, sync::Arc};

pub type At = (f64, f64);

/// The ground sticky notes have.
pub const STICKY: &str = "#ffec99";
const NONE: &str = "transparent";
/// Between a shape and the arrow that points at it.
const GAP: f64 = 6.;

/// What a board is drawn with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tint {
    /// Excalidraw's black.
    pub ink: u32,
    /// On a dark ground: the other colors are turned over, as Excalidraw does.
    pub dark: bool,
}

/// `color` as it is on a dark ground, when it is one: light where it was dark, the same hue.
pub fn themed(color: u32, dark: bool) -> u32 {
    if !dark {
        return color;
    }

    let part = |shift: u32| 237. - 0.86 * f64::from((color >> shift) & 0xff);
    let (r, g, b) = (part(16), part(8), part(0));
    let whole = |value: f64| value.round().clamp(0., 255.) as u32;

    whole(-0.574 * r + 1.43 * g + 0.144 * b) << 16
        | whole(0.426 * r + 0.43 * g + 0.144 * b) << 8
        | whole(0.426 * r + 1.43 * g - 0.856 * b)
}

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

/// A point after turning it around another.
pub fn turned((x, y): At, (cx, cy): At, angle: f64) -> At {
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
    pub(super) fn outline(&self) -> Vec<At> {
        let (left, top, right, bottom) = self.bounds();
        let (cx, cy) = self.center();
        let (w, h) = (right - left, bottom - top);

        match self.kind.as_str() {
            "ellipse" => (0..96)
                .map(|step| {
                    let angle = f64::from(step) / 96. * std::f64::consts::TAU;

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
    pub fn ground(&self, dark: bool) -> Option<(Vec<At>, u32)> {
        let color = color(&self.background_color)?;

        Some((self.rim()?, themed(color, dark)))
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

            chains.insert(0, self.curve());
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
        let near = near + self.broad() / 2.;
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

        if self.is_ring() && color(&self.background_color).is_some() {
            let curve = self.curve();

            return on(&curve) || is_inside(at, &curve);
        }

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
    pub(super) fn edge(&self, toward: At) -> At {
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

    pub(super) fn move_by(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }
}

pub fn is_inside(at: At, outline: &[At]) -> bool {
    outline.windows(2).fold(false, |inside, pair| {
        let (a, b) = (pair[0], pair[1]);
        let crosses =
            (a.1 > at.1) != (b.1 > at.1) && at.0 < (b.0 - a.0) * (at.1 - a.1) / (b.1 - a.1) + a.0;

        inside != crosses
    })
}

/// A curve through the points. A closed one has no corner where it ends.
pub(super) fn smooth(path: &[At], closed: bool) -> Vec<At> {
    let last = path.len() as isize - 1;
    let point = |at: isize| {
        let at = if closed {
            at.rem_euclid(last.max(1))
        } else {
            at.clamp(0, last)
        };

        path[at as usize]
    };
    let far = |a: At, b: At| (b.0 - a.0).hypot(b.1 - a.1);
    let mut out = Vec::with_capacity(path.len() * 8);

    for at in 0..path.len() as isize - 1 {
        let (a, b, c, d) = (point(at - 1), point(at), point(at + 1), point(at + 2));
        let length = far(b, c);
        // The way at a point is that from the one before to the one after. It is never longer
        // than the step: beside a long step, a short one would swing back over itself.
        let way = |from: At, to: At| {
            let part = (length / far(from, to).max(f64::EPSILON)).min(0.5);

            ((to.0 - from.0) * part, (to.1 - from.1) * part)
        };
        let (out_of, into) = (way(a, c), way(b, d));

        for step in 0..8 {
            let t = f64::from(step) / 8.;
            let mix = |b: f64, c: f64, out_of: f64, into: f64| {
                b + out_of * t
                    + (3. * (c - b) - 2. * out_of - into) * t * t
                    + (2. * (b - c) + out_of + into) * t * t * t
            };

            out.push((
                mix(b.0, c.0, out_of.0, into.0),
                mix(b.1, c.1, out_of.1, into.1),
            ));
        }
    }

    out.extend(path.last().copied());
    out
}

/// Whether the way from `a` over `b` to `c` has a corner, not a bend.
fn is_sharp(a: At, b: At, c: At) -> bool {
    let turn = (c.1 - b.1).atan2(c.0 - b.0) - (b.1 - a.1).atan2(b.0 - a.0);
    let turn = turn.sin().atan2(turn.cos()).abs();

    turn > 0.6
}

/// The parts of `path` that are not in `area`.
fn cut(path: &[At], (left, top, right, bottom): Area) -> Vec<Vec<At>> {
    let mut parts = Vec::new();
    let mut part: Vec<At> = path.first().copied().into_iter().collect();

    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        // Where the line goes in and where out, from 0 to 1.
        let (mut enter, mut leave) = (0_f64, 1_f64);
        let mut meets = true;

        for (step, room) in [
            (-dx, a.0 - left),
            (dx, right - a.0),
            (-dy, a.1 - top),
            (dy, bottom - a.1),
        ] {
            if step == 0. {
                meets &= room > 0.;
            } else if step < 0. {
                enter = enter.max(room / step);
            } else {
                leave = leave.min(room / step);
            }
        }

        if meets && enter < leave {
            let at = |t: f64| (a.0 + dx * t, a.1 + dy * t);

            if enter > 0. {
                part.push(at(enter));
                parts.push(std::mem::take(&mut part));
            } else {
                part.clear();
            }

            if leave < 1. {
                part = vec![at(leave), b];
            }
        } else {
            part.push(b);
        }
    }

    parts.push(part);
    parts.retain(|part| part.len() > 1);
    parts
}

/// `path` as a hand would draw it.
pub(super) fn shaken(path: &[At], roughness: f64, seed: f64) -> Vec<At> {
    let mut state = (seed.abs() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut wobble = |size: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 11) as f64 / (1_u64 << 53) as f64 - 0.5) * size
    };
    // From one sharp corner to the next: those stay sharp.
    let mut parts: Vec<Vec<At>> = Vec::new();
    let mut out = Vec::with_capacity(path.len() * 2);
    // How far the hand is from the line now. On short steps, as around a corner, it drifts
    // slowly: else a curve would have teeth.
    let mut off = (0., 0.);

    for (index, pair) in path.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let size = roughness * (length / 60.).clamp(0.3, 1.8);

        if index == 0 {
            off = (wobble(size), wobble(size));
            out.push((a.0 + off.0, a.1 + off.1));
        }

        if length > 30. {
            out.push((
                f64::midpoint(a.0, b.0) + wobble(size * 1.6),
                f64::midpoint(a.1, b.1) + wobble(size * 1.6),
            ));
        }

        off = if length > 24. {
            (wobble(size), wobble(size))
        } else {
            let slow = length / 24. * size;

            (off.0 * 0.95 + wobble(slow), off.1 * 0.95 + wobble(slow))
        };

        let at = (b.0 + off.0, b.1 + off.1);

        out.push(at);

        if path.get(index + 2).is_some_and(|c| is_sharp(a, b, *c)) {
            parts.push(std::mem::replace(&mut out, vec![at]));
        }
    }

    parts.push(out);

    if path.len() < 2 {
        return path.to_vec();
    }

    parts.iter().flat_map(|part| smooth(part, false)).collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    pub elements: Vec<Element>,
    /// The pictures on it, by the name elements call them.
    pub files: Arc<BTreeMap<String, Value>>,
    /// Everything else in the file.
    rest: Map<String, Value>,
}

impl Board {
    /// One with only these on it.
    pub fn of(elements: Vec<Element>) -> Self {
        Self {
            elements,
            ..Self::default()
        }
    }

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

        let files = match rest.remove("files") {
            Some(Value::Object(files)) => files.into_iter().collect(),
            _ => BTreeMap::new(),
        };

        Ok(Self {
            elements,
            files: Arc::new(files),
            rest,
        })
    }

    pub fn to_text(&self) -> String {
        // One with only a ground of its own is kept too.
        if self.elements.is_empty() && self.paper().is_none() {
            return String::new();
        }

        serde_json::to_string_pretty(&self.to_file(|_| None)).unwrap_or_default()
    }

    /// The file. `load` gives a picture kept beside the notes as a `data:` address, so that it
    /// is in the file itself.
    pub(super) fn to_file(&self, load: impl Fn(&str) -> Option<String>) -> Map<String, Value> {
        let mut file = self.rest.clone();
        let used = |id: &String| {
            self.elements
                .iter()
                .any(|element| element.word("fileId") == Some(id))
        };
        let files: Map<String, Value> = self
            .files
            .iter()
            .filter(|(id, _)| used(id))
            .map(|(id, value)| {
                let mut value = value.clone();
                let data = value.get("path").and_then(Value::as_str).and_then(&load);

                if let (Some(data), Some(value)) = (data, value.as_object_mut()) {
                    value.remove("path");
                    value.insert("dataURL".to_owned(), data.into());
                }

                (id.clone(), value)
            })
            .collect();

        if !files.is_empty() {
            file.insert("files".to_owned(), Value::Object(files));
        }

        for (key, value) in [
            ("type", json!("excalidraw")),
            ("version", json!(2)),
            ("source", json!("https://github.com/4mritGiri/aujar")),
        ] {
            file.entry(key).or_insert(value);
        }

        file.insert("elements".to_owned(), json!(self.elements));
        file
    }

    /// The color of its ground, when it has one of its own.
    pub fn paper(&self) -> Option<&str> {
        self.rest
            .get("appState")?
            .get("viewBackgroundColor")?
            .as_str()
            .filter(|paper| color(paper).is_some_and(|paper| paper != 0xff_ffff))
    }

    pub fn set_paper(&mut self, paper: &str) {
        let state = self
            .rest
            .entry("appState")
            .or_insert_with(|| Value::Object(Map::new()));

        if let Some(state) = state.as_object_mut() {
            state.insert("viewBackgroundColor".to_owned(), paper.into());
        }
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

    /// The color to draw `element` with. Words in black on a shape in a color of its own have to
    /// be read on that, whatever the theme is.
    pub fn ink_of(&self, element: &Element, tint: Tint) -> Option<u32> {
        let own = shown(&element.stroke_color, tint)?;
        let ground = element
            .container_id
            .as_deref()
            .filter(|_| is_black(&element.stroke_color))
            .and_then(|id| self.get(id))
            .and_then(|shape| shape.ground(tint.dark));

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

    /// The lines to draw `element` with. The words on a line have a gap in it.
    pub fn strokes_of(&self, element: &Element) -> Vec<Vec<At>> {
        let strokes = element.strokes();
        let label = self
            .label(&element.id)
            .filter(|label| element.is_line() && !element.is_ring() && !label.text.is_empty());

        match label {
            Some(label) => {
                let (left, top, right, bottom) = label.bounds();
                let gap = (left - 4., top, right + 4., bottom);

                strokes.iter().flat_map(|path| cut(path, gap)).collect()
            }
            None => strokes,
        }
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

    /// The topmost element at a place that is not locked. A label is part of its shape.
    pub fn hit(&self, at: At, near: f64) -> Option<&str> {
        self.hits(at, near)
            .find(|id| self.get(id).is_some_and(|element| !element.is_locked()))
    }

    /// Every element at a place, the topmost first.
    pub fn hits(&self, at: At, near: f64) -> impl Iterator<Item = &str> {
        self.elements
            .iter()
            .rev()
            .filter(move |element| element.is_at(at, near, self.label(&element.id).is_some()))
            .map(|element| element.container_id.as_deref().unwrap_or(&element.id))
            .filter(|id| self.get(id).is_some())
    }

    /// What lies wholly in the box between two corners, or with `touched` also partly.
    pub fn within(&self, a: At, b: At, touched: bool) -> Vec<String> {
        let (left, right) = (a.0.min(b.0), a.0.max(b.0));
        let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));

        self.elements
            .iter()
            .filter(|element| element.container_id.is_none() && !element.is_locked())
            .filter(|element| {
                let (l, t, r, b) = element.bounds();
                // Only the edge of a frame picks it: things are drawn inside.
                let touches = touched
                    && element.kind != "frame"
                    && l <= right
                    && r >= left
                    && t <= bottom
                    && b >= top;

                touches || (l >= left && r <= right && t >= top && b <= bottom)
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
                element.put_in(shape);
                continue;
            }

            let bound = |binding: &Option<Binding>| {
                let binding = binding.as_ref()?;
                let shape = find(&binding.element_id).filter(|shape| !shape.is_line())?;

                Some((shape, shape.fixed(binding)))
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
            let middle =
                |(shape, fixed): (&Element, Option<At>)| fixed.unwrap_or_else(|| shape.center());
            let first = end.filter(|_| count == 2).map_or(path[1], middle);
            let last = start.filter(|_| count == 2).map_or(path[count - 2], middle);

            if let Some((shape, fixed)) = start {
                path[0] = fixed.unwrap_or_else(|| shape.edge(first));
            }

            if let Some((shape, fixed)) = end {
                path[count - 1] = fixed.unwrap_or_else(|| shape.edge(last));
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

        self.new_groups(first);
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

    /// The board, or some of it, as a picture; `None` when there is nothing.
    pub fn to_svg(&self, shot: &Shot<'_>) -> Option<String> {
        let (left, top, right, bottom) = self.around(shot.only)?;
        let margin = shot.margin;
        let (width, height) = (right - left + 2. * margin, bottom - top + 2. * margin);
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.1}\" height=\"{height:.1}\" \
             viewBox=\"{:.1} {:.1} {width:.1} {height:.1}\">",
            left - margin,
            top - margin,
        );

        if let Some(paper) = shot.paper {
            let _ = write!(
                svg,
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"100%\" height=\"100%\" fill=\"#{paper:06x}\"/>",
                left - margin,
                top - margin,
            );
        }

        let shown = |element: &&Element| {
            let named = |id: &String| shot.only.contains(id);

            shot.only.is_empty()
                || named(&element.id)
                || element.container_id.as_ref().is_some_and(named)
        };

        for element in self.elements.iter().filter(shown) {
            self.element_svg(element, shot, &mut svg);
        }

        svg.push_str("</svg>");
        Some(svg)
    }

    fn element_svg(&self, element: &Element, shot: &Shot<'_>, svg: &mut String) {
        let opacity = element.opacity.clamp(0., 100.) / 100.;

        if let Some((ground, color)) = element.ground(shot.tint.dark) {
            let mut fill = format!("#{color:06x}");

            if let Some((to, angle)) = element.fades(shot.tint.dark) {
                let name = format!("fade-{}", plain(&element.id));

                fade_svg(&name, &ground, (color, to), angle, svg);
                fill = format!("url(#{name})");
            }

            let _ = write!(
                svg,
                "<path d=\"{}Z\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>",
                svg_path(&ground)
            );
        }

        let center = element.center();
        let turn = if element.angle == 0. {
            String::new()
        } else {
            format!(
                " transform=\"rotate({:.2} {:.1} {:.1})\"",
                element.angle.to_degrees(),
                center.0,
                center.1
            )
        };
        let picture = match element.kind.as_str() {
            "image" => element.word("fileId").and_then(|id| (shot.pictures)(id)),
            "embeddable" | "iframe" => (shot.pictures)(&format!("page:{}", element.id)),
            _ => None,
        };

        if let Some(data) = picture {
            element.picture_svg(&data, &turn, opacity, svg);
            return;
        }

        if let Some(link) = element
            .link()
            .filter(|_| matches!(element.kind.as_str(), "embeddable" | "iframe"))
        {
            element.page_svg(link, shot.tint, svg);
            return;
        }

        let Some(color) = self.ink_of(element, shot.tint) else {
            return;
        };

        if let Some(dabs) = element.dabs() {
            for dab in dabs {
                let alpha = opacity * dab.alpha;
                let _ = match dab.width {
                    Some(width) => write!(
                        svg,
                        "<path d=\"{}\" fill=\"none\" stroke=\"#{color:06x}\" stroke-width=\"{width:.2}\" \
                         stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-opacity=\"{alpha:.3}\"/>",
                        svg_path(&dab.path),
                    ),
                    None => write!(
                        svg,
                        "<path d=\"{}Z\" fill=\"#{color:06x}\" fill-opacity=\"{alpha:.3}\"/>",
                        svg_path(&dab.path),
                    ),
                };
            }

            return;
        }

        for chain in self.strokes_of(element) {
            let _ = write!(
                svg,
                "<path d=\"{}\" fill=\"none\" stroke=\"#{color:06x}\" stroke-width=\"{}\" \
                 stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-opacity=\"{opacity}\"",
                svg_path(&chain),
                element.stroke_width,
            );

            if let Some((on, off)) = element.dash() {
                let _ = write!(svg, " stroke-dasharray=\"{on} {off}\"");
            }

            svg.push_str("/>");
        }

        let face = shot.face(&element.face());
        let mut write_text = |text: &str, (x, y): At, size: f64, anchor: Side| {
            let _ = write!(
                svg,
                "<text x=\"{x:.1}\" y=\"{y:.1}\" font-family=\"{}\" font-size=\"{size}\" \
                 fill=\"#{color:06x}\" fill-opacity=\"{opacity}\" text-anchor=\"{}\"{turn}>{}</text>",
                plain(&face),
                match anchor {
                    Side::Start => "start",
                    Side::Middle => "middle",
                    Side::End => "end",
                },
                plain(text),
            );
        };

        if element.kind == "frame" {
            write_text(
                element.name(),
                (element.x, element.y - 6.),
                14.,
                Side::Start,
            );
        }

        if let Some(day) = element.made().map(|at| (shot.day)(at)) {
            let (_, _, right, bottom) = element.bounds();

            write_text(&day, (right - PAD, bottom - PAD), DAY, Side::End);
        }

        let side = element.text_side();
        let x = match side {
            Side::Start => element.x,
            Side::Middle => center.0,
            Side::End => element.x + element.width,
        };

        for (line, text) in element.text.lines().enumerate() {
            let y = element.y + element.font_size * (1. + LINE * line as f64);

            write_text(text, (x, y), element.font_size, side);
        }
    }
}

/// How a picture of a board is to be.
pub struct Shot<'a> {
    pub tint: Tint,
    /// The ground; none is see-through.
    pub paper: Option<u32>,
    /// Only these; none is all.
    pub only: &'a [String],
    pub margin: f64,
    /// The typefaces written by hand, plain, and for code.
    pub faces: [&'a str; 3],
    /// A picture on it as a `data:` address.
    pub pictures: &'a dyn Fn(&str) -> Option<String>,
    /// How a day is written, from seconds.
    pub day: &'a dyn Fn(u64) -> String,
}

impl Shot<'_> {
    fn face(&self, face: &Face) -> String {
        match face {
            Face::Hand => self.faces[0].to_owned(),
            Face::Normal => self.faces[1].to_owned(),
            Face::Code => self.faces[2].to_owned(),
            Face::Other(name) => name.clone(),
        }
    }
}

fn plain(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The colors a ground goes through, along `angle`, as far as the shape goes that way.
fn fade_svg(name: &str, ground: &[At], (from, to): (u32, u32), angle: f64, svg: &mut String) {
    let (left, top, right, bottom) = ground.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(l, t, r, b), (x, y)| (l.min(*x), t.min(*y), r.max(*x), b.max(*y)),
    );
    let (sin, cos) = angle.to_radians().sin_cos();
    let half = ((right - left) * sin.abs() + (bottom - top) * cos.abs()) / 2.;
    let (x, y) = (f64::midpoint(left, right), f64::midpoint(top, bottom));
    let _ = write!(
        svg,
        "<linearGradient id=\"{name}\" gradientUnits=\"userSpaceOnUse\" x1=\"{:.1}\" y1=\"{:.1}\" \
         x2=\"{:.1}\" y2=\"{:.1}\"><stop offset=\"0\" stop-color=\"#{from:06x}\"/>\
         <stop offset=\"1\" stop-color=\"#{to:06x}\"/></linearGradient>",
        x - sin * half,
        y + cos * half,
        x + sin * half,
        y - cos * half,
    );
}

impl Element {
    /// A page nobody has seen yet: its address in a box.
    fn page_svg(&self, link: &str, tint: Tint, svg: &mut String) {
        let (left, top, right, bottom) = self.bounds();
        let (x, y) = self.center();
        let _ = write!(
            svg,
            "<rect x=\"{left:.1}\" y=\"{top:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"6\" fill=\"#888888\" \
             fill-opacity=\"0.13\" stroke=\"#888888\"/><text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"16\" \
             fill=\"#{:06x}\" text-anchor=\"middle\">{}</text>",
            right - left,
            bottom - top,
            tint.ink,
            plain(link),
        );
    }
}

fn svg_path(chain: &[At]) -> String {
    let mut out = String::new();

    for (at, (x, y)) in chain.iter().enumerate() {
        let _ = write!(out, "{}{x:.1} {y:.1}", if at == 0 { 'M' } else { 'L' });
    }

    // A dot.
    if chain.len() == 1 {
        out.push_str("h0.1");
    }

    out
}

/// How far apart the lines of a text are, in font sizes.
pub const LINE: f64 = 1.25;

fn is_black(text: &str) -> bool {
    matches!(text, "#1e1e1e" | "#000000" | "#000" | "black")
}

/// The color to draw with: Excalidraw's black is the theme's ink.
pub fn shown(text: &str, tint: Tint) -> Option<u32> {
    if is_black(text) {
        Some(tint.ink)
    } else {
        color(text).map(|color| themed(color, tint.dark))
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
        assert_eq!(board.within((-1., -1.), (101., 61.), false), [a.as_str()]);
        assert!(board.within((-1., -1.), (99., 61.), false).is_empty());
        assert_eq!(board.within((-1., -1.), (99., 61.), true), [a.as_str()]);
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
        let inks = labels.map(|id| {
            let tint = Tint {
                ink: 0xffffff,
                dark: false,
            };

            board.ink_of(board.get(&id).unwrap(), tint)
        });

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

        let shot = Shot {
            tint: Tint {
                ink: 0x11_22_33,
                dark: false,
            },
            paper: Some(0xff_ffff),
            only: &[],
            margin: 24.,
            faces: ["Kalam", "Inter", "monospace"],
            pictures: &|_| None,
            day: &|_| String::new(),
        };

        assert_eq!(board.to_svg(&shot), None);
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

        let svg = board.to_svg(&shot).unwrap();

        assert!(svg.contains("a &lt; b") && svg.contains("#112233") && svg.contains("dasharray"));
        assert_eq!(color("#abc"), Some(0xaabbcc));
        assert_eq!(color("transparent"), None);
    }

    #[test]
    fn a_line_has_a_gap_for_its_words() {
        let area = (40., -10., 60., 10.);

        assert_eq!(
            cut(&[(0., 0.), (100., 0.)], area),
            [vec![(0., 0.), (40., 0.)], vec![(60., 0.), (100., 0.)]]
        );
        // Beside it nothing is cut, and all in it is gone.
        assert_eq!(cut(&[(0., 50.), (100., 50.)], area).len(), 1);
        assert!(cut(&[(45., 0.), (55., 0.)], area).is_empty());
        // Over more than one step.
        assert_eq!(
            cut(&[(0., 0.), (50., 0.), (100., 0.)], area),
            [vec![(0., 0.), (40., 0.)], vec![(60., 0.), (100., 0.)]]
        );
    }

    #[test]
    fn sharp_corners_stay_sharp() {
        let square = [(0., 0.), (200., 0.), (200., 100.), (0., 100.), (0., 0.)];

        // Nothing goes further out than the hand shakes.
        assert!(
            shaken(&square, 1., 5.)
                .iter()
                .all(|(x, y)| (-3.0..=203.).contains(x) && (-3.0..=103.).contains(y))
        );
        assert!(is_sharp((0., 0.), (10., 0.), (10., 10.)));
        assert!(!is_sharp((0., 0.), (10., 0.), (20., 2.)));
    }
}

// endregion: --- Tests
