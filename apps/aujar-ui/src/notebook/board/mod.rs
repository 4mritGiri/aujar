//! An open board: a surface without edges to draw, write and connect things on. The elements,
//! and how they are kept, are [`aujar_vault::notes::board`]. This file is what the mouse does;
//! `acts` has the keys and all that can be done, `paint` draws, `panels` has what lies around
//! the board, `dialogs` what is asked over it, `pictures` the pictures and `shelf` the library.

mod acts;
mod combine;
mod dialogs;
mod paint;
mod panels;
mod pictures;
mod retouch;
mod shelf;
mod sums;
mod web;

use super::{Notebook, notes::NoteForm};
use crate::{
    live_page::Mouse,
    support::time::now_secs,
    text_area::{Ghost, TextArea, TextAreaEvent},
    theme::{HAND, MONO, ui_font},
};
use aujar_config::NotesBoard;
use aujar_vault::notes::{
    arrange::{Area, Face, PAD, Side, new_frame, recognized},
    board::{At, Binding, Board, Element, LINE, Tint, is_inside, turned},
    design::{Brush, Figure},
    stock::Item,
};
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, Entity, Focusable, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollDelta, ScrollEvent, SharedString, TextRun,
    Window, div, point, prelude::*, px, rgb,
};
use std::{cell::Cell, cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

const UNDO: usize = 100;
const ZOOMS: std::ops::RangeInclusive<f64> = 0.1..=8.0;
/// The size of new text.
const TEXT: f64 = 20.;
/// How near the mouse must be to a line, and to a corner to stretch by, on screen.
const NEAR: f64 = 7.;
/// How near an arrow must start or end to a shape to hold on to it, on screen.
const REACH: f64 = 16.;
const CORNER: f64 = 8.;
/// Between what is picked and the frame around it, and from there to the handle it is turned by.
const RIM: f64 = 5.;
const TURN: f64 = 20.;
/// The side of a new sticky note.
const NOTE: f64 = 180.;
/// Between the lines of the grid.
const GRID: f64 = 20.;
/// How near something must be to snap in line, on screen.
const SNAP: f64 = 7.;
/// Lines with no more points than this show them when picked.
const FEW: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Hand,
    Select,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Draw,
    Text,
    Sticky,
    /// A polygon, a star or a gear.
    Figure,
    Eraser,
    Frame,
    /// What is drawn by hand becomes the shape it was meant to be.
    Shape,
    Laser,
    Bucket,
    Lasso,
    /// Take a color from the board, for grounds or for lines.
    Pick(bool),
}

impl Tool {
    /// Whether it needs nothing to be picked.
    fn is_making(self) -> bool {
        !matches!(self, Self::Select | Self::Lasso | Self::Pick(_))
    }
}

/// What was pressed to move things, which counts when nothing was moved.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Clicked {
    /// One thing: only that is picked then.
    One(String),
    /// One more, with Shift: all stay picked.
    More,
    /// The empty middle of what is picked: nothing is picked then.
    Empty,
}

/// What the mouse does while it is down.
#[derive(Debug, Clone)]
enum Hold {
    Pan {
        from: Point<Pixels>,
        offset: At,
    },
    /// Making this element.
    Make {
        id: String,
        from: At,
    },
    Move {
        from: At,
        before: Vec<Element>,
        around: Area,
        ids: Vec<String>,
        moved: bool,
        clicked: Clicked,
    },
    Box {
        from: At,
        to: At,
    },
    /// Stretching what is picked by a corner or a side; as it was before.
    Stretch {
        grip: usize,
        around: Area,
        slip: At,
        before: Vec<Element>,
    },
    Turn {
        center: At,
        from: f64,
        before: Vec<Element>,
    },
    /// Moving one point of a line.
    Point {
        at: usize,
    },
    Crop {
        grip: Option<usize>,
        from: At,
        before: Box<Element>,
    },
    Lasso(Vec<At>),
    Opacity,
    Erase,
    Laser,
    /// The mouse is down on a web page.
    Page,
}

/// The menu that is open.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pop {
    Main {
        prefs: bool,
    },
    More,
    /// What can be done with what is under the mouse, there.
    Context(Point<Pixels>),
    /// The colors of lines, of grounds, of the board.
    Stroke,
    Ground,
    Paper,
    /// The color a ground goes to.
    Fade,
    Fonts,
}

/// The dialog that is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sheet {
    Help,
    Palette,
    Export,
    Mermaid,
    Link,
    /// Of a frame.
    Name,
    Embed,
}

/// What is shown at the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shelf {
    Find,
    Library,
}

/// How a picture of the board is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Export {
    paper: bool,
    dark: bool,
    only: bool,
    scale: u8,
}

/// Where the laser pointer was and when, and whether the button went down there.
type Trail = Rc<RefCell<Vec<(At, Instant, bool)>>>;

/// What the bucket fills with as long as no other color was chosen.
const BUCKET: &str = "#ffec99";

pub(super) struct BoardUi {
    board: Board,
    tool: Tool,
    /// The tool stays after something is made.
    locked: bool,
    /// The place in the top left corner, and how large things are.
    offset: At,
    zoom: f64,
    /// The first time it is drawn everything on it is brought into sight.
    placed: Rc<Cell<bool>>,
    picked: Vec<String>,
    hold: Option<Hold>,
    /// The text being typed: of an element, and its field.
    typing: Option<(String, Entity<TextArea>)>,
    /// What the sums in the texts come to, by the text.
    answers: HashMap<String, Vec<Ghost>>,
    /// The texts to measure again before the board is drawn.
    refit: Vec<String>,
    /// How new things look.
    style: Element,
    undo: Vec<Board>,
    redo: Vec<Board>,
    space: bool,
    stage: Rc<Cell<Bounds<Pixels>>>,
    /// Where the mouse was last.
    mouse: Option<Point<Pixels>>,
    touched: bool,
    /// The line whose points are moved.
    points: Option<String>,
    /// The picture being cropped.
    cropping: Option<String>,
    /// The line made click by click; its last point follows the mouse.
    drafting: Option<String>,
    /// What shows that something snapped in line.
    lines: Vec<(At, At)>,
    /// The shape an arrow would hold on to.
    aim: Option<String>,
    trail: Trail,
    /// Whether the background color is only there for the bucket.
    lent: bool,
    pop: Option<Pop>,
    sheet: Option<Sheet>,
    /// The field of what is open, and the row picked under it.
    ask: Option<Entity<TextArea>>,
    row: usize,
    shelf: Option<Shelf>,
    /// The words looked for, what has them, and the one shown.
    needle: Option<Entity<TextArea>>,
    found: Vec<String>,
    found_at: usize,
    stock: Option<Vec<Item>>,
    zen: bool,
    view: bool,
    /// Copied looks: of a thing, and of its words.
    dressed: Option<(Element, Option<Element>)>,
    slider: Rc<Cell<Bounds<Pixels>>>,
    store: pictures::Store,
    pages: web::Pages,
    /// The page that has the mouse and the keys.
    using: Option<String>,
    export: Export,
    /// The typefaces of this computer, once they were asked for.
    fonts: Vec<String>,
}

impl BoardUi {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let mut style = Element {
            roughness: 1.,
            roundness: Some(serde_json::json!({ "type": 3 })),
            font_size: TEXT,
            ..Element::default()
        };

        style.set_face(&Face::Hand);
        style.set_figure(Figure::Star, 5);

        Ok(Self {
            board: Board::parse(text)?,
            tool: Tool::Select,
            locked: false,
            offset: (0., 0.),
            zoom: 1.,
            placed: Rc::default(),
            picked: Vec::new(),
            hold: None,
            typing: None,
            answers: HashMap::new(),
            refit: Vec::new(),
            style,
            undo: Vec::new(),
            redo: Vec::new(),
            space: false,
            stage: Rc::default(),
            mouse: None,
            touched: false,
            points: None,
            cropping: None,
            drafting: None,
            lines: Vec::new(),
            aim: None,
            trail: Trail::default(),
            lent: false,
            pop: None,
            sheet: None,
            ask: None,
            row: 0,
            shelf: None,
            needle: None,
            found: Vec::new(),
            found_at: 0,
            stock: None,
            zen: false,
            view: false,
            dressed: None,
            slider: Rc::default(),
            store: pictures::Store::default(),
            pages: web::Pages::default(),
            using: None,
            export: Export {
                paper: true,
                dark: false,
                only: false,
                scale: 2,
            },
            fonts: Vec::new(),
        })
    }

    /// The text to save, once something was changed.
    pub(super) fn text(&self) -> Option<String> {
        self.touched.then(|| self.board.to_text())
    }

    pub(super) fn fields(&self) -> Vec<Entity<TextArea>> {
        self.typing
            .iter()
            .map(|(_, area)| area)
            .chain(&self.ask)
            .chain(&self.needle)
            .cloned()
            .collect()
    }

    pub(super) fn count_text(&self) -> String {
        let things = self
            .board
            .elements
            .iter()
            .filter(|element| element.container_id.is_none())
            .count();

        match things {
            0 => "Empty board".to_owned(),
            1 => "1 thing".to_owned(),
            count => format!("{count} things"),
        }
    }

    /// Close one thing that is open over the board, or what is being done to a line or a
    /// picture; `false` when there was nothing.
    pub(super) fn close(&mut self) -> bool {
        if self.pop.take().is_some() || self.sheet.take().is_some() {
            self.ask = None;
            return true;
        }

        self.using.take().is_some()
            || self.points.take().is_some()
            || self.cropping.take().is_some()
            || self.finish_line()
            || self.shelf.take().is_some()
            || std::mem::take(&mut self.view)
            || std::mem::take(&mut self.zen)
    }

    /// A window position on the board.
    fn at(&self, position: Point<Pixels>) -> At {
        let origin = self.stage.get().origin;

        (
            f64::from(f32::from(position.x - origin.x)) / self.zoom + self.offset.0,
            f64::from(f32::from(position.y - origin.y)) / self.zoom + self.offset.1,
        )
    }

    /// What is at a place; the name above a frame is the frame too.
    fn hit(&self, at: At) -> Option<String> {
        let named = |frame: &&Element| {
            let (left, top, right, _) = frame.bounds();
            // About as wide as the words are; they are of one size on screen.
            let wide = frame.name().chars().count() as f64 * 7. / self.zoom;

            frame.kind == "frame"
                && !frame.is_locked()
                && (left..=right.min(left + wide)).contains(&at.0)
                && (top - 20. / self.zoom..=top).contains(&at.1)
        };

        self.board
            .hit(at, NEAR / self.zoom)
            .map(str::to_owned)
            .or_else(|| {
                let frame = self.board.elements.iter().rev().find(named)?;

                Some(frame.id.clone())
            })
    }

    fn remember(&mut self) {
        self.undo.push(self.board.clone());

        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }

        self.redo.clear();
        self.touched = true;
    }

    fn zoom_to(&mut self, zoom: f64, around: At) {
        let zoom = zoom.clamp(*ZOOMS.start(), *ZOOMS.end());

        // What is under the mouse stays there.
        self.offset.0 = around.0 - (around.0 - self.offset.0) * self.zoom / zoom;
        self.offset.1 = around.1 - (around.1 - self.offset.1) * self.zoom / zoom;
        self.zoom = zoom;
    }

    fn room(&self) -> At {
        let stage = self.stage.get().size;

        (
            f64::from(f32::from(stage.width)),
            f64::from(f32::from(stage.height)),
        )
    }

    fn middle(&self) -> At {
        self.at(self.stage.get().center())
    }

    /// Bring these into sight, or everything when there are none; not larger than `most`.
    fn fit(&mut self, ids: &[String], most: f64) {
        let (width, height) = self.room();

        if width < 1. {
            return;
        }

        if let Some((left, top, right, bottom)) = self.board.around(ids) {
            let room = 80.;
            let zoom = ((width - room) / (right - left).max(1.))
                .min((height - 2. * room) / (bottom - top).max(1.));

            self.zoom = zoom.clamp(*ZOOMS.start(), most);
            self.offset = (
                f64::midpoint(left, right) - width / self.zoom / 2.,
                f64::midpoint(top, bottom) - height / self.zoom / 2.,
            );
        } else {
            self.zoom = 1.;
            self.offset = (0., 0.);
        }
    }

    /// The only thing picked.
    fn only(&self) -> Option<&Element> {
        match self.picked.as_slice() {
            [only] => self.board.get(only),
            _ => None,
        }
    }

    /// The line whose points are shown.
    fn pointed(&self) -> Option<&Element> {
        self.points
            .as_deref()
            .and_then(|id| self.board.get(id))
            .or_else(|| {
                self.only()
                    .filter(|line| line.kind != "freedraw" && line.points.len() <= FEW)
            })
            .filter(|line| line.is_line() && line.angle == 0. && !line.is_locked())
    }

    /// The frame around what is picked, and how far it is turned.
    fn frame(&self) -> Option<(Area, f64)> {
        if self.picked.is_empty() || self.pointed().is_some() {
            return None;
        }

        let (area, angle) = match self.only() {
            Some(only) => (only.bounds(), only.angle),
            None => (self.board.around(&self.picked)?, 0.),
        };

        Some((grown(area, RIM / self.zoom), angle))
    }

    /// The four corners of the frame, on the board.
    fn corners(&self) -> Option<[At; 4]> {
        let (area, angle) = self.frame()?;
        let center = middle_of(area);

        Some(corners_of(area).map(|at| turned(at, center, angle)))
    }

    /// The handle that turns what is picked.
    fn turner(&self) -> Option<At> {
        let (area, angle) = self.frame()?;
        let center = middle_of(area);

        if self
            .only()
            .is_some_and(|only| only.kind == "frame" || web::is_page(only))
        {
            return None;
        }

        Some(turned((center.0, area.1 - TURN / self.zoom), center, angle))
    }

    /// The corner (0 to 3), or the side (4 to 7: top, right, bottom, left) of `area` at a place.
    fn grip_of(&self, area: Area, at: At) -> Option<usize> {
        let near = (CORNER + 2.) / self.zoom;
        let close = |a: f64, b: f64| (a - b).abs() <= near;

        if let Some(corner) = corners_of(area)
            .iter()
            .position(|corner| close(corner.0, at.0) && close(corner.1, at.1))
        {
            return Some(corner);
        }

        let near = 4. / self.zoom;
        let close = |a: f64, b: f64| (a - b).abs() <= near;
        let across = at.0 > area.0 && at.0 < area.2;
        let down = at.1 > area.1 && at.1 < area.3;

        [
            across && close(at.1, area.1),
            down && close(at.0, area.2),
            across && close(at.1, area.3),
            down && close(at.0, area.0),
        ]
        .iter()
        .position(|is_there| *is_there)
        .map(|side| side + 4)
    }

    /// The point of the line at a place, or the middle between two, where one can be added.
    fn point_at(&self, at: At) -> Option<(usize, bool)> {
        let near = (CORNER + 2.) / self.zoom;
        let close = |point: &At| (point.0 - at.0).hypot(point.1 - at.1) <= near;
        let path = self.pointed()?.path();

        path.iter()
            .position(close)
            .map(|at| (at, false))
            .or_else(|| {
                path.windows(2)
                    .position(|pair| close(&between(pair[0], pair[1])))
                    .map(|at| (at + 1, true))
            })
    }

    /// The shape an arrow's end at `at` holds on to.
    fn shape_at(&self, at: At) -> Option<&Element> {
        self.board
            .elements
            .iter()
            .rev()
            .filter(|element| {
                element.is_shape() || matches!(element.kind.as_str(), "image" | "text")
            })
            .filter(|element| element.container_id.is_none())
            .find(|element| element.is_at(at, REACH / self.zoom, true))
    }

    /// Hold on with an end of an arrow to what is there.
    fn bind(&mut self, id: &str, last: bool, at: At, prefs: NotesBoard, free: bool) {
        let binding = self
            .shape_at(at)
            .filter(|_| prefs.binding && !free)
            .map(|shape| {
                let near = REACH / self.zoom;
                let side = shape
                    .midpoints()
                    .into_iter()
                    .find(|(_, place)| (place.0 - at.0).hypot(place.1 - at.1) <= near)
                    .filter(|_| prefs.midpoints);

                match side {
                    Some((part, _)) => Binding::to(&shape.id).at(part),
                    None => Binding::to(&shape.id),
                }
            });

        if let Some(element) = self.board.get_mut(id)
            && element.kind == "arrow"
        {
            if last {
                element.end_binding = binding;
            } else {
                element.start_binding = binding;
            }
        }
    }

    /// Change how the picked elements look, and those made from now on.
    fn restyle(&mut self, change: impl Fn(&mut Element)) {
        change(&mut self.style);

        if self.picked.is_empty() {
            return;
        }

        self.remember();
        self.change_picked(change);
    }

    fn change_picked(&mut self, change: impl Fn(&mut Element)) {
        for element in &mut self.board.elements {
            let label = element
                .container_id
                .as_ref()
                .is_some_and(|id| self.picked.contains(id));

            if self.picked.contains(&element.id) || label {
                change(element);

                // Words have no ground of their own.
                if element.kind == "text" {
                    element.background_color = "transparent".to_owned();
                }
            }
        }
    }

    /// Measure the words of these again, and break them where the shape ends.
    fn fit_words(&mut self, ids: &[String], window: &Window, cx: &gpui::App) {
        let words: Vec<String> = self
            .board
            .elements
            .iter()
            .filter(|element| {
                element.kind == "text"
                    && (ids.contains(&element.id)
                        || element
                            .container_id
                            .as_ref()
                            .is_some_and(|id| ids.contains(id)))
            })
            .map(|element| element.id.clone())
            .collect();

        if words.is_empty() {
            return;
        }

        for id in words {
            self.fit_text(&id, window, cx);
        }

        self.board.tie();
    }

    fn fit_text(&mut self, id: &str, window: &Window, cx: &gpui::App) {
        let Some(element) = self.board.get(id) else {
            return;
        };
        let room = element
            .container_id
            .as_deref()
            .and_then(|shape| self.board.get(shape))
            .map(|shape| {
                if shape.is_line() {
                    return 240.;
                }

                let (left, _, right, _) = shape.inside();

                (right - left - 2. * PAD).max(20.)
            });
        let family = family(&element.face(), cx);
        let text = match room {
            // With the room its answers need, which are not in it.
            Some(room) => {
                let ghosts = self.answers.get(id).map_or(&[][..], Vec::as_slice);
                let words = sums::woven(words_of(element), ghosts);

                sums::unwoven(&wrapped(&words, element.font_size, room, &family, window))
            }
            None => element.text.clone(),
        };
        let (width, height) = measure(&text, element.font_size, &family, window);
        let shape = element.container_id.clone();

        if let Some(element) = self.board.get_mut(id) {
            // Words of their own stay where they stand.
            if shape.is_none() {
                element.x += match element.text_side() {
                    Side::Start => 0.,
                    Side::Middle => (element.width - width) / 2.,
                    Side::End => element.width - width,
                };
            }

            element.width = width;
            element.height = height;
            element.text = text;
        }

        // A shape grows with its label.
        if let Some(shape) = shape.and_then(|id| self.board.get_mut(&id))
            && !shape.is_line()
        {
            let (_, top, _, bottom) = shape.inside();
            let part = (bottom - top) / shape.height.abs().max(1e-6);
            let least = (height + 2. * PAD) / part.max(0.1);

            if shape.height.abs() < least {
                shape.height = least;
            }
        }
    }

    /// End the line made click by click: without the point under the mouse.
    fn finish_line(&mut self) -> bool {
        let Some(id) = self.drafting.take() else {
            return false;
        };

        self.aim = None;

        if let Some(line) = self.board.get_mut(&id) {
            let mut path = line.path();

            path.pop();

            // A double click puts two in one place.
            while path.len() > 1
                && path
                    .windows(2)
                    .last()
                    .is_some_and(|pair| (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1) < 1.)
            {
                path.pop();
            }

            if path.len() > 1 {
                line.set_path(&path);
                self.board.tie();
            } else {
                if let Some(before) = self.undo.pop() {
                    self.board = before;
                }

                self.picked.clear();
            }
        }

        self.drop_tool();
        true
    }

    /// Back to selecting, unless the tool is kept.
    fn drop_tool(&mut self) {
        if !self.locked {
            self.tool = Tool::Select;
        }
    }

    fn take_tool(&mut self, tool: Tool) {
        self.finish_line();
        self.tool = tool;
        self.points = None;
        self.cropping = None;
        self.aim = None;

        // An empty bucket is of no use: it has a color until another tool is taken.
        if tool == Tool::Bucket && self.style.background_color == "transparent" {
            BUCKET.clone_into(&mut self.style.background_color);
            self.lent = true;
        } else if tool != Tool::Bucket && std::mem::take(&mut self.lent) {
            "transparent".clone_into(&mut self.style.background_color);
        }

        if tool.is_making() {
            self.picked.clear();
        }
    }
}

/// The words as they were typed, not as they were broken to fit.
fn words_of(element: &Element) -> &str {
    element
        .rest
        .get("originalText")
        .and_then(|text| text.as_str())
        .filter(|_| element.container_id.is_some())
        .unwrap_or(&element.text)
}

/// The typeface on this computer.
fn family(face: &Face, cx: &gpui::App) -> SharedString {
    match face {
        Face::Hand => HAND.into(),
        Face::Normal => ui_font(cx).unwrap_or_else(|| "Cantarell".into()),
        Face::Code => MONO.into(),
        Face::Other(name) => name.clone().into(),
    }
}

fn run(text: &str, family: &SharedString, color: gpui::Hsla) -> TextRun {
    TextRun {
        len: text.len(),
        font: gpui::font(family.clone()),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// How wide and high `text` is, at font size `size`.
fn measure(text: &str, size: f64, family: &SharedString, window: &Window) -> At {
    let widest = text
        .split('\n')
        .map(|line| {
            let run = run(line, family, gpui::black());
            let line = window.text_system().shape_line(
                SharedString::from(line.to_owned()),
                px(size as f32),
                &[run],
                None,
            );

            f64::from(f32::from(line.width))
        })
        .fold(0., f64::max);

    (
        widest.max(size / 2.),
        text.split('\n').count() as f64 * size * LINE,
    )
}

/// Break `text` so that no line is wider than `room`.
fn wrapped(text: &str, size: f64, room: f64, family: &SharedString, window: &Window) -> String {
    let mut out: Vec<String> = Vec::new();

    for line in text.split('\n') {
        let mut current = String::new();

        for word in line.split(' ') {
            let longer = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };

            if !current.is_empty()
                && measure(&sums::unmarked(&longer), size, family, window).0 > room
            {
                out.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = longer;
            }
        }

        out.push(current);
    }

    out.join("\n")
}

fn grown(area: Area, by: f64) -> Area {
    (area.0 - by, area.1 - by, area.2 + by, area.3 + by)
}

fn middle_of(area: Area) -> At {
    (f64::midpoint(area.0, area.2), f64::midpoint(area.1, area.3))
}

/// From the top left, clockwise.
fn corners_of((left, top, right, bottom): Area) -> [At; 4] {
    [(left, top), (right, top), (right, bottom), (left, bottom)]
}

fn between(a: At, b: At) -> At {
    (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1))
}

/// The crossing of the grid's lines next to a place.
fn on_grid(at: At) -> At {
    ((at.0 / GRID).round() * GRID, (at.1 / GRID).round() * GRID)
}

impl Notebook {
    pub(super) fn board(&self) -> Option<&BoardUi> {
        match self.form.as_ref()?.data.as_ref()? {
            super::notes::Data::Board(board) => Some(board),
            _ => None,
        }
    }

    pub(super) fn board_mut(&mut self) -> Option<&mut BoardUi> {
        match self.form.as_mut()?.data.as_mut()? {
            super::notes::Data::Board(board) => Some(board),
            _ => None,
        }
    }

    fn tint(&self) -> Tint {
        Tint {
            ink: self.look.ink,
            dark: self.look.dark,
        }
    }

    // ---- The mouse -------------------------------------------------------------------------

    fn board_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Else the window takes the keyboard back from what is typed in now.
        window.prevent_default();

        let typed = self.keep_board_text(window, cx);
        let prefs = self.settings.notes.board;
        let fixed = self.is_fixed();

        window.focus(&self.focus_handle, cx);
        cx.notify();

        let Some(ui) = self.board_mut() else {
            return;
        };
        let at = ui.at(event.position);

        ui.mouse = Some(event.position);

        if ui.pop.take().is_some() {
            ui.ask = None;
        }

        if event.button == MouseButton::Left && ui.using.is_some() {
            let clicks = event.click_count;

            if ui.tell_page(event.position, Mouse::Down { clicks }, event.modifiers) {
                ui.hold = Some(Hold::Page);
                return;
            }

            ui.using = None;
        }

        // On a board that is only looked at too.
        if event.button == MouseButton::Left
            && event.click_count == 2
            && matches!(ui.tool, Tool::Select | Tool::Hand)
            && let Some(id) = ui.hit(at)
            && ui.board.get(&id).is_some_and(web::is_page)
        {
            self.use_page(&id, cx);
            return;
        }

        if event.button == MouseButton::Right {
            ui.open_context(at, event.position);
            return;
        }

        if event.button == MouseButton::Middle
            || ui.space
            || ui.tool == Tool::Hand
            || ((ui.view || fixed) && ui.tool != Tool::Laser)
        {
            ui.hold = Some(Hold::Pan {
                from: event.position,
                offset: ui.offset,
            });
            return;
        }

        let near = NEAR / ui.zoom;
        let on = if prefs.grid && !event.modifiers.control {
            on_grid(at)
        } else {
            at
        };

        match ui.tool {
            Tool::Hand => {}
            Tool::Select => self.select_down(event, at, window, cx),
            Tool::Eraser => {
                ui.remember();
                ui.hold = Some(Hold::Erase);
                self.rub_out(at);
            }
            // The click that ended the last text makes no new one.
            Tool::Text if typed && !ui.locked => ui.tool = Tool::Select,
            Tool::Text => match ui.board.hit(at, near).map(str::to_owned) {
                Some(id)
                    if ui
                        .board
                        .get(&id)
                        .is_some_and(|element| element.is_shape() || element.kind == "text") =>
                {
                    self.write_in(&id, window, cx);
                }
                _ => self.write_at(at, window, cx),
            },
            Tool::Sticky => {
                ui.remember();

                let mut note = Element {
                    x: on.0 - NOTE / 2.,
                    y: on.1 - NOTE / 2.,
                    width: NOTE,
                    height: NOTE,
                    ..ui.style.clone()
                };

                note.make_sticky(now_secs());
                note.stroke_style = "solid".to_owned();

                let id = ui.board.add(note);

                ui.board.settle(std::slice::from_ref(&id));
                ui.picked = vec![id.clone()];
                self.write_in(&id, window, cx);
            }
            Tool::Laser => {
                ui.trail.borrow_mut().push((at, Instant::now(), true));
                ui.hold = Some(Hold::Laser);
            }
            Tool::Lasso => {
                if !event.modifiers.shift {
                    ui.picked.clear();
                }

                ui.hold = Some(Hold::Lasso(vec![at]));
            }
            Tool::Bucket => {
                let ground = ui.style.background_color.clone();
                let shape = ui
                    .board
                    .elements
                    .iter()
                    .rev()
                    .find(|shape| {
                        let filled =
                            shape.is_ring() && shape.rim().is_some_and(|rim| is_inside(at, &rim));

                        !shape.is_locked()
                            && (filled || shape.is_shape() && shape.is_at(at, 0., true))
                    })
                    .map(|shape| shape.id.clone());

                if let Some(id) = shape {
                    ui.remember();

                    if let Some(shape) = ui.board.get_mut(&id) {
                        shape.background_color = ground;
                    }

                    self.note_changed(cx);
                }
            }
            Tool::Pick(ground) => self.pick_color(at, ground, cx),
            tool => ui.start(tool, on, prefs, event),
        }
    }

    fn select_down(
        &mut self,
        event: &MouseDownEvent,
        at: At,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let deep = event.modifiers.control || event.modifiers.platform;

        if let Some(id) = ui.cropping.clone() {
            if let Some(picture) = ui.board.get(&id).cloned() {
                let area = picture.bounds();
                let grip = ui.grip_of(area, at);
                let inside = at.0 > area.0 && at.0 < area.2 && at.1 > area.1 && at.1 < area.3;

                if grip.is_some() || inside {
                    ui.remember();
                    ui.hold = Some(Hold::Crop {
                        grip,
                        from: at,
                        before: Box::new(picture),
                    });
                    return;
                }
            }

            ui.cropping = None;
        }

        // A point of a line.
        if let Some((index, new)) = ui.point_at(at)
            && let Some(mut path) = ui.pointed().map(Element::path)
            && let Some(id) = ui.pointed().map(|line| line.id.clone())
        {
            ui.remember();

            if new {
                path.insert(index, at);

                if let Some(line) = ui.board.get_mut(&id) {
                    line.set_path(&path);
                }
            }

            ui.points = ui.points.take().or_else(|| new.then_some(id));
            ui.hold = Some(Hold::Point { at: index });
            return;
        }

        if event.click_count == 2 {
            match ui.hit(at) {
                Some(id) => self.open_drawn(&id, window, cx),
                // On words inside of an empty shape too.
                None => match ui
                    .board
                    .elements
                    .iter()
                    .rev()
                    .find(|shape| {
                        shape.is_shape() && !shape.is_locked() && shape.is_at(at, 0., true)
                    })
                    .map(|shape| shape.id.clone())
                {
                    Some(id) => self.open_drawn(&id, window, cx),
                    None => self.write_at(at, window, cx),
                },
            }

            return;
        }

        if let Some(turner) = ui.turner()
            && (turner.0 - at.0).hypot(turner.1 - at.1) <= (CORNER + 2.) / ui.zoom
            && let Some((area, _)) = ui.frame()
        {
            let center = middle_of(area);

            ui.remember();
            ui.hold = Some(Hold::Turn {
                center,
                from: (at.1 - center.1).atan2(at.0 - center.0),
                before: ui.board.elements.clone(),
            });
            return;
        }

        if let Some((area, angle)) = ui.frame() {
            let place = turned(at, middle_of(area), -angle);

            if let Some(grip) = ui.grip_of(area, place) {
                let around = grown(area, -RIM / ui.zoom);
                let edge = grip_place(around, grip);

                ui.remember();
                ui.hold = Some(Hold::Stretch {
                    grip,
                    around,
                    slip: (edge.0 - place.0, edge.1 - place.1),
                    before: ui.board.elements.clone(),
                });
                return;
            }
        }

        ui.points = None;

        let hit = ui.hit(at);
        let whole = |ui: &BoardUi, id: String| {
            if deep {
                vec![id]
            } else {
                ui.board.with_groups(&[id])
            }
        };

        if let Some(id) = hit {
            let all = whole(ui, id.clone());

            if event.modifiers.shift {
                if ui.picked.contains(&id) {
                    ui.picked.retain(|other| !all.contains(other));
                    return;
                }

                ui.picked.extend(all);
                ui.hold_move(at, Clicked::More);
                return;
            }

            if !ui.picked.contains(&id) || deep {
                ui.picked = all;
            }

            ui.hold_move(at, Clicked::One(id));
        } else if let Some((area, _)) = ui.frame()
            && !event.modifiers.shift
            && at.0 > area.0
            && at.0 < area.2
            && at.1 > area.1
            && at.1 < area.3
        {
            // What is picked can be moved by its empty middle too.
            ui.hold_move(at, Clicked::Empty);
        } else {
            if !event.modifiers.shift {
                ui.picked.clear();
            }

            ui.hold = Some(Hold::Box { from: at, to: at });
        }
    }

    /// What a double click does.
    fn open_drawn(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let Some(element) = ui.board.get(id) else {
            return;
        };

        match element.kind.as_str() {
            "image" => {
                ui.cropping = (element.angle == 0.).then(|| id.to_owned());
                ui.picked = vec![id.to_owned()];
            }
            "frame" => {
                ui.picked = vec![id.to_owned()];
                self.open_sheet(Sheet::Name, window, cx);
            }
            "freedraw" => {}
            _ if web::is_page(element) => self.use_page(id, cx),
            _ => self.write_in(id, window, cx),
        }

        cx.notify();
    }

    /// Take the color of what is there.
    fn pick_color(&mut self, at: At, ground: bool, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let near = NEAR / ui.zoom;
        let found = ui
            .board
            .elements
            .iter()
            .rev()
            .find(|element| element.is_at(at, near, element.background_color != "transparent"))
            .map(|element| {
                if element.background_color == "transparent" || element.is_line() {
                    element.stroke_color.clone()
                } else {
                    element.background_color.clone()
                }
            });

        ui.tool = Tool::Select;

        if let Some(color) = found.filter(|color| color != "transparent") {
            ui.restyle(|element| {
                if ground {
                    element.background_color.clone_from(&color);
                } else {
                    element.stroke_color.clone_from(&color);
                }
            });

            if !ui.picked.is_empty() {
                self.note_changed(cx);
            }
        }
    }

    fn rub_out(&mut self, at: At) {
        if let Some(ui) = self.board_mut()
            && let Some(id) = ui.hit(at)
        {
            ui.board.remove(&[id]);
            ui.picked.clear();
        }
    }

    /// The mouse moved somewhere in the window: `true` while it does something on the board.
    pub(super) fn board_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let prefs = self.settings.notes.board;
        let Some(ui) = self.board_mut() else {
            return false;
        };

        ui.mouse = Some(event.position);

        if ui.using.is_some() && matches!(ui.hold, None | Some(Hold::Page)) {
            let held = ui.hold.is_some() && event.pressed_button.is_some();

            if ui.tell_page(event.position, Mouse::Move { held }, event.modifiers) && held {
                return true;
            }
        }

        if ui.hold.is_none() {
            return ui.hovered(event, prefs) && {
                cx.notify();
                true
            };
        }

        if event.pressed_button.is_none() {
            self.board_up(cx);
            return true;
        }

        ui.dragged(event, prefs);

        // Words follow the width of their shape.
        if matches!(ui.hold, Some(Hold::Stretch { .. })) {
            let picked = ui.picked.clone();

            ui.fit_words(&picked, window, cx);
        }

        cx.notify();
        true
    }

    pub(super) fn board_up(&mut self, cx: &mut Context<Self>) {
        let prefs = self.settings.notes.board;

        if let Some(ui) = self.board()
            && matches!(ui.hold, Some(Hold::Page))
            && let Some(mouse) = ui.mouse
        {
            ui.tell_page(mouse, Mouse::Up, gpui::Modifiers::default());
        }

        if self.board_mut().is_some_and(|ui| ui.let_go(prefs)) {
            self.note_changed(cx);
        }

        cx.notify();
    }

    fn board_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let mouse = self.settings.notes.board.mouse;
        let Some(ui) = self.board_mut() else {
            return;
        };
        let by = match event.delta {
            ScrollDelta::Pixels(by) => by,
            ScrollDelta::Lines(by) => point(px(by.x * 48.), px(by.y * 48.)),
        };
        let (x, y) = (f64::from(f32::from(by.x)), f64::from(f32::from(by.y)));
        let command = event.modifiers.control || event.modifiers.platform;
        let over_page = Mouse::Wheel { x: -x, y: -y };

        if !command && ui.tell_page(event.position, over_page, event.modifiers) {
            cx.stop_propagation();
            return;
        }

        if event.modifiers.shift && x == 0. {
            ui.offset.0 -= y / ui.zoom;
        } else if command != mouse {
            let around = ui.at(event.position);

            ui.zoom_to(ui.zoom * (y / 240.).exp(), around);
        } else {
            ui.offset.0 -= x / ui.zoom;
            ui.offset.1 -= y / ui.zoom;
        }

        cx.stop_propagation();
        cx.notify();
    }

    // ---- Text ------------------------------------------------------------------------------

    /// Type in an element: a text itself, a shape's or a line's label.
    fn write_in(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let Some(element) = ui.board.get(id) else {
            return;
        };

        if element.kind == "text" {
            let id = element.id.clone();

            ui.remember();
            self.type_text(id, window, cx);
            return;
        }

        if !element.is_shape() && !matches!(element.kind.as_str(), "arrow" | "line") {
            return;
        }

        let label = ui.board.label(id).map(|label| label.id.clone());
        let sticky = element.made().is_some();
        let center = element.center();

        ui.remember();

        let label = label.unwrap_or_else(|| {
            let mut label = Element {
                stroke_color: if sticky {
                    // Dark on yellow, light on brown.
                    "#1e1e1e".to_owned()
                } else {
                    ui.style.stroke_color.clone()
                },
                x: center.0,
                y: center.1,
                container_id: Some(id.to_owned()),
                ..ui.words((0., 0.))
            };

            label.set_text_side(Side::Middle);
            label.set_text_level(Side::Middle);
            ui.board.add(label)
        });

        ui.board.tie();
        self.type_text(label, window, cx);
    }

    fn write_at(&mut self, at: At, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };

        ui.remember();

        let words = ui.words(at);
        let id = ui.board.add(words);

        self.type_text(id, window, cx);
    }

    fn type_text(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board() else {
            return;
        };
        let Some(element) = ui.board.get(&id) else {
            return;
        };
        let look = self.look;
        // The words wrapped into a shape are typed as they were.
        let text = words_of(element).to_owned();
        let mut style =
            look.text_style((element.font_size * ui.zoom) as f32, FontWeight::NORMAL, cx);

        style.font_family = family(&element.face(), cx);
        style.line_height = px((element.font_size * LINE * ui.zoom) as f32);

        if let Some(color) = ui.board.ink_of(element, self.tint()) {
            style.text = rgb(color).into();
        }

        let ink = ui.sum_ink(element, look.rich_ink(), self.tint());
        let area = cx.new(|cx| {
            TextArea::new(text, style, cx)
                .editable(true)
                .hugging(true)
                .sum_ink(ink)
        });

        cx.subscribe_in(&area, window, Self::on_field).detach();
        area.update(cx, |area, cx| area.select_all(cx));
        window.focus(&area.focus_handle(cx), cx);

        if let Some(ui) = self.board_mut() {
            ui.typing = Some((id, area));
        }

        self.work_out(false, cx);
        cx.notify();
    }

    /// Put the typed text on the board; none removes it. `false` when nothing was typed in.
    pub(super) fn keep_board_text(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some((id, area)) = self.board_mut().and_then(|ui| ui.typing.take()) else {
            return false;
        };
        let text = area.read(cx).text().trim_end().to_owned();
        let Some(ui) = self.board_mut() else {
            return false;
        };

        if text.is_empty() {
            ui.board.remove(&[id]);
        } else {
            if let Some(element) = ui.board.get_mut(&id) {
                element.text.clone_from(&text);
                element.rest.insert("originalText".to_owned(), text.into());
            }

            ui.fit_words(std::slice::from_ref(&id), window, cx);

            if ui
                .board
                .get(&id)
                .is_some_and(|words| words.container_id.is_none())
            {
                ui.board.settle(std::slice::from_ref(&id));
                ui.picked = vec![id];
            }
        }

        if matches!(ui.tool, Tool::Text | Tool::Sticky) {
            ui.drop_tool();
        }

        self.note_changed(cx);
        true
    }

    pub(super) fn board_event(
        &mut self,
        area: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ui) = self.board() else {
            return false;
        };
        let typing = ui.typing.as_ref().is_some_and(|(_, typing)| typing == area);

        if typing {
            match event {
                TextAreaEvent::Changed => self.work_out(true, cx),
                TextAreaEvent::Escape => {
                    self.keep_board_text(window, cx);
                    window.focus(&self.focus_handle, cx);
                }
                _ => {}
            }
        } else if ui.ask.as_ref() == Some(area) {
            self.asked(event, window, cx);
        } else if ui.needle.as_ref() == Some(area) {
            self.sought(event, window, cx);
        } else {
            return false;
        }

        cx.notify();
        true
    }

    /// The field over the text being typed.
    fn board_field(&self, ui: &BoardUi, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let (id, area) = ui.typing.as_ref()?;
        let element = ui.board.get(id)?;
        let (wide, high) = sums::field_size(area.read(cx), element, window, cx);
        let shape = element
            .container_id
            .as_deref()
            .and_then(|id| ui.board.get(id))
            .filter(|shape| !shape.is_line());
        let (mut left, mut top, mut right, mut bottom) = match shape {
            Some(shape) => grown(shape.inside(), -PAD),
            None => {
                let (left, top, right, bottom) = element.bounds();
                // The caret needs room at the end.
                let more = element.font_size * 2.;

                match element.text_side() {
                    Side::Start => (left, top, left + wide + more, bottom),
                    Side::Middle => {
                        let center = f64::midpoint(left, right);

                        (
                            center - wide / 2. - more,
                            top,
                            center + wide / 2. + more,
                            bottom,
                        )
                    }
                    Side::End => (right - wide - more, top, right, bottom),
                }
            }
        };

        left = (left - ui.offset.0) * ui.zoom;
        right = (right - ui.offset.0) * ui.zoom;
        top = (top - ui.offset.1) * ui.zoom;
        bottom = ((bottom - ui.offset.1) * ui.zoom).max(top + high * ui.zoom);

        let level = if shape.is_some() {
            element.text_level()
        } else {
            Side::Start
        };

        Some(
            div()
                .absolute()
                .left(px(left as f32))
                .top(px(top as f32))
                .w(px((right - left) as f32))
                .h(px((bottom - top) as f32))
                .flex()
                .map(|this| match element.text_side() {
                    Side::Start => this.justify_start(),
                    Side::Middle => this.justify_center(),
                    Side::End => this.justify_end(),
                })
                .map(|this| match level {
                    Side::Start => this.items_start(),
                    Side::Middle => this.items_center(),
                    Side::End => this.items_end(),
                })
                .child(div().max_w_full().child(area.clone()))
                .into_any_element(),
        )
    }

    pub(super) fn board_body(
        &self,
        form: &NoteForm,
        ui: &BoardUi,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fixed = self.is_fixed();
        let view = ui.view || fixed;
        let cursor = match (ui.tool, &ui.hold) {
            _ if ui.space => CursorStyle::OpenHand,
            (_, Some(Hold::Pan { .. })) => CursorStyle::ClosedHand,
            (Tool::Hand, _) => CursorStyle::OpenHand,
            _ if view && ui.tool != Tool::Laser => CursorStyle::OpenHand,
            (Tool::Select, _) => CursorStyle::Arrow,
            (Tool::Text, _) => CursorStyle::IBeam,
            _ => CursorStyle::Crosshair,
        };
        let empty = ui.board.elements.is_empty() && ui.typing.is_none() && !view;

        self.load_pictures(form, ui, cx);
        self.load_pages(form, ui, window, cx);

        div()
            .id("board")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::board_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::board_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::board_down))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _, _, cx| this.board_up(cx)),
            )
            .on_scroll(cx.listener(|this, event, _, cx| this.board_wheel(event, cx)))
            .on_drop(
                cx.listener(|this, dropped: &gpui::ExternalPaths, window, cx| {
                    let at = this.board().and_then(|ui| Some(ui.at(ui.mouse?)));

                    this.add_pictures(dropped.paths().to_vec(), at, window, cx);
                }),
            )
            .child(self.surface(ui, cx).absolute().inset_0())
            .when(empty, |this| this.child(self.welcome(cx)))
            .children(self.page_parts(ui, cx))
            .children(self.badges(ui, cx))
            .children(self.board_field(ui, window, cx))
            .children(self.around(ui, view, fixed, cx))
            .into_any_element()
    }

    /// Space is let go: the hand goes back.
    pub(super) fn board_key_up(&mut self, key: &str, cx: &mut Context<Self>) {
        if key == "space"
            && let Some(ui) = self.board_mut().filter(|ui| ui.space)
        {
            ui.space = false;
            cx.notify();
        }
    }
}

impl BoardUi {
    /// New words that begin at `at`.
    fn words(&self, at: At) -> Element {
        let mut words = Element {
            kind: "text".to_owned(),
            x: at.0,
            y: at.1 - self.style.font_size * LINE / 2.,
            height: self.style.font_size * LINE,
            font_size: self.style.font_size,
            stroke_color: self.style.stroke_color.clone(),
            opacity: self.style.opacity,
            ..Element::default()
        };

        words.set_face(&self.style.face());
        words.set_text_side(self.style.text_side());
        words
    }

    /// Begin to make something with `tool`.
    fn start(&mut self, tool: Tool, at: At, prefs: NotesBoard, event: &MouseDownEvent) {
        let free = event.modifiers.control;

        // One more point of the line made click by click.
        if let Some(id) = self.drafting.clone() {
            if event.click_count == 2 {
                self.finish_line();
                return;
            }

            if self.close_ring(&id, at) {
                return;
            }

            let end = self.shape_at(at).is_some() && prefs.binding && !free;

            if let Some(line) = self.board.get_mut(&id) {
                let mut path = line.path();

                path.push(at);
                line.set_path(&path);

                // On a shape an arrow ends.
                if line.kind == "arrow" && end {
                    self.bind(&id, true, at, prefs, free);
                    self.finish_line();
                }
            }

            return;
        }

        self.remember();

        let kind = match tool {
            Tool::Rectangle => "rectangle",
            Tool::Diamond => "diamond",
            Tool::Ellipse => "ellipse",
            Tool::Arrow => "arrow",
            Tool::Line | Tool::Figure => "line",
            Tool::Frame => "frame",
            _ => "freedraw",
        };
        let mut element = if tool == Tool::Frame {
            new_frame((at.0, at.1, at.0, at.1))
        } else {
            let mut element = Element {
                kind: kind.to_owned(),
                x: at.0,
                y: at.1,
                font_size: 0.,
                ..self.style.clone()
            };

            element.rest.clear();
            element.design_like(&self.style);

            if tool == Tool::Shape {
                element.set_brush(Brush::Pen);
            }

            if let Some((figure, corners)) = self.style.figure().filter(|_| tool == Tool::Figure) {
                element.set_figure(figure, corners);
                // Its corners are what makes it.
                element.roundness = None;
            }

            element
        };

        if element.is_line() {
            // A closed line has a ground too, once it is closed.
            if kind != "line" {
                element.background_color = "transparent".to_owned();
            }

            element.set_path(&vec![at; if kind == "freedraw" { 1 } else { 2 }]);
        }

        if kind == "arrow" {
            element.end_arrowhead = Some("arrow".to_owned());
        }

        let id = self.board.add(element);

        if kind == "arrow" {
            self.bind(&id, false, at, prefs, free);
        }

        self.picked = vec![id.clone()];
        self.hold = Some(Hold::Make { id, from: at });
    }

    /// End a line made click by click where it began, when that was clicked.
    fn close_ring(&mut self, id: &str, at: At) -> bool {
        let near = (CORNER + 2.) / self.zoom;
        let Some(line) = self.board.get_mut(id).filter(|line| line.kind == "line") else {
            return false;
        };
        let mut path = line.path();

        // Three corners, and the point under the mouse.
        if path.len() < 4 || (path[0].0 - at.0).hypot(path[0].1 - at.1) > near {
            return false;
        }

        path.pop();
        path.push(path[0]);
        line.set_path(&path);
        self.drafting = None;
        self.aim = None;
        self.board.settle(&[id.to_owned()]);
        self.drop_tool();
        true
    }

    fn hold_move(&mut self, at: At, clicked: Clicked) {
        let ids = self.board.with_frames(&self.picked);

        self.hold = Some(Hold::Move {
            from: at,
            before: Vec::new(),
            around: self.board.around(&self.picked).unwrap_or_default(),
            ids,
            moved: false,
            clicked,
        });
    }

    /// The mouse moves with no button down: `true` when that changes something.
    fn hovered(&mut self, event: &MouseMoveEvent, prefs: NotesBoard) -> bool {
        if self.tool != Tool::Arrow && self.drafting.is_none() {
            return self.aim.take().is_some();
        }

        let at = self.at(event.position);
        let aim = self
            .shape_at(at)
            .filter(|_| self.tool == Tool::Arrow && prefs.binding && !event.modifiers.control)
            .map(|shape| shape.id.clone());
        let changed = aim != self.aim;

        self.aim = aim;

        if let Some(line) = self.drafting.clone().and_then(|id| self.board.get_mut(&id)) {
            let mut path = line.path();

            if path.len() > 1 {
                path.pop();
            }

            if let Some(last) = path.last().copied() {
                path.push(along(last, at, event.modifiers.shift));
                line.set_path(&path);
            }

            return true;
        }

        changed
    }

    fn dragged(&mut self, event: &MouseMoveEvent, prefs: NotesBoard) {
        let at = self.at(event.position);
        let straight = event.modifiers.shift;
        let control = event.modifiers.control;
        let on = if prefs.grid && !control {
            on_grid(at)
        } else {
            at
        };

        match self.hold.clone() {
            Some(Hold::Pan { from, offset }) => {
                let by = event.position - from;

                self.offset = (
                    offset.0 - f64::from(f32::from(by.x)) / self.zoom,
                    offset.1 - f64::from(f32::from(by.y)) / self.zoom,
                );
            }
            Some(Hold::Make { id, from }) => {
                self.make(&id, from, if self.is_free(&id) { at } else { on }, straight);
                self.aim_at(&id, at, prefs.binding && !control);
            }
            Some(Hold::Move { .. }) => self.carry(at, event, prefs),
            Some(Hold::Box { from, .. }) => self.hold = Some(Hold::Box { from, to: at }),
            Some(Hold::Stretch {
                grip,
                around,
                slip,
                before,
            }) => self.stretch(grip, around, (at, slip), before, straight),
            Some(Hold::Turn {
                center,
                from,
                before,
            }) => {
                let mut by = (at.1 - center.1).atan2(at.0 - center.0) - from;

                if straight {
                    let step = std::f64::consts::PI / 12.;
                    let start = self.only().map_or(0., |only| {
                        before
                            .iter()
                            .find(|element| element.id == only.id)
                            .map_or(0., |element| element.angle)
                    });

                    by = ((start + by) / step).round() * step - start;
                }

                self.board.elements = before;

                let ids = self.board.with_frames(&self.picked);

                self.board.rotate(&ids, center, by);
            }
            Some(Hold::Point { at: index }) => {
                let Some(id) = self.pointed().map(|line| line.id.clone()) else {
                    return;
                };
                let mut ends = false;

                if let Some(line) = self.board.get_mut(&id) {
                    let mut path = line.path();
                    let count = path.len();

                    // Free while it is moved; it may hold on again when let go.
                    if index == 0 {
                        line.start_binding = None;
                    } else if index + 1 == count {
                        line.end_binding = None;
                    }

                    ends = index == 0 || index + 1 == count;

                    let beside = if index == 0 { 1 } else { index - 1 };

                    let closed = line.is_ring();

                    if let Some(other) = path.get(beside).copied()
                        && let Some(point) = path.get_mut(index)
                    {
                        *point = along(other, on, straight);

                        // Where it is closed two points are one.
                        if closed && (index == 0 || index + 1 == count) {
                            let to = *point;

                            path[0] = to;
                            path[count - 1] = to;
                        }

                        line.set_path(&path);
                    }
                }

                self.aim_at(&id, at, ends && prefs.binding && !control);
            }
            Some(Hold::Crop { grip, from, before }) => self.crop(grip, from, at, &before),
            Some(Hold::Lasso(mut path)) => {
                path.push(at);
                self.hold = Some(Hold::Lasso(path));
            }
            Some(Hold::Opacity) => self.slide(event.position),
            Some(Hold::Erase) => {
                if let Some(id) = self.board.hit(at, NEAR / self.zoom).map(str::to_owned) {
                    self.board.remove(&[id]);
                    self.picked.clear();
                }
            }
            Some(Hold::Laser) => self.trail.borrow_mut().push((at, Instant::now(), false)),
            Some(Hold::Page) | None => {}
        }
    }

    /// Whether what is made is drawn by hand: no grid holds that.
    fn is_free(&self, id: &str) -> bool {
        self.board
            .get(id)
            .is_some_and(|element| element.kind == "freedraw")
    }

    fn aim_at(&mut self, id: &str, at: At, holds: bool) {
        self.aim = self
            .board
            .get(id)
            .filter(|line| holds && line.kind == "arrow")
            .and_then(|_| self.shape_at(at))
            .map(|shape| shape.id.clone());
    }

    fn make(&mut self, id: &str, from: At, at: At, straight: bool) {
        let least = 1.5 / self.zoom;
        let Some(element) = self.board.get_mut(id) else {
            return;
        };

        match element.kind.as_str() {
            "line" if element.figure().is_some() => {
                let (mut w, mut h) = (at.0 - from.0, at.1 - from.1);

                if straight {
                    let side = w.abs().max(h.abs());

                    w = side.copysign(w);
                    h = side.copysign(h);
                }

                let to = (from.0 + w, from.1 + h);

                element.fill_box((
                    from.0.min(to.0),
                    from.1.min(to.1),
                    from.0.max(to.0),
                    from.1.max(to.1),
                ));
            }
            "freedraw" => {
                let mut path = element.path();

                if path
                    .last()
                    .is_none_or(|last| (last.0 - at.0).hypot(last.1 - at.1) > least)
                {
                    path.push(at);
                    element.set_path(&path);
                }
            }
            "arrow" | "line" => element.set_path(&[from, along(from, at, straight)]),
            _ => {
                let (mut w, mut h) = (at.0 - from.0, at.1 - from.1);

                if straight {
                    let side = w.abs().max(h.abs());

                    w = side.copysign(w);
                    h = side.copysign(h);
                }

                element.x = from.0.min(from.0 + w);
                element.y = from.1.min(from.1 + h);
                element.width = w.abs();
                element.height = h.abs();
            }
        }
    }

    /// Move what is picked.
    fn carry(&mut self, at: At, event: &MouseMoveEvent, prefs: NotesBoard) {
        let Some(Hold::Move {
            from,
            mut before,
            around,
            mut ids,
            moved,
            mut clicked,
        }) = self.hold.take()
        else {
            return;
        };
        let mut by = (at.0 - from.0, at.1 - from.1);

        // A click that trembles moves nothing.
        if !moved && by.0.hypot(by.1) < 3. / self.zoom {
            self.hold = Some(Hold::Move {
                from,
                before,
                around,
                ids,
                moved,
                clicked,
            });
            return;
        }

        if !moved {
            self.remember();

            // With Alt a copy is moved, and this one stays.
            if event.modifiers.alt {
                let copy = self.board.copy(&ids);

                ids = self.board.paste(&copy, 0.);
                self.picked.clone_from(&ids);
                clicked = Clicked::Empty;
            }

            // An arrow that is moved lets go of what stays.
            for line in &mut self.board.elements {
                if !ids.contains(&line.id) {
                    continue;
                }

                for binding in [&mut line.start_binding, &mut line.end_binding] {
                    if binding
                        .as_ref()
                        .is_some_and(|binding| !ids.contains(&binding.element_id))
                    {
                        *binding = None;
                    }
                }
            }

            before.clone_from(&self.board.elements);
        }

        if event.modifiers.shift {
            if by.0.abs() > by.1.abs() {
                by.1 = 0.;
            } else {
                by.0 = 0.;
            }
        }

        self.board.elements.clone_from(&before);
        self.lines.clear();

        if prefs.grid && !event.modifiers.control {
            let to = on_grid((around.0 + by.0, around.1 + by.1));

            by = (to.0 - around.0, to.1 - around.1);
        } else if prefs.snap != event.modifiers.control {
            let area = (
                around.0 + by.0,
                around.1 + by.1,
                around.2 + by.0,
                around.3 + by.1,
            );
            let snap = self.board.snap(&ids, area, SNAP / self.zoom);

            by = (by.0 + snap.by.0, by.1 + snap.by.1);
            self.lines = snap.lines;
        }

        self.board.move_by(&ids, by.0, by.1);
        self.hold = Some(Hold::Move {
            from,
            before,
            around,
            ids,
            moved: true,
            clicked,
        });
    }

    fn stretch(
        &mut self,
        grip: usize,
        around: Area,
        (at, slip): (At, At),
        before: Vec<Element>,
        shift: bool,
    ) {
        self.board.elements = before;

        let angle = self.only().map_or(0., |only| only.angle);
        let place = turned(at, middle_of(around), -angle);
        // Words and pictures keep their proportions, a picture not with Shift.
        let words = self
            .picked
            .iter()
            .filter_map(|id| self.board.get(id))
            .all(|element| element.kind == "text");
        let picture = self.only().is_some_and(|only| only.kind == "image");
        let to = stretched(
            around,
            grip,
            (place.0 + slip.0, place.1 + slip.1),
            words || picture != shift,
        );
        let picked = self.picked.clone();

        match picked.as_slice() {
            [only] if angle != 0. => self.board.resize_turned(only, to),
            _ => self.board.resize(&picked, around, to),
        }
    }

    /// Move an edge of the part shown of a picture, or the picture under it.
    fn crop(&mut self, grip: Option<usize>, from: At, at: At, before: &Element) {
        let area = before.bounds();
        let whole = before.uncropped();
        let size = (whole.2 - whole.0, whole.3 - whole.1);
        let Some(dots) = before.file().and_then(|file| self.store.size(file)) else {
            return;
        };
        let (area, whole) = match grip {
            Some(grip) => {
                let to = stretched(area, grip, at, false);

                (
                    (
                        to.0.max(whole.0),
                        to.1.max(whole.1),
                        to.2.min(whole.2),
                        to.3.min(whole.3),
                    ),
                    whole,
                )
            }
            None => {
                let by = (
                    (at.0 - from.0).clamp(area.2 - whole.2, area.0 - whole.0),
                    (at.1 - from.1).clamp(area.3 - whole.3, area.1 - whole.1),
                );

                (
                    area,
                    (
                        whole.0 + by.0,
                        whole.1 + by.1,
                        whole.2 + by.0,
                        whole.3 + by.1,
                    ),
                )
            }
        };

        if let Some(picture) = self.board.get_mut(&before.id) {
            (picture.x, picture.y) = (area.0, area.1);
            (picture.width, picture.height) = (area.2 - area.0, area.3 - area.1);
            picture.set_crop(
                (
                    (area.0 - whole.0) / size.0,
                    (area.1 - whole.1) / size.1,
                    (area.2 - whole.0) / size.0,
                    (area.3 - whole.1) / size.1,
                ),
                dots,
            );
        }
    }

    /// Set how much shows through, from where the mouse is on the slider.
    fn slide(&mut self, position: Point<Pixels>) {
        let slider = self.slider.get();
        let part = (position.x - slider.left()) / slider.size.width.max(px(1.));
        // In steps of five.
        let opacity = (f64::from(part).clamp(0., 1.) * 20.).round() * 5.;

        self.style.opacity = opacity;
        self.change_picked(|element| element.opacity = opacity);
    }

    /// The mouse is let go: `true` when something was changed.
    fn let_go(&mut self, prefs: NotesBoard) -> bool {
        let Some(hold) = self.hold.take() else {
            return false;
        };

        self.lines.clear();
        self.aim = None;

        match hold {
            Hold::Pan { .. } | Hold::Laser | Hold::Page => false,
            Hold::Move {
                moved,
                clicked,
                ids,
                ..
            } => {
                if moved {
                    self.board.settle(&ids);
                    return true;
                }

                match clicked {
                    Clicked::One(id) if self.picked.len() > 1 => {
                        self.picked = self.board.with_groups(&[id]);
                    }
                    Clicked::Empty => self.picked.clear(),
                    Clicked::One(_) | Clicked::More => {}
                }

                false
            }
            Hold::Box { from, to } => {
                let found = self.board.within(from, to, prefs.overlap);

                self.pick_more(&found);
                false
            }
            Hold::Lasso(path) => {
                let found = self.board.lassoed(&path, prefs.overlap);

                self.pick_more(&found);
                self.tool = Tool::Select;
                false
            }
            Hold::Make { id, from } => self.made(&id, from, prefs),
            Hold::Point { at } => {
                let line = self.pointed().map(|line| (line.id.clone(), line.path()));

                if let Some((id, path)) = line
                    && let Some(place) = path.get(at).copied()
                {
                    if at == 0 || at + 1 == path.len() {
                        self.bind(&id, at != 0, place, prefs, false);
                    }

                    self.board.tie();
                }

                true
            }
            Hold::Stretch { .. }
            | Hold::Turn { .. }
            | Hold::Crop { .. }
            | Hold::Opacity
            | Hold::Erase => true,
        }
    }

    fn pick_more(&mut self, found: &[String]) {
        for id in self.board.with_groups(found) {
            if !self.picked.contains(&id) {
                self.picked.push(id);
            }
        }
    }

    /// What was being made is done.
    fn made(&mut self, id: &str, from: At, prefs: NotesBoard) -> bool {
        let Some(element) = self.board.get(id).cloned() else {
            return false;
        };
        let least = 3. / self.zoom;
        let small = element.width.abs() < least && element.height.abs() < least;

        if small && element.figure().is_none() && matches!(element.kind.as_str(), "arrow" | "line")
        {
            // A click begins a line made click by click.
            if let Some(line) = self.board.get_mut(id) {
                line.set_path(&[from, from]);
            }

            self.drafting = Some(id.to_owned());
            return false;
        }

        // A click without a drag makes nothing else; a dot can be drawn.
        if small && (element.kind != "freedraw" || self.tool == Tool::Shape) {
            if let Some(before) = self.undo.pop() {
                self.board = before;
            }

            self.picked.clear();
            return false;
        }

        match self.tool {
            Tool::Draw => {
                if let Some(line) = self.board.get_mut(id) {
                    line.steady();
                }

                self.board.settle(std::slice::from_ref(&element.id));
                self.picked.clear();
                return true;
            }
            Tool::Shape => {
                if let Some(meant) = recognized(&element.path())
                    && let Some(drawn) = self.board.get_mut(id)
                {
                    let style = self.style.clone();

                    drawn.kind = meant.kind;

                    if meant.points.is_empty() {
                        drawn.points.clear();
                        drawn.background_color = style.background_color;
                    } else {
                        drawn.points = meant.points;
                    }

                    (drawn.x, drawn.y) = (meant.x, meant.y);
                    (drawn.width, drawn.height) = (meant.width, meant.height);
                }

                self.board.settle(std::slice::from_ref(&element.id));
                self.picked.clear();
                return true;
            }
            Tool::Frame => {
                let (left, top, right, bottom) = element.bounds();
                let inside = self.board.within((left, top), (right, bottom), false);

                // Under what is in it.
                self.board.stack(std::slice::from_ref(&element.id), true);
                self.board.settle(&inside);
            }
            _ => {
                if let Some(end) = element.path().last().copied() {
                    self.bind(id, true, end, prefs, false);
                    self.board.tie();
                }

                self.board.settle(std::slice::from_ref(&element.id));
            }
        }

        self.drop_tool();
        true
    }
}

/// `to`, or with `straight` the point near it in one of eight directions from `from`.
fn along(from: At, to: At, straight: bool) -> At {
    if !straight {
        return to;
    }

    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let step = std::f64::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    let length = dx.hypot(dy);

    (from.0 + angle.cos() * length, from.1 + angle.sin() * length)
}

/// Where a corner (0 to 3) or the middle of a side (4 to 7) is.
fn grip_place(area: Area, grip: usize) -> At {
    let corners = corners_of(area);

    match grip {
        0..=3 => corners[grip],
        _ => between(corners[(grip - 4) % 4], corners[(grip - 3) % 4]),
    }
}

/// The box `around` with one corner or side moved to `at`. `even` keeps its proportions. It
/// never turns over.
fn stretched((left, top, right, bottom): Area, grip: usize, at: At, even: bool) -> Area {
    const LEAST: f64 = 4.;

    let (to_right, down) = (matches!(grip, 1 | 2 | 5), matches!(grip, 2 | 3 | 6));
    let (across, along) = (!matches!(grip, 4 | 6), !matches!(grip, 5 | 7));
    let (wide, high) = ((right - left).max(1e-6), (bottom - top).max(1e-6));
    let mut width = if to_right { at.0 - left } else { right - at.0 }.max(LEAST);
    let mut height = if down { at.1 - top } else { bottom - at.1 }.max(LEAST);

    if !across {
        width = wide;
    }

    if !along {
        height = high;
    }

    if even {
        let scale = match (across, along) {
            (true, true) => (width / wide).max(height / high),
            (true, false) => width / wide,
            _ => height / high,
        };

        width = wide * scale;
        height = high * scale;
    }

    let (left, right) = if to_right || !across {
        (left, left + width)
    } else {
        (right - width, right)
    };
    let (top, bottom) = if down || !along {
        (top, top + height)
    } else {
        (bottom - height, bottom)
    };

    (left, top, right, bottom)
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_stretches_and_never_turns_over() {
        let around = (0., 0., 100., 50.);

        assert_eq!(
            stretched(around, 2, (200., 80.), false),
            (0., 0., 200., 80.)
        );
        assert_eq!(
            stretched(around, 0, (50., 25.), false),
            (50., 25., 100., 50.)
        );
        assert_eq!(
            stretched(around, 2, (200., 60.), true),
            (0., 0., 200., 100.)
        );
        assert_eq!(
            stretched(around, 0, (500., 25.), false),
            (96., 25., 100., 50.)
        );
    }

    #[test]
    fn a_side_stretches_one_way() {
        let around = (0., 0., 100., 50.);

        assert_eq!(
            stretched(around, 5, (150., 900.), false),
            (0., 0., 150., 50.)
        );
        assert_eq!(
            stretched(around, 4, (900., -10.), false),
            (0., -10., 100., 50.)
        );
        assert_eq!(grip_place(around, 7), (0., 25.));
        assert_eq!(grip_place(around, 5), (100., 25.));
    }

    #[test]
    fn straight_lines_go_in_eight_directions() {
        let (x, y) = along((0., 0.), (10., 1.), true);

        assert!(y.abs() < 1e-9 && x > 10.);
        assert_eq!(along((0., 0.), (10., 1.), false), (10., 1.));
    }

    #[test]
    fn zooming_keeps_what_is_under_the_mouse() {
        let mut ui = BoardUi::parse("").unwrap();

        ui.zoom_to(2., (100., 40.));
        assert_eq!(ui.offset, (50., 20.));
        ui.zoom_to(100., (0., 0.));
        assert_eq!(ui.zoom, 8.);
    }

    #[test]
    fn a_line_of_clicks_ends_without_the_point_under_the_mouse() {
        let mut ui = BoardUi::parse("").unwrap();
        let line = |path: &[At]| {
            let mut line = Element {
                kind: "line".to_owned(),
                ..Element::default()
            };

            line.set_path(path);
            line
        };

        ui.remember();
        let id = ui
            .board
            .add(line(&[(0., 0.), (50., 0.), (50., 0.), (70., 9.)]));

        ui.drafting = Some(id.clone());
        assert!(ui.finish_line());
        assert_eq!(
            ui.board.get(&id).map(Element::path),
            Some(vec![(0., 0.), (50., 0.)])
        );

        // One click only: there is no line.
        ui.remember();
        ui.drafting = Some(ui.board.add(line(&[(0., 0.), (9., 9.)])));
        assert!(ui.finish_line());
        assert_eq!(ui.board.elements.len(), 1);
        assert!(!ui.finish_line());
    }

    #[test]
    fn a_shift_click_keeps_what_was_picked() {
        let mut ui = BoardUi::parse("").unwrap();
        let picked = [0., 90.].map(|x| {
            ui.board.add(Element {
                kind: "rectangle".to_owned(),
                x,
                width: 50.,
                height: 50.,
                ..Element::default()
            })
        });
        let mut click = |clicked| {
            ui.picked = picked.to_vec();
            ui.hold_move((0., 0.), clicked);
            assert!(!ui.let_go(NotesBoard::default()));
            ui.picked.clone()
        };

        assert_eq!(click(Clicked::More), picked);
        assert_eq!(click(Clicked::One(picked[1].clone())), picked[1..]);
        assert!(click(Clicked::Empty).is_empty());
    }
}

// endregion: --- Tests
