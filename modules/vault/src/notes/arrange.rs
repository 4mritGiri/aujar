//! What can be done with things on a board once they are drawn: in groups and frames, aligned,
//! turned, joined, and how words stand in them. What Excalidraw has a field for is kept in that.

use super::board::{At, Binding, Board, Element, STICKY, is_inside, turned};
use serde_json::{Value, json};

/// Between the edge of a shape and its words.
pub const PAD: f64 = 8.;
/// The size of the day on a sticky note.
pub const DAY: f64 = 11.;
/// Between a shape and one made beside it, joined by an arrow.
const APART: f64 = 100.;
/// Around the words or things that get something around them.
const AROUND: f64 = 16.;

/// Left, top, right, bottom.
pub type Area = (f64, f64, f64, f64);

/// The typeface of words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Face {
    /// As written by hand.
    Hand,
    #[default]
    Normal,
    Code,
    /// One of the computer's, by its name.
    Other(String),
}

/// Where words stand, across or down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Start,
    Middle,
    End,
}

/// What things are brought in line by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

/// How far to go so that something is in line with the others, and the lines that show it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snap {
    pub by: At,
    pub lines: Vec<(At, At)>,
}

impl Element {
    pub(super) fn word(&self, key: &str) -> Option<&str> {
        self.rest.get(key)?.as_str()
    }

    /// Something only Aujar knows of it. Excalidraw keeps `customData` as it is.
    pub(super) fn own(&self, key: &str) -> Option<&Value> {
        self.rest.get("customData")?.get("aujar")?.get(key)
    }

    pub(super) fn set_own(&mut self, key: &str, value: Value) {
        let data = self.rest.entry("customData").or_insert(Value::Null);

        if !data.is_object() {
            *data = json!({});
        }

        data["aujar"][key] = value;
    }

    pub fn is_locked(&self) -> bool {
        self.rest.get("locked").and_then(Value::as_bool) == Some(true)
    }

    /// The groups it is in, the innermost first.
    pub fn groups(&self) -> Vec<&str> {
        self.rest
            .get("groupIds")
            .and_then(Value::as_array)
            .map(|groups| groups.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }

    fn set_groups(&mut self, groups: Vec<String>) {
        self.rest.insert("groupIds".to_owned(), json!(groups));
    }

    pub fn face(&self) -> Face {
        if let Some(name) = self.own("font").and_then(Value::as_str) {
            return Face::Other(name.to_owned());
        }

        match self.rest.get("fontFamily").and_then(Value::as_u64) {
            Some(1 | 5) => Face::Hand,
            Some(3 | 8) => Face::Code,
            _ => Face::Normal,
        }
    }

    pub fn set_face(&mut self, face: &Face) {
        // Excalifont, Nunito and Comic Shanns there.
        let (number, name) = match face {
            Face::Hand => (5, None),
            Face::Normal => (6, None),
            Face::Code => (8, None),
            Face::Other(name) => (6, Some(name)),
        };

        self.rest.insert("fontFamily".to_owned(), json!(number));

        match name {
            Some(name) => self.set_own("font", json!(name)),
            None if self.own("font").is_some() => self.set_own("font", Value::Null),
            None => {}
        }
    }

    /// Where its words stand across. In a shape they are in the middle, unless told otherwise.
    pub fn text_side(&self) -> Side {
        match self.word("textAlign") {
            Some("left") => Side::Start,
            Some("center") => Side::Middle,
            Some("right") => Side::End,
            _ if self.container_id.is_some() => Side::Middle,
            _ => Side::Start,
        }
    }

    pub fn set_text_side(&mut self, side: Side) {
        let word = match side {
            Side::Start => "left",
            Side::Middle => "center",
            Side::End => "right",
        };

        self.rest.insert("textAlign".to_owned(), word.into());
    }

    /// Where its words stand down a shape.
    pub fn text_level(&self) -> Side {
        match self.word("verticalAlign") {
            Some("top") => Side::Start,
            Some("bottom") => Side::End,
            _ => Side::Middle,
        }
    }

    pub fn set_text_level(&mut self, level: Side) {
        let word = match level {
            Side::Start => "top",
            Side::Middle => "middle",
            Side::End => "bottom",
        };

        self.rest.insert("verticalAlign".to_owned(), word.into());
    }

    /// The address it leads to.
    pub fn link(&self) -> Option<&str> {
        self.word("link").filter(|link| !link.is_empty())
    }

    pub fn set_link(&mut self, link: Option<&str>) {
        self.rest.insert("link".to_owned(), json!(link));
    }

    /// What a frame is called.
    pub fn name(&self) -> &str {
        self.word("name").unwrap_or("Frame")
    }

    pub fn set_name(&mut self, name: &str) {
        self.rest.insert("name".to_owned(), name.into());
    }

    pub fn file(&self) -> Option<&str> {
        self.word("fileId").filter(|_| self.kind == "image")
    }

    /// Make it a sticky note, written now (in seconds).
    pub fn make_sticky(&mut self, now: u64) {
        self.kind = "rectangle".to_owned();
        self.background_color = STICKY.to_owned();
        self.stroke_color = "transparent".to_owned();
        self.set_own("made", json!(now));
    }

    /// When a sticky note was made; `None` for other things.
    pub fn made(&self) -> Option<u64> {
        self.own("made")?.as_u64()
    }

    /// The part of a picture that is shown: left, top, right and bottom from 0 to 1.
    pub fn crop(&self) -> Area {
        let crop = self.rest.get("crop");
        let number = |key: &str| crop?.get(key)?.as_f64();
        let whole = (0., 0., 1., 1.);

        let (Some(x), Some(y), Some(w), Some(h), Some(all_w), Some(all_h)) = (
            number("x"),
            number("y"),
            number("width"),
            number("height"),
            number("naturalWidth"),
            number("naturalHeight"),
        ) else {
            return whole;
        };

        if w <= 0. || h <= 0. || all_w <= 0. || all_h <= 0. {
            return whole;
        }

        (x / all_w, y / all_h, (x + w) / all_w, (y + h) / all_h)
    }

    /// Show only a part of the picture. `size` is all of it, in dots.
    pub fn set_crop(&mut self, (l, t, r, b): Area, (wide, high): At) {
        self.rest.insert(
            "crop".to_owned(),
            json!({
                "x": l * wide, "y": t * high, "width": (r - l) * wide, "height": (b - t) * high,
                "naturalWidth": wide, "naturalHeight": high,
            }),
        );
    }

    /// Where all of a picture would be, with the part that is shown where it is.
    pub fn uncropped(&self) -> Area {
        let (left, top, right, bottom) = self.bounds();
        let (l, t, r, b) = self.crop();
        let wide = (right - left) / (r - l).max(1e-6);
        let high = (bottom - top) / (b - t).max(1e-6);

        (
            left - l * wide,
            top - t * high,
            left + (1. - l) * wide,
            top + (1. - t) * high,
        )
    }

    pub(super) fn picture_svg(&self, data: &str, turn: &str, opacity: f64, svg: &mut String) {
        use std::fmt::Write as _;

        let (left, top, right, bottom) = self.bounds();
        let (l, t, r, b) = self.uncropped();

        let _ = write!(
            svg,
            "<g{turn} opacity=\"{opacity}\"><svg x=\"{left:.1}\" y=\"{top:.1}\" width=\"{:.1}\" \
             height=\"{:.1}\"><image x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" \
             preserveAspectRatio=\"none\" href=\"{data}\"/></svg></g>",
            right - left,
            bottom - top,
            l - left,
            t - top,
            r - l,
            b - t,
        );
    }

    /// The room for words in a shape.
    pub fn inside(&self) -> Area {
        let (left, top, right, bottom) = self.bounds();
        // Inside of a diamond and an ellipse there is less.
        let part = match self.kind.as_str() {
            "diamond" => 0.25,
            "ellipse" => 0.146,
            _ => 0.,
        };
        let (dx, dy) = ((right - left) * part, (bottom - top) * part);

        (left + dx, top + dy, right - dx, bottom - dy)
    }

    /// Bring words to their place in a shape, or on a line.
    pub(super) fn put_in(&mut self, shape: &Element) {
        if shape.is_line() {
            let (x, y) = if shape.is_ring() {
                shape.center()
            } else {
                halfway(&shape.path())
            };

            self.x = x - self.width / 2.;
            self.y = y - self.height / 2.;
            return;
        }

        let (left, top, right, bottom) = shape.inside();
        let place = |side: Side, from: f64, to: f64, size: f64| match side {
            Side::Start => from + PAD,
            Side::Middle => f64::midpoint(from, to) - size / 2.,
            Side::End => to - PAD - size,
        };
        let x = place(self.text_side(), left, right, self.width);
        let y = place(self.text_level(), top, bottom, self.height);
        let (cx, cy) = turned(
            (x + self.width / 2., y + self.height / 2.),
            shape.center(),
            shape.angle,
        );

        self.x = cx - self.width / 2.;
        self.y = cy - self.height / 2.;
        self.angle = shape.angle;
    }

    /// The middles of its four sides, turned.
    pub fn midpoints(&self) -> [(At, At); 4] {
        [(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5)].map(|part| (part, self.at_part(part)))
    }

    fn at_part(&self, (x, y): At) -> At {
        let (left, top, right, bottom) = self.bounds();
        let at = (left + (right - left) * x, top + (bottom - top) * y);

        turned(at, self.center(), self.angle)
    }

    /// The very place on its edge that a line holds on to.
    pub(super) fn fixed(&self, binding: &Binding) -> Option<At> {
        let point = binding.rest.get("fixedPoint")?.as_array()?;
        let part = (point.first()?.as_f64()?, point.get(1)?.as_f64()?);
        // Excalidraw also writes places inside of the shape, for lines that only aim there.
        let edge = |part: f64| !(0.01..=0.99).contains(&part);

        (edge(part.0) || edge(part.1)).then(|| self.at_part(part))
    }

    /// Its corners, or the points of a line, turned.
    fn corners(&self) -> Vec<At> {
        let points = if self.is_line() {
            self.path()
        } else {
            let (left, top, right, bottom) = self.bounds();

            vec![(left, top), (right, top), (right, bottom), (left, bottom)]
        };

        points
            .into_iter()
            .map(|at| turned(at, self.center(), self.angle))
            .collect()
    }

    fn flip(&mut self, across: bool, (cx, cy): At) {
        let mirror = |(x, y): At| {
            if across {
                (2. * cx - x, y)
            } else {
                (x, 2. * cy - y)
            }
        };

        if self.is_line() {
            let path: Vec<At> = self.path().into_iter().map(mirror).collect();

            self.set_path(&path);
        } else {
            let (x, y) = mirror(self.center());

            (self.x, self.y) = (x - self.width / 2., y - self.height / 2.);
        }

        self.angle = -self.angle;
    }

    /// Look like `other`.
    fn dress(&mut self, other: &Element) {
        self.stroke_color.clone_from(&other.stroke_color);
        self.stroke_style.clone_from(&other.stroke_style);
        self.stroke_width = other.stroke_width;
        self.roughness = other.roughness;
        self.opacity = other.opacity;

        if self.is_shape() {
            self.background_color.clone_from(&other.background_color);
            self.fill_style.clone_from(&other.fill_style);
            self.roundness.clone_from(&other.roundness);
        } else if self.is_ring() {
            self.background_color.clone_from(&other.background_color);
        }

        self.design_like(other);
    }

    fn write_like(&mut self, other: &Element) {
        self.stroke_color.clone_from(&other.stroke_color);
        self.font_size = other.font_size;
        self.set_face(&other.face());
        self.set_text_side(other.text_side());
        self.set_text_level(other.text_level());
    }
}

/// The place in the middle of a path.
fn halfway(path: &[At]) -> At {
    let length = |pair: &[At]| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
    let mut left = path.windows(2).map(length).sum::<f64>() / 2.;

    for pair in path.windows(2) {
        let long = length(pair);

        if long >= left && long > 0. {
            let part = left / long;

            return (
                pair[0].0 + (pair[1].0 - pair[0].0) * part,
                pair[0].1 + (pair[1].1 - pair[0].1) * part,
            );
        }

        left -= long;
    }

    path.first().copied().unwrap_or_default()
}

fn size(area: Area) -> At {
    (area.2 - area.0, area.3 - area.1)
}

fn meet(a: Area, b: Area) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// Whether `element` or the shape it belongs to is one of `ids`.
fn is_of(element: &Element, ids: &[String]) -> bool {
    ids.contains(&element.id)
        || element
            .container_id
            .as_ref()
            .is_some_and(|id| ids.contains(id))
}

impl Board {
    fn change(&mut self, ids: &[String], change: impl Fn(&mut Element)) {
        for element in &mut self.elements {
            if is_of(element, ids) {
                change(element);
            }
        }
    }

    fn picked<'a>(&'a self, ids: &'a [String]) -> impl Iterator<Item = &'a Element> {
        self.elements
            .iter()
            .filter(|element| ids.contains(&element.id))
    }

    // ---- Groups ----------------------------------------------------------------------------

    /// `ids` and what is in their groups.
    pub fn with_groups(&self, ids: &[String]) -> Vec<String> {
        let groups: Vec<&str> = self
            .picked(ids)
            .filter_map(|element| element.groups().last().copied())
            .collect();

        self.elements
            .iter()
            .filter(|element| element.container_id.is_none())
            .filter(|element| {
                ids.contains(&element.id)
                    || element
                        .groups()
                        .last()
                        .is_some_and(|group| groups.contains(group))
            })
            .map(|element| element.id.clone())
            .collect()
    }

    fn new_group(&self) -> String {
        let highest = self
            .elements
            .iter()
            .flat_map(Element::groups)
            .filter_map(|group| group.strip_prefix("group-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);

        format!("group-{}", highest + 1)
    }

    pub fn group(&mut self, ids: &[String]) {
        let name = self.new_group();

        self.change(ids, |element| {
            let mut groups: Vec<String> = element.groups().into_iter().map(str::to_owned).collect();

            groups.push(name.clone());
            element.set_groups(groups);
        });
    }

    /// Take the outermost groups apart.
    pub fn ungroup(&mut self, ids: &[String]) {
        self.change(ids, |element| {
            let mut groups: Vec<String> = element.groups().into_iter().map(str::to_owned).collect();

            if groups.pop().is_some() {
                element.set_groups(groups);
            }
        });
    }

    /// Whether these are several things in no group, or some in more than one.
    pub fn can_group(&self, ids: &[String]) -> bool {
        self.units(ids).len() > 1
    }

    pub fn has_group(&self, ids: &[String]) -> bool {
        self.picked(ids).any(|element| !element.groups().is_empty())
    }

    /// Those of a copy are others than those it is of.
    pub(super) fn new_groups(&mut self, first: usize) {
        let mut names: Vec<(String, String)> = Vec::new();

        for at in first..self.elements.len() {
            let groups: Vec<String> = self.elements[at]
                .groups()
                .into_iter()
                .map(str::to_owned)
                .collect();

            if groups.is_empty() {
                continue;
            }

            let renamed = groups
                .into_iter()
                .map(|group| {
                    if let Some((_, new)) = names.iter().find(|(old, _)| *old == group) {
                        return new.clone();
                    }

                    let next = self.new_group();
                    let number = next
                        .strip_prefix("group-")
                        .and_then(|number| number.parse::<usize>().ok())
                        .unwrap_or(1);
                    let new = format!("group-{}", number + names.len());

                    names.push((group, new.clone()));
                    new
                })
                .collect();

            self.elements[at].set_groups(renamed);
        }
    }

    /// Each group as one thing.
    fn units(&self, ids: &[String]) -> Vec<Vec<String>> {
        let mut units: Vec<(Option<&str>, Vec<String>)> = Vec::new();

        for element in self.picked(ids) {
            let group = element.groups().last().copied();
            let known = units
                .iter_mut()
                .find(|(name, _)| name.is_some() && *name == group);

            match known {
                Some((_, unit)) => unit.push(element.id.clone()),
                None => units.push((group, vec![element.id.clone()])),
            }
        }

        units.into_iter().map(|(_, unit)| unit).collect()
    }

    // ---- Locks -----------------------------------------------------------------------------

    pub fn set_locked(&mut self, ids: &[String], locked: bool) {
        self.change(ids, |element| {
            element.rest.insert("locked".to_owned(), locked.into());
        });
    }

    pub fn locked(&self) -> Vec<String> {
        self.elements
            .iter()
            .filter(|element| element.is_locked() && element.container_id.is_none())
            .map(|element| element.id.clone())
            .collect()
    }

    // ---- Order -----------------------------------------------------------------------------

    /// One step up, or down, in the order things lie on each other.
    pub fn step(&mut self, ids: &[String], up: bool) {
        // Words lie right above their shape.
        let mut order: Vec<Vec<Element>> = Vec::new();

        for element in std::mem::take(&mut self.elements) {
            let shape = element.container_id.as_ref().and_then(|id| {
                order
                    .iter_mut()
                    .find(|unit| unit.first().is_some_and(|shape| shape.id == *id))
            });

            match shape {
                Some(unit) => unit.push(element),
                None => order.push(vec![element]),
            }
        }

        let mine = |unit: &[Element]| unit.first().is_some_and(|shape| ids.contains(&shape.id));
        let last = order.len().saturating_sub(1);

        if up {
            for at in (0..last).rev() {
                if mine(&order[at]) && !mine(&order[at + 1]) {
                    order.swap(at, at + 1);
                }
            }
        } else {
            for at in 0..last {
                if mine(&order[at + 1]) && !mine(&order[at]) {
                    order.swap(at, at + 1);
                }
            }
        }

        self.elements = order.into_iter().flatten().collect();
    }

    // ---- Places ----------------------------------------------------------------------------

    pub fn align(&mut self, ids: &[String], edge: Edge) {
        let Some(all) = self.around(ids).filter(|_| !ids.is_empty()) else {
            return;
        };

        for unit in self.units(ids) {
            let Some(own) = self.around(&unit) else {
                continue;
            };
            let by = match edge {
                Edge::Left => (all.0 - own.0, 0.),
                Edge::Center => (
                    f64::midpoint(all.0, all.2) - f64::midpoint(own.0, own.2),
                    0.,
                ),
                Edge::Right => (all.2 - own.2, 0.),
                Edge::Top => (0., all.1 - own.1),
                Edge::Middle => (
                    0.,
                    f64::midpoint(all.1, all.3) - f64::midpoint(own.1, own.3),
                ),
                Edge::Bottom => (0., all.3 - own.3),
            };

            self.move_by(&unit, by.0, by.1);
        }
    }

    /// The same space between all of them, across or down.
    pub fn spread(&mut self, ids: &[String], across: bool) {
        let mut units: Vec<(f64, f64, Vec<String>)> = self
            .units(ids)
            .into_iter()
            .filter_map(|unit| {
                let area = self.around(&unit)?;

                Some(if across {
                    (area.0, area.2, unit)
                } else {
                    (area.1, area.3, unit)
                })
            })
            .collect();

        if units.len() < 3 {
            return;
        }

        units.sort_by(|a, b| a.0.total_cmp(&b.0));

        let first = units[0].0;
        let last = units.iter().map(|unit| unit.1).fold(f64::MIN, f64::max);
        let filled: f64 = units.iter().map(|unit| unit.1 - unit.0).sum();
        let space = (last - first - filled) / (units.len() - 1) as f64;
        let mut at = first;

        for (from, to, unit) in units {
            let by = at - from;

            at += to - from + space;

            if across {
                self.move_by(&unit, by, 0.);
            } else {
                self.move_by(&unit, 0., by);
            }
        }
    }

    pub fn flip(&mut self, ids: &[String], across: bool) {
        let Some(all) = self.around(ids).filter(|_| !ids.is_empty()) else {
            return;
        };
        let middle = (f64::midpoint(all.0, all.2), f64::midpoint(all.1, all.3));

        for element in &mut self.elements {
            if ids.contains(&element.id) {
                element.flip(across, middle);
            }
        }

        self.tie();
    }

    /// Turn these around `center`.
    pub fn rotate(&mut self, ids: &[String], center: At, by: f64) {
        let full = std::f64::consts::TAU;

        for element in &mut self.elements {
            if !ids.contains(&element.id) || element.kind == "frame" {
                continue;
            }

            let from = element.center();
            let to = turned(from, center, by);

            element.move_by(to.0 - from.0, to.1 - from.1);
            element.angle = (element.angle + by).rem_euclid(full);

            // Whole turns leave a hair.
            if element.angle < 1e-6 || full - element.angle < 1e-6 {
                element.angle = 0.;
            }
        }

        self.tie();
    }

    /// Give a turned thing another box, as seen along its own sides. The corner across stays.
    pub fn resize_turned(&mut self, id: &str, to: Area) {
        let Some(element) = self.get_mut(id) else {
            return;
        };
        let (from, center, angle) = (element.bounds(), element.center(), element.angle);
        let middle = (f64::midpoint(to.0, to.2), f64::midpoint(to.1, to.3));
        let (x, y) = turned(middle, center, angle);
        let (wide, high) = size(to);

        self.resize(
            &[id.to_owned()],
            from,
            (x - wide / 2., y - high / 2., x + wide / 2., y + high / 2.),
        );
    }

    /// How to move `area` so that its sides or middle are in line with those of other things, when
    /// they nearly are. `ids` are what is being moved.
    pub fn snap(&self, ids: &[String], area: Area, near: f64) -> Snap {
        let others: Vec<Area> = self
            .elements
            .iter()
            .filter(|element| !is_of(element, ids) && element.container_id.is_none())
            .filter(|element| !element.is_line())
            .filter_map(|element| self.around(std::slice::from_ref(&element.id)))
            .collect();
        let marks = |from: f64, to: f64| [from, f64::midpoint(from, to), to];
        let closest = |mine: [f64; 3], theirs: &dyn Fn(&Area) -> [f64; 3]| {
            others
                .iter()
                .flat_map(theirs)
                .flat_map(|to| mine.map(|from| to - from))
                .filter(|by| by.abs() <= near)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(0.)
        };
        let across = |area: &Area| marks(area.0, area.2);
        let down = |area: &Area| marks(area.1, area.3);
        let by = (closest(across(&area), &across), closest(down(&area), &down));
        let mut lines = Vec::new();
        let now = (area.0 + by.0, area.1 + by.1, area.2 + by.0, area.3 + by.1);
        let same = |a: f64, b: f64| (a - b).abs() < 0.01;

        for other in &others {
            for x in across(&now) {
                if across(other).iter().any(|mark| same(*mark, x)) {
                    lines.push(((x, now.1.min(other.1)), (x, now.3.max(other.3))));
                }
            }

            for y in down(&now) {
                if down(other).iter().any(|mark| same(*mark, y)) {
                    lines.push(((now.0.min(other.0), y), (now.2.max(other.2), y)));
                }
            }
        }

        Snap { by, lines }
    }

    /// What a line drawn around things holds: all of them, or with `touched` also parts.
    pub fn lassoed(&self, path: &[At], touched: bool) -> Vec<String> {
        let mut ring = path.to_vec();

        ring.extend(path.first().copied());
        self.elements
            .iter()
            .filter(|element| element.container_id.is_none() && !element.is_locked())
            .filter(|element| {
                let mut corners = element.corners().into_iter();
                let inside = |at: At| is_inside(at, &ring);

                if touched {
                    corners.any(inside)
                } else {
                    corners.all(inside)
                }
            })
            .map(|element| element.id.clone())
            .collect()
    }

    // ---- Frames ----------------------------------------------------------------------------

    /// `ids` and what is in the frames among them.
    pub fn with_frames(&self, ids: &[String]) -> Vec<String> {
        self.elements
            .iter()
            .filter(|element| element.container_id.is_none())
            .filter(|element| {
                let framed = element.word("frameId");

                ids.contains(&element.id) || ids.iter().any(|id| framed == Some(id))
            })
            .map(|element| element.id.clone())
            .collect()
    }

    /// See which frame each of these lies in now.
    pub fn settle(&mut self, ids: &[String]) {
        let frames: Vec<(String, Area)> = self
            .elements
            .iter()
            .filter(|element| element.kind == "frame")
            .map(|frame| (frame.id.clone(), frame.bounds()))
            .collect();

        for element in &mut self.elements {
            if element.kind == "frame" || !is_of(element, ids) {
                continue;
            }

            let (x, y) = element.center();
            let frame = frames
                .iter()
                .rev()
                .find(|(_, (l, t, r, b))| x >= *l && x <= *r && y >= *t && y <= *b)
                .map(|(id, _)| id.clone());

            if frame.is_some() || element.rest.contains_key("frameId") {
                element.rest.insert("frameId".to_owned(), json!(frame));
            }
        }
    }

    /// Put something around these, or take it away: a shape gives its words free, words get a
    /// shape, several things a frame. Returns what is to be picked then.
    pub fn wrap(&mut self, ids: &[String]) -> Vec<String> {
        let kinds: Vec<&str> = self
            .picked(ids)
            .map(|element| element.kind.as_str())
            .collect();

        if kinds.is_empty() {
            return Vec::new();
        }

        if kinds.iter().all(|kind| *kind == "frame") {
            let inside: Vec<String> = self
                .with_frames(ids)
                .into_iter()
                .filter(|id| !ids.contains(id))
                .collect();

            self.remove(ids);
            self.settle(&inside);
            return inside;
        }

        if kinds.iter().all(|kind| *kind == "text") {
            return ids.iter().filter_map(|id| self.box_words(id)).collect();
        }

        let label = match ids {
            [only] => self.label(only).map(|label| label.id.clone()),
            _ => None,
        };

        if let Some(label) = label {
            if let Some(words) = self.get_mut(&label) {
                words.container_id = None;
            }

            return [ids, &[label]].concat();
        }

        self.frame_around(ids).into_iter().collect()
    }

    fn box_words(&mut self, id: &str) -> Option<String> {
        let (at, words) = self
            .elements
            .iter()
            .enumerate()
            .find(|(_, element)| element.id == id)?;
        let (left, top, right, bottom) = words.bounds();
        let shape = Element {
            kind: "rectangle".to_owned(),
            x: left - AROUND,
            y: top - AROUND,
            width: right - left + 2. * AROUND,
            height: bottom - top + 2. * AROUND,
            angle: words.angle,
            stroke_color: words.stroke_color.clone(),
            roughness: 1.,
            roundness: Some(json!({ "type": 3 })),
            ..Element::default()
        };
        let shape = self.add(shape);

        // Under its words.
        let shape_at = self.elements.len() - 1;

        self.elements[at..=shape_at].rotate_right(1);
        self.get_mut(id)?.container_id = Some(shape.clone());
        self.tie();
        Some(shape)
    }

    /// A frame around these, under them.
    pub fn frame_around(&mut self, ids: &[String]) -> Option<String> {
        let (left, top, right, bottom) = self.around(ids).filter(|_| !ids.is_empty())?;
        let frame = self.add(new_frame((
            left - AROUND,
            top - AROUND,
            right + AROUND,
            bottom + AROUND,
        )));

        self.elements.rotate_right(1);
        self.settle(ids);
        Some(frame)
    }

    // ---- Shapes ----------------------------------------------------------------------------

    /// Make each shape the next kind of shape, a line an arrow, and an arrow a line.
    pub fn next_kind(&mut self, ids: &[String], back: bool) {
        const SHAPES: [&str; 3] = ["rectangle", "diamond", "ellipse"];

        for element in &mut self.elements {
            if !ids.contains(&element.id) {
                continue;
            }

            if let Some(at) = SHAPES.iter().position(|kind| element.kind == *kind) {
                let next = (at + if back { 2 } else { 1 }) % 3;

                SHAPES[next].clone_into(&mut element.kind);
            } else if element.kind == "line" && !element.is_ring() {
                element.kind = "arrow".to_owned();
                element.end_arrowhead = Some("arrow".to_owned());
            } else if element.kind == "arrow" {
                element.kind = "line".to_owned();
                element.start_arrowhead = None;
                element.end_arrowhead = None;
                element.start_binding = None;
                element.end_binding = None;
            }
        }

        self.tie();
    }

    /// Make these look like `other`, and `label` how the words in it look.
    pub fn dress(&mut self, ids: &[String], other: &Element, label: Option<&Element>) {
        for element in &mut self.elements {
            if ids.contains(&element.id) {
                element.dress(other);

                if element.kind == "text" && other.kind == "text" {
                    element.write_like(other);
                }
            } else if let Some(label) = label
                && is_of(element, ids)
            {
                element.write_like(label);
            }
        }

        self.tie();
    }

    /// A shape like `id` beside it, joined to it by an arrow. Returns the new one.
    pub fn sprout(&mut self, id: &str, way: Way) -> Option<String> {
        let from = self.get(id).filter(|element| element.is_shape())?.clone();
        let (left, top, right, bottom) = from.bounds();
        let (wide, high) = (right - left, bottom - top);
        let (mut x, mut y) = match way {
            Way::Left => (left - wide - APART, top),
            Way::Right => (right + APART, top),
            Way::Up => (left, top - high - APART),
            Way::Down => (left, bottom + APART),
        };
        let start = (x, y);
        let taken = |x: f64, y: f64| {
            self.elements
                .iter()
                .filter(|element| element.is_shape())
                .any(|element| meet(element.bounds(), (x, y, x + wide, y + high)))
        };

        // Others made this way are there: below them and above them, by turns.
        for turn in 1..60_u32 {
            if !taken(x, y) {
                break;
            }

            let steps = f64::from(turn.div_ceil(2)) * if turn % 2 == 1 { 1. } else { -1. };

            if matches!(way, Way::Left | Way::Right) {
                y = start.1 + steps * (high + APART / 2.);
            } else {
                x = start.0 + steps * (wide + APART / 2.);
            }
        }

        let mut shape = Element {
            x,
            y,
            width: wide,
            height: high,
            angle: 0.,
            ..from.clone()
        };

        for own in ["groupIds", "link", "locked", "boundElements"] {
            shape.rest.remove(own);
        }

        let middle = shape.center();
        let new = self.add(shape);
        let mut arrow = Element {
            kind: "arrow".to_owned(),
            stroke_color: if from.stroke_color == "transparent" {
                "#1e1e1e".to_owned()
            } else {
                from.stroke_color.clone()
            },
            stroke_width: from.stroke_width,
            roughness: from.roughness,
            opacity: from.opacity,
            start_binding: Some(Binding::to(id)),
            end_binding: Some(Binding::to(&new)),
            end_arrowhead: Some("arrow".to_owned()),
            ..Element::default()
        };

        arrow.set_path(&[from.center(), middle]);
        self.add(arrow);
        self.tie();
        self.settle(std::slice::from_ref(&new));
        Some(new)
    }

    /// The shape that an arrow joins to `id`, the closest one that way.
    pub fn neighbor(&self, id: &str, way: Way) -> Option<String> {
        let (x, y) = self.get(id)?.center();
        let end =
            |binding: &Option<Binding>| binding.as_ref().map(|binding| binding.element_id.clone());

        self.elements
            .iter()
            .filter_map(|element| {
                match (end(&element.start_binding)?, end(&element.end_binding)?) {
                    (from, to) if from == id => Some(to),
                    (from, to) if to == id => Some(from),
                    _ => None,
                }
            })
            .filter_map(|other| {
                let at = self.get(&other)?.center();
                let (dx, dy) = (at.0 - x, at.1 - y);
                let there = match way {
                    Way::Left => -dx > dy.abs(),
                    Way::Right => dx > dy.abs(),
                    Way::Up => -dy > dx.abs(),
                    Way::Down => dy > dx.abs(),
                };

                there.then_some((dx.hypot(dy), other))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, other)| other)
    }

    /// The things with these words, in reading order.
    pub fn find(&self, words: &str) -> Vec<String> {
        let words = words.trim().to_lowercase();

        if words.is_empty() {
            return Vec::new();
        }

        let mut found: Vec<&Element> = self
            .elements
            .iter()
            .filter(|element| {
                element.text.to_lowercase().contains(&words)
                    || (element.kind == "frame" && element.name().to_lowercase().contains(&words))
            })
            .collect();

        found.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        found
            .into_iter()
            .map(|element| element.id.clone())
            .collect()
    }
}

impl Binding {
    pub fn to(id: &str) -> Self {
        Self {
            element_id: id.to_owned(),
            ..Self::default()
        }
    }

    /// Hold on to one place on the edge: how far across and down it is, from 0 to 1.
    pub fn at(mut self, part: At) -> Self {
        self.rest
            .insert("fixedPoint".to_owned(), json!([part.0, part.1]));
        self
    }
}

pub fn new_frame((left, top, right, bottom): Area) -> Element {
    let mut frame = Element {
        kind: "frame".to_owned(),
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
        stroke_color: "#bbbbbb".to_owned(),
        ..Element::default()
    };

    frame.set_name("Frame");
    frame
}

/// The shape a line drawn by hand was meant to be.
pub fn recognized(path: &[At]) -> Option<Element> {
    let (first, last) = (*path.first()?, *path.last()?);
    let area = path.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(l, t, r, b), (x, y)| (l.min(*x), t.min(*y), r.max(*x), b.max(*y)),
    );
    let (wide, high) = size(area);
    let across = wide.hypot(high);

    if across < 8. {
        return None;
    }

    if (last.0 - first.0).hypot(last.1 - first.1) > across * 0.3 {
        let mut line = Element {
            kind: "line".to_owned(),
            ..Element::default()
        };

        line.set_path(&[first, last]);
        return Some(line);
    }

    // How much of its box it fills: all, three quarters or half.
    let mut ring = path.to_vec();

    ring.push(first);

    let filled = ring
        .windows(2)
        .map(|pair| pair[0].0 * pair[1].1 - pair[1].0 * pair[0].1)
        .sum::<f64>()
        .abs()
        / 2.
        / (wide * high).max(1e-6);
    let kind = if filled > 0.86 {
        "rectangle"
    } else if filled > 0.64 {
        "ellipse"
    } else {
        "diamond"
    };

    Some(Element {
        kind: kind.to_owned(),
        x: area.0,
        y: area.1,
        width: wide,
        height: high,
        ..Element::default()
    })
}

// ---- Pictures in a file --------------------------------------------------------------------

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `bytes` as a `data:` address.
pub fn to_data(mime: &str, bytes: &[u8]) -> String {
    let mut out = format!("data:{mime};base64,");

    out.reserve(bytes.len() * 4 / 3 + 4);

    for chunk in bytes.chunks(3) {
        let part = |at: usize| u32::from(chunk.get(at).copied().unwrap_or(0));
        let all = part(0) << 16 | part(1) << 8 | part(2);

        for at in 0..4 {
            if at > chunk.len() {
                out.push('=');
            } else {
                let digit = (all >> (18 - 6 * at)) & 63;

                out.push(char::from(DIGITS[digit as usize]));
            }
        }
    }

    out
}

/// The kind and the bytes of a `data:` address in base64.
pub fn from_data(address: &str) -> Option<(&str, Vec<u8>)> {
    let (mime, text) = address.strip_prefix("data:")?.split_once(";base64,")?;
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut all, mut bits) = (0_u32, 0);

    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        if byte == b'=' {
            break;
        }

        let digit = DIGITS.iter().position(|digit| *digit == byte)?;

        all = all << 6 | digit as u32;
        bits += 6;

        if bits >= 8 {
            bits -= 8;
            out.push((all >> bits) as u8);
            all &= (1 << bits) - 1;
        }
    }

    Some((mime, out))
}

impl Board {
    /// Name a picture that is kept at `path` beside the notes; returns the name.
    pub fn add_file(&mut self, path: &str, mime: &str) -> String {
        let id = path.rsplit('/').next().unwrap_or(path).replace('.', "-");
        let value = json!({ "id": id, "mimeType": mime, "path": path });

        std::sync::Arc::make_mut(&mut self.files).insert(id.clone(), value);
        id
    }

    /// Where the picture `id` is: a path beside the notes, or a `data:` address.
    pub fn file(&self, id: &str) -> Option<&str> {
        let file = self.files.get(id)?;

        file.get("path").or_else(|| file.get("dataURL"))?.as_str()
    }

    /// The whole board as a file for others, its pictures in it.
    pub fn to_excalidraw(&self, load: impl Fn(&str) -> Option<String>) -> String {
        serde_json::to_string_pretty(&self.to_file(load)).unwrap_or_default()
    }

    /// Take over the pictures of another board that something is pasted from.
    pub fn take_files(&mut self, other: &Board) {
        if other.files.is_empty() {
            return;
        }

        let files = std::sync::Arc::make_mut(&mut self.files);

        for (id, file) in other.files.iter() {
            files.entry(id.clone()).or_insert_with(|| file.clone());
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

    fn three() -> (Board, Vec<String>) {
        let mut board = Board::default();
        let ids = [(0., 0.), (150., 10.), (400., 40.)]
            .map(|(x, y)| board.add(shape("rectangle", x, y)))
            .to_vec();

        (board, ids)
    }

    #[test]
    fn a_group_is_picked_and_copied_as_one() {
        let (mut board, ids) = three();

        assert!(board.can_group(&ids[..2]));
        board.group(&ids[..2]);
        assert_eq!(board.with_groups(&ids[..1]), ids[..2]);
        assert!(!board.can_group(&ids[..2]) && board.can_group(&ids));

        let copy = board.copy(&ids[..2]);
        let new = board.paste(&copy, 10.);

        assert_eq!(board.with_groups(&new[..1]), new);
        assert_eq!(board.with_groups(&ids[..1]), ids[..2]);

        // A group in a group comes apart one by one.
        board.group(&ids);
        board.ungroup(&ids);
        assert_eq!(board.with_groups(&ids[..1]), ids[..2]);
        board.ungroup(&ids);
        assert!(!board.has_group(&ids));
    }

    #[test]
    fn things_are_aligned_and_spread() {
        let (mut board, ids) = three();

        board.align(&ids, Edge::Bottom);
        assert!(
            ids.iter()
                .all(|id| board.get(id).unwrap().bounds().3 == 100.)
        );
        board.spread(&ids, true);
        assert_eq!(board.get(&ids[1]).unwrap().x, 200.);

        // A group moves as one thing.
        board.group(&ids[..2]);
        board.align(&ids, Edge::Right);
        assert_eq!(board.get(&ids[1]).unwrap().bounds().2, 500.);
        assert_eq!(board.get(&ids[0]).unwrap().x, 200.);
    }

    #[test]
    fn steps_in_the_order_take_the_words_along() {
        let (mut board, ids) = three();
        let words = board.add(Element {
            container_id: Some(ids[0].clone()),
            text: "a".to_owned(),
            ..shape("text", 0., 0.)
        });
        let order = |board: &Board| -> Vec<String> {
            board
                .elements
                .iter()
                .map(|element| element.id.clone())
                .collect()
        };

        board.step(&ids[..1], true);
        assert_eq!(
            order(&board),
            [&ids[1], &ids[0], &words, &ids[2]].map(Clone::clone)
        );
        board.step(&ids[..1], false);
        board.step(&ids[..1], false);
        assert_eq!(
            order(&board),
            [&ids[0], &words, &ids[1], &ids[2]].map(Clone::clone)
        );
    }

    #[test]
    fn turning_and_flipping_come_back() {
        let (mut board, ids) = three();
        let before = board.around(&ids).unwrap();
        let quarter = std::f64::consts::FRAC_PI_2;

        board.rotate(&ids[..1], (50., 30.), quarter);
        assert_eq!(board.get(&ids[0]).unwrap().center(), (50., 30.));

        let (left, top, right, bottom) = board.around(&ids[..1]).unwrap();

        assert!((right - left - 60.).abs() < 1e-6 && (bottom - top - 100.).abs() < 1e-6);

        // Wider, along its own sides: the corner across stays where it is.
        let corner = board.get(&ids[0]).unwrap().corners()[0];

        board.resize_turned(&ids[0], (0., 0., 140., 60.));

        let after = board.get(&ids[0]).unwrap().corners()[0];

        assert!((corner.0 - after.0).abs() < 1e-6 && (corner.1 - after.1).abs() < 1e-6);
        assert_eq!(board.get(&ids[0]).unwrap().width, 140.);
        board.resize_turned(&ids[0], (0., 0., 1., 1.));

        let (mut board, ids) = three();

        board.rotate(&ids, (0., 0.), quarter);
        board.rotate(&ids, (0., 0.), 3. * quarter);
        assert_eq!(board.get(&ids[0]).unwrap().angle, 0.);
        board.flip(&ids, true);
        assert_eq!(board.get(&ids[0]).unwrap().bounds().2.round(), 500.);
        board.flip(&ids, true);

        let again = board.around(&ids).unwrap();

        assert!((before.0 - again.0).abs() < 1e-6 && (before.2 - again.2).abs() < 1e-6);
    }

    #[test]
    fn near_things_snap_in_line() {
        let (board, ids) = three();
        let snap = board.snap(&ids[..1], (3., 300., 103., 360.), 5.);

        // Nothing starts or ends near 3: 150 and 400 are the others.
        assert_eq!(snap, Snap::default());

        let snap = board.snap(&ids[..1], (147., 300., 247., 360.), 5.);

        assert_eq!(snap.by, (3., 0.));
        assert_eq!(snap.lines.len(), 3, "both sides and the middle");
        assert_eq!(snap.lines[0], ((150., 10.), (150., 360.)));
    }

    #[test]
    fn frames_hold_what_lies_in_them() {
        let (mut board, ids) = three();
        let frame = board.wrap(&ids[..2]);

        assert_eq!(
            board.get(&frame[0]).unwrap().bounds(),
            (-16., -16., 266., 86.)
        );
        assert_eq!(board.elements[0].id, frame[0], "under them");
        assert_eq!(board.with_frames(&frame).len(), 3);
        board.move_by(&ids[..1], -500., 0.);
        board.settle(&ids[..1]);
        assert_eq!(board.with_frames(&frame).len(), 2);
        assert_eq!(board.wrap(&frame), ids[1..2]);
        assert_eq!(board.elements.len(), 3);
    }

    #[test]
    fn words_get_a_shape_and_lose_it() {
        let mut board = Board::default();
        let words = board.add(Element {
            text: "Tea".to_owned(),
            ..shape("text", 0., 0.)
        });
        let shape = board.wrap(std::slice::from_ref(&words));

        assert_eq!(board.label(&shape[0]).unwrap().id, words);
        assert_eq!(board.elements[0].id, shape[0]);
        assert_eq!(board.get(&words).unwrap().bounds(), (0., 0., 100., 60.));
        assert_eq!(board.wrap(&shape).len(), 2);
        assert!(board.label(&shape[0]).is_none());
    }

    #[test]
    fn words_stand_where_they_are_told() {
        let mut board = Board::default();
        let a = board.add(shape("rectangle", 0., 0.));
        let mut words = Element {
            container_id: Some(a.clone()),
            width: 20.,
            height: 10.,
            ..Element::default()
        };

        words.kind = "text".to_owned();
        words.set_text_side(Side::End);
        words.set_text_level(Side::Start);

        let words = board.add(words);

        board.tie();
        assert_eq!(board.get(&words).unwrap().bounds(), (72., 8., 92., 18.));

        // On its head they are in the other corner.
        board.rotate(&[a], (50., 30.), std::f64::consts::PI);

        let (x, y) = board.get(&words).unwrap().center();

        assert!((x - 18.).abs() < 1e-6 && (y - 47.).abs() < 1e-6);
    }

    #[test]
    fn a_flowchart_grows_by_keys() {
        let mut board = Board::default();
        let a = board.add(shape("diamond", 0., 0.));
        let b = board.sprout(&a, Way::Right).unwrap();
        let c = board.sprout(&a, Way::Right).unwrap();

        assert_eq!(board.get(&b).unwrap().bounds(), (200., 0., 300., 60.));
        assert_eq!(board.get(&c).unwrap().y, 110.);
        assert_eq!(board.elements.len(), 5);
        assert_eq!(board.neighbor(&a, Way::Right), Some(b.clone()));
        assert_eq!(board.neighbor(&b, Way::Left), Some(a.clone()));
        assert_eq!(board.neighbor(&a, Way::Up), None);
        board.next_kind(std::slice::from_ref(&a), true);
        assert_eq!(board.get(&a).unwrap().kind, "rectangle");
    }

    #[test]
    fn an_arrow_holds_on_to_the_middle_of_a_side() {
        let mut board = Board::default();
        let a = board.add(shape("rectangle", 0., 0.));
        let mut arrow = shape("arrow", 0., 0.);

        arrow.set_path(&[(300., 300.), (90., 50.)]);
        arrow.end_binding = Some(Binding::to(&a).at((0.5, 1.)));

        let arrow = board.add(arrow);

        board.tie();
        assert_eq!(board.get(&arrow).unwrap().path()[1], (50., 60.));
        board.move_by(&[a], 10., 0.);
        assert_eq!(board.get(&arrow).unwrap().path()[1], (60., 60.));
    }

    #[test]
    fn a_hand_drawn_line_becomes_the_shape_it_was_meant_to_be() {
        let ring = |turns: f64| -> Vec<At> {
            (0..40)
                .map(|step| {
                    let angle = f64::from(step) / 40. * turns;

                    (100. + 50. * angle.cos(), 100. + 30. * angle.sin())
                })
                .collect()
        };
        let kind = |path: &[At]| recognized(path).map(|shape| shape.kind);

        assert_eq!(kind(&ring(6.2)).as_deref(), Some("ellipse"));
        assert_eq!(kind(&ring(3.)).as_deref(), Some("line"));
        assert_eq!(
            kind(&[(0., 0.), (100., 3.), (98., 60.), (2., 58.), (0., 4.)]).as_deref(),
            Some("rectangle")
        );
        assert_eq!(
            kind(&[(50., 0.), (100., 30.), (50., 60.), (0., 30.), (48., 1.)]).as_deref(),
            Some("diamond")
        );
        assert_eq!(kind(&[(0., 0.), (1., 1.)]), None);
    }

    #[test]
    fn a_lasso_holds_what_is_in_it() {
        let (board, ids) = three();
        let ring = [(-10., -10.), (180., -10.), (180., 90.), (-10., 90.)];

        assert_eq!(board.lassoed(&ring, false), ids[..1]);
        assert_eq!(board.lassoed(&ring, true), ids[..2]);
    }

    #[test]
    fn locked_things_stay_out_of_the_way() {
        let (mut board, ids) = three();

        board.set_locked(&ids[..1], true);
        assert_eq!(board.hit((0., 30.), 4.), None);
        assert_eq!(board.hits((0., 30.), 4.).next(), Some(ids[0].as_str()));
        assert_eq!(board.within((-9., -9.), (999., 999.), false), ids[1..]);
        assert_eq!(board.locked(), ids[..1]);
    }

    #[test]
    fn styles_are_copied() {
        let (mut board, ids) = three();
        let mut other = shape("ellipse", 0., 0.);

        other.background_color = "#ffc9c9".to_owned();
        other.set_face(&Face::Other("Lobster".to_owned()));
        board.dress(&ids[..1], &other, None);
        assert_eq!(board.get(&ids[0]).unwrap().background_color, "#ffc9c9");
        assert_eq!(board.get(&ids[0]).unwrap().kind, "rectangle");
        assert_eq!(other.face(), Face::Other("Lobster".to_owned()));
        other.set_face(&Face::Hand);
        assert_eq!(other.face(), Face::Hand);
    }

    #[test]
    fn a_picture_goes_into_the_file_and_out_again() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"abcd\xff\x00"] {
            let address = to_data("image/png", bytes);

            assert_eq!(from_data(&address), Some(("image/png", bytes.to_vec())));
        }

        assert_eq!(to_data("x", b"Man"), "data:x;base64,TWFu");
        assert_eq!(from_data("https://example.com/a.png"), None);

        let mut board = Board::default();
        let file = board.add_file("files/ab12.png", "image/png");
        let mut image = shape("image", 0., 0.);

        image.rest.insert("fileId".to_owned(), file.clone().into());
        image.set_crop((0.25, 0., 0.75, 1.), (400., 200.));
        assert_eq!(image.crop(), (0.25, 0., 0.75, 1.));
        assert_eq!(image.uncropped(), (-50., 0., 150., 60.));
        board.add(image);
        assert!(board.to_text().contains("files/ab12.png"));

        let out = Board::parse(&board.to_excalidraw(|_| Some("data:x;base64,TWFu".to_owned())));

        assert_eq!(out.unwrap().file(&file), Some("data:x;base64,TWFu"));
        // One nothing shows any more is left out.
        board.elements.clear();
        board.add(shape("ellipse", 0., 0.));
        assert!(!board.to_text().contains("ab12"));
    }
}

// endregion: --- Tests
