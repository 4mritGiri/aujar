//! What logos and portraits need beyond a whiteboard: closed lines with a ground, polygons, stars and gears,
//! grounds that go from one color to another, and brushes. A figure is a closed line and a brush only a way to
//! draw a line, so Excalidraw opens them too; what it does not know is in `customData`, which it keeps.

use super::{
    arrange::Area,
    board::{At, Element, color, shaken, smooth, themed, turned},
};
use serde_json::{Value, json};
use std::f64::consts::{PI, TAU};

/// How far in the corners between the points of a star are, and the ground between the teeth of a gear.
const STAR: f64 = 0.45;
const GEAR: f64 = 0.82;
pub const FEWEST: u32 = 3;
pub const MOST: u32 = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Figure {
    Polygon,
    Star,
    Gear,
}

impl Figure {
    fn name(self) -> &'static str {
        match self {
            Self::Polygon => "polygon",
            Self::Star => "star",
            Self::Gear => "gear",
        }
    }

    /// Its closed line in the box from 0 to 1, which it fills.
    fn outline(self, corners: u32) -> Vec<At> {
        let corners = corners.clamp(FEWEST, MOST);
        let step = TAU / f64::from(corners);
        // How far each point is from the middle, and where between one corner and the next.
        let parts: &[(f64, f64)] = match self {
            Self::Polygon => &[(1., 0.)],
            Self::Star => &[(1., 0.), (STAR, 0.5)],
            Self::Gear => &[(GEAR, -0.29), (1., -0.17), (1., 0.17), (GEAR, 0.29)],
        };
        let points: Vec<At> = (0..corners)
            .flat_map(|corner| {
                parts.iter().map(move |(far, along)| {
                    let angle = (f64::from(corner) + along) * step - PI / 2.;

                    (angle.cos() * far, angle.sin() * far)
                })
            })
            .collect();
        let (left, top, right, bottom) = around(&points);
        let mut points: Vec<At> = points
            .into_iter()
            .map(|(x, y)| ((x - left) / (right - left), (y - top) / (bottom - top)))
            .collect();

        points.extend(points.first().copied());
        points
    }
}

/// What a line by hand is drawn with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Brush {
    /// The same everywhere.
    #[default]
    Pen,
    /// Thinner where the hand is quick, and at both ends.
    Ink,
    /// Gray and grainy: several passes that do not quite meet.
    Pencil,
    /// Broad; what is under it shows through.
    Marker,
    /// Broad, with ends that run out.
    Paint,
    /// So soft that it has no edge, for shadows.
    Shade,
}

impl Brush {
    const ALL: [(Self, &'static str); 5] = [
        (Self::Ink, "ink"),
        (Self::Pencil, "pencil"),
        (Self::Marker, "marker"),
        (Self::Paint, "paint"),
        (Self::Shade, "shade"),
    ];

    /// How broad it is, for a line of this width.
    fn broad(self, width: f64) -> f64 {
        width
            * match self {
                Self::Pen | Self::Pencil => 1.,
                Self::Ink => 2.2,
                Self::Marker => 7.,
                Self::Paint => 6.,
                Self::Shade => 14.,
            }
    }
}

/// One thing a brush leaves behind.
#[derive(Debug, Clone, PartialEq)]
pub struct Dab {
    pub path: Vec<At>,
    /// How broad the line is; `None` when `path` is an outline to fill.
    pub width: Option<f64>,
    /// From 0 to 1, on top of what shows through the element.
    pub alpha: f64,
}

fn around(points: &[At]) -> Area {
    points.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(l, t, r, b), (x, y)| (l.min(*x), t.min(*y), r.max(*x), b.max(*y)),
    )
}

fn far(a: At, b: At) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The outline of a line that is thin where the hand was quick and at its ends.
fn tapered(path: &[At], broad: f64, run_out: f64) -> Vec<At> {
    let steps: Vec<f64> = path.windows(2).map(|pair| far(pair[0], pair[1])).collect();
    let length: f64 = steps.iter().sum();
    let ends = run_out.min(length / 2.).max(1e-6);
    let mut gone = 0.;
    let mut speed = 0.;
    let (mut left, mut right) = (Vec::new(), Vec::new());

    for (at, point) in path.iter().enumerate() {
        if at > 0 {
            let step = steps[at - 1];

            gone += step;
            speed += (step - speed) * 0.3;
        }

        let before = path[at.saturating_sub(1)];
        let after = path[(at + 1).min(path.len() - 1)];
        let way = far(before, after).max(1e-6);
        let (dx, dy) = ((after.0 - before.0) / way, (after.1 - before.1) / way);
        let end = (gone.min(length - gone) / ends).clamp(0.08, 1.).sqrt();
        let half = broad / 2. * (1. - 0.55 * (speed / 26.).min(1.)) * end;

        left.push((point.0 - dy * half, point.1 + dx * half));
        right.push((point.0 + dy * half, point.1 - dx * half));
    }

    let mut outline = smooth(&left, false);

    right.reverse();
    outline.extend(smooth(&right, false));
    outline
}

impl Element {
    /// A line that ends where it begins: it can have a ground.
    pub fn is_ring(&self) -> bool {
        matches!(self.kind.as_str(), "line" | "freedraw")
            && self.points.len() > 3
            && self.brush() == Brush::Pen
            && self.points.first() == self.points.last()
    }

    /// Something with an inside.
    pub fn is_solid(&self) -> bool {
        self.is_shape() || self.is_ring()
    }

    /// The closed way around it, turned; of anything with an inside.
    pub fn rim(&self) -> Option<Vec<At>> {
        if !self.is_solid() {
            return None;
        }

        let center = self.center();
        let rim = if self.is_ring() {
            self.curve()
        } else {
            self.outline()
        };

        Some(
            rim.into_iter()
                .map(|at| turned(at, center, self.angle))
                .collect(),
        )
    }

    /// The way of a line, round when it is to be.
    pub(super) fn curve(&self) -> Vec<At> {
        let path = self.path();

        if self.roundness.is_some() && path.len() > 2 {
            smooth(&path, self.is_ring())
        } else {
            path
        }
    }

    // ---- Figures ---------------------------------------------------------------------------

    /// Which figure it is and how many corners it has.
    pub fn figure(&self) -> Option<(Figure, u32)> {
        let figure = self.own("figure")?;
        let name = figure.get("name")?.as_str()?;
        let corners = figure.get("corners")?.as_u64()?;
        let figure = [Figure::Polygon, Figure::Star, Figure::Gear]
            .into_iter()
            .find(|figure| figure.name() == name)?;

        Some((figure, (corners as u32).clamp(FEWEST, MOST)))
    }

    /// Make it this figure. One that is on the board keeps its place and size.
    pub fn set_figure(&mut self, figure: Figure, corners: u32) {
        self.set_own(
            "figure",
            json!({ "name": figure.name(), "corners": corners }),
        );

        if self.kind == "line" {
            self.fill_box(self.bounds());
        }
    }

    /// Draw its figure in this box.
    pub fn fill_box(&mut self, (left, top, right, bottom): Area) {
        if let Some((figure, corners)) = self.figure() {
            let path: Vec<At> = figure
                .outline(corners)
                .into_iter()
                .map(|(x, y)| (left + x * (right - left), top + y * (bottom - top)))
                .collect();

            self.set_path(&path);
        }
    }

    // ---- Grounds from one color to another --------------------------------------------------

    /// The color its ground goes to, and in which direction: 0 is up, 90 to the right.
    pub fn fade(&self) -> Option<(&str, f64)> {
        let fade = self.own("fade")?;

        Some((fade.get("to")?.as_str()?, fade.get("angle")?.as_f64()?))
    }

    pub fn set_fade(&mut self, fade: Option<(&str, f64)>) {
        match fade {
            Some((to, angle)) => self.set_own("fade", json!({ "to": to, "angle": angle })),
            None if self.fade().is_some() => self.set_own("fade", Value::Null),
            None => {}
        }
    }

    /// The same, ready to be drawn; only what has a ground of its own.
    pub fn fades(&self, dark: bool) -> Option<(u32, f64)> {
        color(&self.background_color)?;

        let (to, angle) = self.fade()?;

        Some((themed(color(to)?, dark), angle))
    }

    // ---- Brushes ---------------------------------------------------------------------------

    pub fn brush(&self) -> Brush {
        let name = self.own("brush").and_then(Value::as_str);

        Brush::ALL
            .into_iter()
            .find(|(_, own)| Some(*own) == name)
            .map_or(Brush::Pen, |(brush, _)| brush)
    }

    pub fn set_brush(&mut self, brush: Brush) {
        match Brush::ALL.into_iter().find(|(own, _)| *own == brush) {
            Some((_, name)) => self.set_own("brush", json!(name)),
            None if self.own("brush").is_some() => self.set_own("brush", Value::Null),
            None => {}
        }
    }

    /// Take from `style` what its kind can have.
    pub fn design_like(&mut self, style: &Element) {
        if self.kind == "freedraw" {
            self.set_brush(style.brush());
        }

        if matches!(
            self.kind.as_str(),
            "rectangle" | "diamond" | "ellipse" | "line"
        ) {
            self.set_fade(style.fade());
        }
    }

    /// How broad the line is that is seen.
    pub fn broad(&self) -> f64 {
        if self.kind == "freedraw" {
            self.brush().broad(self.stroke_width)
        } else {
            self.stroke_width
        }
    }

    /// What its brush leaves, turned; `None` when it is a plain line.
    pub fn dabs(&self) -> Option<Vec<Dab>> {
        let brush = self.brush();

        if self.kind != "freedraw" || brush == Brush::Pen {
            return None;
        }

        let path = self.path();
        let broad = self.broad();
        let line = |path: Vec<At>, width: f64, alpha: f64| Dab {
            path,
            width: Some(width),
            alpha,
        };
        let filled = |run_out: f64, alpha: f64| Dab {
            path: tapered(&path, broad, run_out),
            width: None,
            alpha,
        };
        let mut dabs = match brush {
            // A dot.
            _ if path.len() < 3 => vec![line(
                path,
                broad,
                if brush == Brush::Shade { 0.2 } else { 1. },
            )],
            Brush::Pen => Vec::new(),
            Brush::Ink => vec![filled(broad * 5., 1.)],
            Brush::Paint => vec![filled(broad * 3., 0.88)],
            Brush::Marker => vec![line(smooth(&path, false), broad, 0.38)],
            Brush::Pencil => (0..3)
                .map(|pass| {
                    let path = shaken(&path, 0.7, self.seed + f64::from(pass) * 13.);

                    line(path, broad * 0.55 + 0.25, 0.4)
                })
                .collect(),
            Brush::Shade => {
                let path = smooth(&path, false);

                (1..=7)
                    .map(|ring| line(path.clone(), broad * f64::from(ring) / 7., 0.05))
                    .collect()
            }
        };

        if self.angle != 0. {
            let center = self.center();

            for at in dabs.iter_mut().flat_map(|dab| &mut dab.path) {
                *at = turned(*at, center, self.angle);
            }
        }

        Some(dabs)
    }

    /// Take the trembling out of a line drawn by hand. Both ends stay.
    pub fn steady(&mut self) {
        let mut path = self.path();

        for _ in 0..2 {
            let before = path.clone();

            for (at, three) in before.windows(3).enumerate() {
                let mix = |a: f64, b: f64, c: f64| (a + 2. * b + c) / 4.;

                path[at + 1] = (
                    mix(three[0].0, three[1].0, three[2].0),
                    mix(three[0].1, three[1].1, three[2].1),
                );
            }
        }

        self.set_path(&path);
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::board::{Board, Shot, Tint};

    fn line(kind: &str, path: &[At]) -> Element {
        let mut line = Element {
            kind: kind.to_owned(),
            ..Element::default()
        };

        line.set_path(path);
        line
    }

    fn svg(board: &Board) -> String {
        board
            .to_svg(&Shot {
                tint: Tint::default(),
                paper: None,
                only: &[],
                margin: 0.,
                faces: [""; 3],
                pictures: &|_| None,
                day: &|_| String::new(),
            })
            .unwrap()
    }

    #[test]
    fn a_figure_fills_its_box_and_stays_there() {
        let mut star = line("line", &[(0., 0.), (0., 0.)]);

        star.set_figure(Figure::Star, 5);
        star.fill_box((10., 20., 110., 80.));
        assert!(star.is_ring());
        assert_eq!(star.points.len(), 11);

        let box_of = |element: &Element| {
            let (l, t, r, b) = element.bounds();

            [l, t, r, b].map(|at| at.round() as i32)
        };

        assert_eq!(box_of(&star), [10, 20, 110, 80]);
        star.set_figure(Figure::Gear, 12);
        assert_eq!(star.points.len(), 49);
        assert_eq!(box_of(&star), [10, 20, 110, 80]);
        // Excalidraw's own files know nothing of it.
        assert_eq!(line("line", &[(0., 0.), (9., 9.)]).figure(), None);
    }

    #[test]
    fn only_a_closed_line_has_an_inside() {
        let mut ring = line("line", &[(0., 0.), (90., 0.), (90., 90.), (0., 0.)]);
        let open = line("line", &[(0., 0.), (90., 0.), (90., 90.), (0., 9.)]);

        assert!(ring.is_ring() && !open.is_ring());
        assert!(ring.ground(false).is_none());
        ring.background_color = "#ff0000".to_owned();
        assert!(ring.ground(false).is_some());
        assert!(ring.is_at((60., 30.), 1., false));
        assert!(!ring.is_at((20., 80.), 1., false));
    }

    #[test]
    fn a_ground_goes_from_one_color_to_another() {
        let mut shape = Element {
            kind: "rectangle".to_owned(),
            width: 100.,
            height: 50.,
            background_color: "#3b82f6".to_owned(),
            ..Element::default()
        };

        shape.set_fade(Some(("#3730a3", 180.)));

        let mut board = Board::of(Vec::new());

        board.add(shape);

        // It is still there after it was kept.
        let board = Board::parse(&board.to_text()).unwrap();
        let drawn = svg(&board);

        assert!(
            drawn.contains("linearGradient") && drawn.contains("#3730a3"),
            "{drawn}"
        );
        assert!(drawn.contains("y2=\"50.0\""), "{drawn}");
    }

    #[test]
    fn brushes_are_thin_at_the_ends_and_leave_no_plain_line() {
        let path: Vec<At> = (0..40).map(|at| (f64::from(at) * 4., 0.)).collect();
        let mut ink = line("freedraw", &path);

        assert!(ink.dabs().is_none());
        ink.set_brush(Brush::Ink);

        let dabs = ink.dabs().unwrap();
        let wide = |from: f64, to: f64| {
            let near: Vec<f64> = dabs[0]
                .path
                .iter()
                .filter(|at| at.0 >= from && at.0 <= to)
                .map(|at| at.1.abs())
                .collect();

            near.iter().copied().fold(0., f64::max)
        };

        assert!(wide(0., 1.) < wide(70., 90.) / 2.);

        for brush in [Brush::Pencil, Brush::Marker, Brush::Paint, Brush::Shade] {
            ink.set_brush(brush);
            assert_eq!(ink.brush(), brush);
            assert!(!ink.dabs().unwrap().is_empty());
            assert!(svg(&Board::of(vec![ink.clone()])).contains("<path"));
        }

        ink.set_brush(Brush::Pen);
        assert!(ink.dabs().is_none());
    }

    #[test]
    fn a_steady_line_keeps_its_ends() {
        let mut line = line(
            "freedraw",
            &[(0., 0.), (10., 8.), (20., -8.), (30., 8.), (40., 0.)],
        );

        line.steady();

        let path = line.path();

        assert_eq!((path[0], path[4]), ((0., 0.), (40., 0.)));
        assert!(path[1..4].iter().all(|at| at.1.abs() < 4.));
    }
}

// endregion: --- Tests
