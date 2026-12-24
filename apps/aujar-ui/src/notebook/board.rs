//! An open board: a surface without edges to draw, write and connect things on. The elements,
//! and how they are kept, are [`aujar_vault::notes::board`].

use super::{Notebook, notes::NoteForm};
use crate::{
    text_area::{TextArea, TextAreaEvent},
    theme::rounded_px,
};
use aujar_vault::notes::board::{At, Binding, Board, Element, LINE, STICKY, color, shown};
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, CursorStyle, Entity, Focusable, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point,
    ScrollDelta, ScrollEvent, SharedString, TextAlign, TextRun, Window, canvas, div, fill, font,
    point, prelude::*, px, rgb, rgba, size,
};
use std::{cell::Cell, rc::Rc};

const UNDO: usize = 100;
const ZOOMS: std::ops::RangeInclusive<f64> = 0.1..=8.0;
/// The size of new text, and of a label.
const TEXT: f64 = 20.;
const LABEL: f64 = 16.;
/// How near the mouse must be to a line, and to a corner to stretch by, on screen.
const NEAR: f64 = 7.;
/// How near an arrow must start or end to a shape to hold on to it, on screen.
const REACH: f64 = 16.;
const CORNER: f64 = 8.;
/// The side of a new sticky note.
const NOTE: f64 = 180.;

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
    Eraser,
}

const TOOLS: [(Tool, &str, &str, &str); 11] = [
    (Tool::Hand, "icons/hand.svg", "Move the board", "h"),
    (Tool::Select, "icons/pointer.svg", "Select", "v"),
    (Tool::Rectangle, "icons/square.svg", "Rectangle", "r"),
    (Tool::Diamond, "icons/diamond.svg", "Diamond", "d"),
    (Tool::Ellipse, "icons/ellipse.svg", "Ellipse", "o"),
    (Tool::Arrow, "icons/arrow.svg", "Arrow", "a"),
    (Tool::Line, "icons/line.svg", "Line", "l"),
    (Tool::Draw, "icons/pen.svg", "Draw", "p"),
    (Tool::Text, "icons/type.svg", "Text", "t"),
    (Tool::Sticky, "icons/sticky.svg", "Sticky note", "n"),
    (Tool::Eraser, "icons/eraser.svg", "Eraser", "e"),
];

const STROKES: [&str; 6] = [
    "#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00", "#9c36b5",
];
const GROUNDS: [&str; 6] = [
    "transparent",
    "#ffc9c9",
    "#b2f2bb",
    "#a5d8ff",
    "#ffec99",
    "#eebefa",
];

type Clicked = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App)>;
type Change = Box<dyn Fn(&mut Element)>;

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
        last: At,
        moved: bool,
    },
    Box {
        from: At,
        to: At,
    },
    /// Stretching what is picked by a corner; as it was before.
    Stretch {
        corner: usize,
        around: (f64, f64, f64, f64),
        before: Vec<Element>,
    },
    /// Moving an end of the line picked.
    End {
        last: bool,
    },
    Erase,
}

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
    /// How new things look.
    style: Element,
    undo: Vec<Board>,
    redo: Vec<Board>,
    copied: Vec<Element>,
    space: bool,
    stage: Rc<Cell<Bounds<Pixels>>>,
    touched: bool,
}

impl BoardUi {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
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
            style: Element::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            copied: Vec::new(),
            space: false,
            stage: Rc::default(),
            touched: false,
        })
    }

    /// The text to save, once something was changed. An element without a size yet, or text
    /// without letters, is not kept.
    pub(super) fn text(&self) -> Option<String> {
        self.touched.then(|| self.board.to_text())
    }

    pub(super) fn field(&self) -> Option<Entity<TextArea>> {
        self.typing.as_ref().map(|(_, area)| area.clone())
    }

    pub(super) fn count_text(&self) -> String {
        match self.board.elements.len() {
            0 => "Empty board".to_owned(),
            1 => "1 thing".to_owned(),
            count => format!("{count} things"),
        }
    }

    /// A window position on the board.
    fn at(&self, position: Point<Pixels>) -> At {
        let origin = self.stage.get().origin;

        (
            f64::from(f32::from(position.x - origin.x)) / self.zoom + self.offset.0,
            f64::from(f32::from(position.y - origin.y)) / self.zoom + self.offset.1,
        )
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

    fn middle(&self) -> At {
        let stage = self.stage.get();

        self.at(stage.center())
    }

    /// Bring everything into sight, not larger than it is.
    fn fit(&mut self) {
        let stage = self.stage.get().size;
        let (width, height) = (
            f64::from(f32::from(stage.width)),
            f64::from(f32::from(stage.height)),
        );

        if width < 1. {
            return;
        }

        if let Some((left, top, right, bottom)) = self.board.around(&[]) {
            let room = 80.;
            let zoom = ((width - room) / (right - left).max(1.))
                .min((height - 2. * room) / (bottom - top).max(1.));

            self.zoom = zoom.clamp(*ZOOMS.start(), 1.);
            self.offset = (
                f64::midpoint(left, right) - width / self.zoom / 2.,
                f64::midpoint(top, bottom) - height / self.zoom / 2.,
            );
        } else {
            self.zoom = 1.;
            self.offset = (0., 0.);
        }
    }

    /// The corners to stretch by, or the ends of a single line.
    fn grips(&self) -> Vec<At> {
        if let [only] = self.picked.as_slice()
            && let Some(element) = self.board.get(only)
            && element.is_line()
            && element.kind != "freedraw"
        {
            let path = element.path();

            return path
                .first()
                .into_iter()
                .chain(path.last())
                .copied()
                .collect();
        }

        if self.picked.is_empty() {
            return Vec::new();
        }

        self.board
            .around(&self.picked)
            .map_or_else(Vec::new, |(l, t, r, b)| {
                vec![(l, t), (r, t), (r, b), (l, b)]
            })
    }

    fn grip_at(&self, at: At) -> Option<usize> {
        let near = (CORNER + 3.) / self.zoom;

        self.grips()
            .iter()
            .position(|grip| (grip.0 - at.0).abs() <= near && (grip.1 - at.1).abs() <= near)
    }

    /// The shape an arrow's end at `at` holds on to.
    fn shape_at(&self, at: At) -> Option<String> {
        self.board
            .elements
            .iter()
            .rev()
            .find(|element| element.is_shape() && element.is_at(at, REACH / self.zoom, true))
            .map(|element| element.id.clone())
    }

    fn bind(&mut self, id: &str, last: bool, at: At) {
        let shape = self.shape_at(at).map(|element_id| Binding {
            element_id,
            rest: Default::default(),
        });

        if let Some(element) = self.board.get_mut(id)
            && element.kind == "arrow"
        {
            if last {
                element.end_binding = shape;
            } else {
                element.start_binding = shape;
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

        for element in &mut self.board.elements {
            if self.picked.contains(&element.id)
                || element
                    .container_id
                    .as_ref()
                    .is_some_and(|id| self.picked.contains(id))
            {
                change(element);

                // A label has no ground of its own.
                if element.container_id.is_some() {
                    element.background_color = "transparent".to_owned();
                }
            }
        }
    }
}

/// How wide and high `text` is, at font size `size`.
fn measure(text: &str, size: f64, window: &Window) -> (f64, f64) {
    let style = gpui::font(window.text_style().font_family);
    let widest = text
        .split('\n')
        .map(|line| {
            let run = TextRun {
                len: line.len(),
                font: style.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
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
fn wrapped(text: &str, size: f64, room: f64, window: &Window) -> String {
    let mut out: Vec<String> = Vec::new();

    for line in text.split('\n') {
        let mut current = String::new();

        for word in line.split(' ') {
            let longer = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };

            if !current.is_empty() && measure(&longer, size, window).0 > room {
                out.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = longer;
            }
        }

        out.push(current);
    }

    out.join("\n")
}

/// Where the board's things are on screen.
#[derive(Clone, Copy)]
struct Eye {
    origin: Point<Pixels>,
    offset: At,
    zoom: f64,
}

impl Eye {
    fn see(self, (x, y): At) -> Point<Pixels> {
        self.origin
            + point(
                px(((x - self.offset.0) * self.zoom) as f32),
                px(((y - self.offset.1) * self.zoom) as f32),
            )
    }
}

/// Paint the elements, each with its ink; the one whose text is typed in goes without it.
fn paint(
    elements: &[(Element, Option<u32>)],
    (eye, bounds): (Eye, Bounds<Pixels>),
    typing: Option<&str>,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let zoom = eye.zoom as f32;

    for (element, ink) in elements {
        let (left, top, right, bottom) = element.bounds();
        let seen = Bounds::from_corners(eye.see((left, top)), eye.see((right, bottom)));

        // With some room for thick lines, arrowheads and what is turned.
        if element.angle == 0. && !seen.dilate(px(40.)).intersects(&bounds) {
            continue;
        }

        let alpha = (element.opacity.clamp(0., 100.) * 2.55) as u32;

        if let Some((ground, color)) = element.ground() {
            let points: Vec<Point<Pixels>> = ground.into_iter().map(|at| eye.see(at)).collect();
            let mut path = PathBuilder::fill();

            path.add_polygon(&points, true);

            if let Ok(path) = path.build() {
                window.paint_path(path, rgba((color << 8) | alpha));
            }
        }

        let Some(color) = *ink else {
            continue;
        };
        let color = rgba((color << 8) | alpha);
        let width = px((element.stroke_width as f32 * zoom).max(0.6));

        for chain in element.strokes() {
            if let [only] = chain.as_slice() {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            eye.see(*only) - point(width / 2., width / 2.),
                            size(width, width),
                        ),
                        color,
                    )
                    .corner_radii(width / 2.),
                );
                continue;
            }

            let mut line = PathBuilder::stroke(width);

            if let Some((on, off)) = element.dash() {
                line = line.dash_array(&[px(on as f32 * zoom), px(off as f32 * zoom)]);
            }

            for (index, at) in chain.into_iter().enumerate() {
                if index == 0 {
                    line.move_to(eye.see(at));
                } else {
                    line.line_to(eye.see(at));
                }
            }

            if let Ok(path) = line.build() {
                window.paint_path(path, color);
            }
        }

        if element.text.is_empty() || typing == Some(element.id.as_str()) {
            continue;
        }

        let text_size = px(element.font_size as f32 * zoom);

        // Too small to read.
        if text_size < px(3.) {
            continue;
        }

        let line_height = text_size * LINE as f32;
        let mut at = eye.see((element.x, element.y));
        let wide = px(element.width as f32 * zoom);

        for text in element.text.split('\n') {
            let run = TextRun {
                len: text.len(),
                font: font(window.text_style().font_family),
                color: color.into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(
                SharedString::from(text.to_owned()),
                text_size,
                &[run],
                None,
            );
            let shift = if element.container_id.is_some() {
                (wide - line.width) / 2.
            } else {
                px(0.)
            };
            let _ = line.paint(
                at + point(shift, px(0.)),
                line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );

            at.y += line_height;
        }
    }
}

/// An outline of screen points.
fn paint_box(corners: [Point<Pixels>; 2], color: u32, window: &mut Window) {
    window.paint_quad(gpui::outline(
        Bounds::from_corners(corners[0], corners[1]),
        rgb(color),
        gpui::BorderStyle::Solid,
    ));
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

    // ---- The mouse -------------------------------------------------------------------------

    fn board_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Else the window takes the keyboard back from what is typed in now.
        window.prevent_default();
        self.keep_board_text(window, cx);

        let Some(ui) = self.board_mut() else {
            return;
        };
        let at = ui.at(event.position);
        let near = NEAR / ui.zoom;
        let mut write = None;

        if event.button == MouseButton::Middle || ui.space || ui.tool == Tool::Hand {
            ui.hold = Some(Hold::Pan {
                from: event.position,
                offset: ui.offset,
            });
        } else {
            match ui.tool {
                Tool::Hand => {}
                Tool::Select if event.click_count == 2 => {
                    write = Some(match ui.board.hit(at, near) {
                        Some(id) => Ok(id.to_owned()),
                        None => Err(at),
                    });
                }
                Tool::Select => {
                    if let Some(grip) = ui.grip_at(at) {
                        let line = ui.grips().len() == 2;
                        let around = ui.board.around(&ui.picked);

                        ui.remember();
                        ui.hold = Some(if line {
                            Hold::End { last: grip == 1 }
                        } else {
                            Hold::Stretch {
                                corner: grip,
                                around: around.unwrap_or_default(),
                                before: ui.board.elements.clone(),
                            }
                        });
                    } else if let Some(id) = ui.board.hit(at, near).map(str::to_owned) {
                        let picked = ui.picked.iter().position(|other| *other == id);

                        match (picked, event.modifiers.shift) {
                            (Some(index), true) => {
                                ui.picked.remove(index);
                            }
                            (None, true) => ui.picked.push(id),
                            (None, false) => ui.picked = vec![id],
                            (Some(_), false) => {}
                        }

                        ui.hold = Some(Hold::Move {
                            last: at,
                            moved: false,
                        });
                    } else {
                        if !event.modifiers.shift {
                            ui.picked.clear();
                        }

                        ui.hold = Some(Hold::Box { from: at, to: at });
                    }
                }
                Tool::Eraser => {
                    ui.remember();
                    ui.hold = Some(Hold::Erase);
                }
                Tool::Text => write = Some(Err(at)),
                Tool::Sticky => {
                    ui.remember();

                    let id = ui.board.add(Element {
                        kind: "rectangle".to_owned(),
                        x: at.0 - NOTE / 2.,
                        y: at.1 - NOTE / 2.,
                        width: NOTE,
                        height: NOTE,
                        background_color: STICKY.to_owned(),
                        stroke_color: "transparent".to_owned(),
                        ..Element::default()
                    });

                    ui.picked = vec![id.clone()];
                    write = Some(Ok(id));
                }
                tool => {
                    ui.remember();

                    let kind = match tool {
                        Tool::Rectangle => "rectangle",
                        Tool::Diamond => "diamond",
                        Tool::Ellipse => "ellipse",
                        Tool::Arrow => "arrow",
                        Tool::Line => "line",
                        _ => "freedraw",
                    };
                    let mut element = Element {
                        kind: kind.to_owned(),
                        x: at.0,
                        y: at.1,
                        ..ui.style.clone()
                    };

                    if element.is_line() {
                        element.background_color = "transparent".to_owned();
                        element.set_path(&vec![at; if kind == "freedraw" { 1 } else { 2 }]);
                    }

                    if kind == "arrow" {
                        element.end_arrowhead = Some("arrow".to_owned());
                    }

                    let id = ui.board.add(element);

                    if kind == "arrow" {
                        ui.bind(&id, false, at);
                    }

                    ui.picked = vec![id.clone()];
                    ui.hold = Some(Hold::Make { id, from: at });
                }
            }
        }

        window.focus(&self.focus_handle, cx);

        match write {
            Some(Ok(id)) => self.write_in(&id, window, cx),
            Some(Err(at)) => self.write_at(at, window, cx),
            None => {}
        }

        if self
            .board()
            .is_some_and(|ui| matches!(ui.hold, Some(Hold::Erase)))
        {
            self.rub_out(at);
        }

        cx.notify();
    }

    fn rub_out(&mut self, at: At) {
        if let Some(ui) = self.board_mut()
            && let Some(id) = ui.board.hit(at, NEAR / ui.zoom).map(str::to_owned)
        {
            ui.board.remove(&[id]);
            ui.picked.clear();
        }
    }

    /// The mouse moved somewhere in the window: `true` while it does something on the board.
    pub(super) fn board_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(ui) = self.board_mut().filter(|ui| ui.hold.is_some()) else {
            return false;
        };

        if event.pressed_button.is_none() {
            self.board_up(cx);
            return true;
        }

        let at = ui.at(event.position);
        let straight = event.modifiers.shift;

        match ui.hold.clone() {
            Some(Hold::Pan { from, offset }) => {
                let by = event.position - from;

                ui.offset = (
                    offset.0 - f64::from(f32::from(by.x)) / ui.zoom,
                    offset.1 - f64::from(f32::from(by.y)) / ui.zoom,
                );
            }
            Some(Hold::Make { id, from }) => {
                let least = 1.5 / ui.zoom;

                if let Some(element) = ui.board.get_mut(&id) {
                    match element.kind.as_str() {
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
                        "arrow" | "line" => {
                            element.set_path(&[from, along(from, at, straight)]);
                        }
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
            }
            Some(Hold::Move { last, moved }) => {
                // A click that trembles moves nothing.
                if !moved && (at.0 - last.0).hypot(at.1 - last.1) < 3. / ui.zoom {
                    return true;
                }

                if !moved {
                    ui.remember();
                }

                let picked = ui.picked.clone();

                ui.board.move_by(&picked, at.0 - last.0, at.1 - last.1);
                ui.hold = Some(Hold::Move {
                    last: at,
                    moved: true,
                });
            }
            Some(Hold::Box { from, .. }) => ui.hold = Some(Hold::Box { from, to: at }),
            Some(Hold::Stretch {
                corner,
                around,
                before,
            }) => {
                let to = stretched(around, corner, at, straight);

                ui.board.elements = before;

                let picked = ui.picked.clone();

                ui.board.resize(&picked, around, to);
            }
            Some(Hold::End { last }) => {
                if let Some(id) = ui.picked.first().cloned() {
                    // Free while it is moved; it may hold on again when let go.
                    if let Some(element) = ui.board.get_mut(&id) {
                        let mut path = element.path();
                        let count = path.len();

                        if count >= 2 {
                            let (end, other) = if last {
                                element.end_binding = None;
                                (count - 1, path[count - 2])
                            } else {
                                element.start_binding = None;
                                (0, path[1])
                            };

                            path[end] = along(other, at, straight);
                            element.set_path(&path);
                        }
                    }
                }
            }
            Some(Hold::Erase) => self.rub_out(at),
            None => {}
        }

        cx.notify();
        true
    }

    pub(super) fn board_up(&mut self, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let Some(hold) = ui.hold.take() else {
            return;
        };
        let mut changed = true;

        match hold {
            Hold::Pan { .. } => changed = false,
            Hold::Move { moved, .. } => changed = moved,
            Hold::Box { from, to } => {
                for id in ui.board.within(from, to) {
                    if !ui.picked.contains(&id) {
                        ui.picked.push(id);
                    }
                }

                changed = false;
            }
            Hold::Make { id, .. } => {
                let empty = ui.board.get(&id).is_none_or(|element| {
                    element.kind != "freedraw"
                        && element.width.abs() < 3. / ui.zoom
                        && element.height.abs() < 3. / ui.zoom
                });

                // A click without a drag makes nothing.
                if empty {
                    if let Some(before) = ui.undo.pop() {
                        ui.board = before;
                    }

                    ui.picked.clear();
                    changed = false;
                } else {
                    let end = ui
                        .board
                        .get(&id)
                        .and_then(|element| element.path().last().copied());

                    if let Some(end) = end {
                        ui.bind(&id, true, end);
                        ui.board.tie();
                    }

                    let draws = ui.tool == Tool::Draw;

                    if draws {
                        ui.picked.clear();
                    } else if !ui.locked {
                        ui.tool = Tool::Select;
                    }
                }
            }
            Hold::End { last } => {
                if let Some(id) = ui.picked.first().cloned() {
                    let end = ui.board.get(&id).and_then(|element| {
                        let path = element.path();

                        if last { path.last() } else { path.first() }.copied()
                    });

                    if let Some(end) = end {
                        ui.bind(&id, last, end);
                        ui.board.tie();
                    }
                }
            }
            Hold::Stretch { .. } | Hold::Erase => {}
        }

        if changed {
            self.note_changed(cx);
        }

        cx.notify();
    }

    fn board_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let by = match event.delta {
            ScrollDelta::Pixels(by) => by,
            ScrollDelta::Lines(by) => point(px(by.x * 48.), px(by.y * 48.)),
        };
        let (x, y) = (f64::from(f32::from(by.x)), f64::from(f32::from(by.y)));

        if event.modifiers.control || event.modifiers.platform {
            let around = ui.at(event.position);

            ui.zoom_to(ui.zoom * (y / 240.).exp(), around);
        } else if event.modifiers.shift && x == 0. {
            ui.offset.0 -= y / ui.zoom;
        } else {
            ui.offset.0 -= x / ui.zoom;
            ui.offset.1 -= y / ui.zoom;
        }

        cx.stop_propagation();
        cx.notify();
    }

    // ---- Text ------------------------------------------------------------------------------

    /// Type in an element: a text itself, a shape's label.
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

        if !element.is_shape() {
            return;
        }

        let label = ui.board.label(id).map(|label| label.id.clone());
        let sticky = element.background_color == STICKY;
        let center = element.center();

        ui.remember();

        let label = label.unwrap_or_else(|| {
            let color = if sticky {
                // Dark on yellow in both themes.
                "#1f1f1f".to_owned()
            } else {
                ui.style.stroke_color.clone()
            };

            ui.board.add(Element {
                kind: "text".to_owned(),
                x: center.0,
                y: center.1,
                font_size: LABEL,
                height: LABEL * LINE,
                stroke_color: color,
                container_id: Some(id.to_owned()),
                ..Element::default()
            })
        });

        self.type_text(label, window, cx);
    }

    fn write_at(&mut self, at: At, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };

        ui.remember();

        let id = ui.board.add(Element {
            kind: "text".to_owned(),
            x: at.0,
            y: at.1 - TEXT * LINE / 2.,
            height: TEXT * LINE,
            font_size: TEXT,
            stroke_color: ui.style.stroke_color.clone(),
            opacity: ui.style.opacity,
            ..Element::default()
        });

        self.type_text(id, window, cx);
    }

    fn type_text(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(element) = self.board().and_then(|ui| ui.board.get(&id)) else {
            return;
        };
        let zoom = self.board().map_or(1., |ui| ui.zoom);
        let look = self.look;
        // The words wrapped into a shape are typed as they were.
        let text = element
            .rest
            .get("originalText")
            .and_then(|text| text.as_str())
            .filter(|_| element.container_id.is_some())
            .unwrap_or(&element.text)
            .to_owned();
        let mut style = look.text_style((element.font_size * zoom) as f32, FontWeight::NORMAL, cx);

        style.line_height = px((element.font_size * LINE * zoom) as f32);

        if let Some(color) = self
            .board()
            .and_then(|ui| ui.board.ink_of(element, look.ink))
        {
            style.text = rgb(color).into();
        }

        let area = cx.new(|cx| TextArea::new(text, style, cx).editable(true));

        cx.subscribe_in(&area, window, Self::on_field).detach();
        area.update(cx, |area, cx| area.select_all(cx));
        window.focus(&area.focus_handle(cx), cx);

        if let Some(ui) = self.board_mut() {
            ui.typing = Some((id, area));
        }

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
            let room = ui
                .board
                .get(&id)
                .and_then(|element| element.container_id.as_deref())
                .and_then(|shape| ui.board.get(shape))
                .map(|shape| {
                    // Inside of a diamond and an ellipse there is less room.
                    let part = if shape.kind == "rectangle" { 1. } else { 0.7 };

                    (shape.width.abs() * part - 16.).max(30.)
                });
            let mut high = 0.;
            let mut shape = None;

            if let Some(element) = ui.board.get_mut(&id) {
                let lines = match room {
                    Some(room) => wrapped(&text, element.font_size, room, window),
                    None => text.clone(),
                };

                (element.width, element.height) = measure(&lines, element.font_size, window);
                element.text = lines;
                element.rest.insert("originalText".to_owned(), text.into());
                high = element.height + 16.;
                shape.clone_from(&element.container_id);
            }

            // A shape grows with its label.
            if let Some(shape) = shape.and_then(|id| ui.board.get_mut(&id))
                && shape.height.abs() < high
            {
                shape.height = high;
            }

            ui.board.tie();
        }

        if !ui.locked && matches!(ui.tool, Tool::Text | Tool::Sticky) {
            ui.tool = Tool::Select;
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
        let typing = self
            .board()
            .and_then(|ui| ui.typing.as_ref())
            .is_some_and(|(_, typing)| typing == area);

        if typing && *event == TextAreaEvent::Escape {
            self.keep_board_text(window, cx);
            window.focus(&self.focus_handle, cx);
        }

        if typing {
            cx.notify();
        }

        typing
    }

    // ---- Keys ------------------------------------------------------------------------------

    pub(super) fn board_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Not while a title, a text or a tag is typed.
        if self.board().is_none() || !self.focus_handle.is_focused(window) {
            return false;
        }

        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;
        let Some(ui) = self.board_mut() else {
            return false;
        };

        if modifiers.alt {
            return false;
        }

        let step = if modifiers.shift { 10. } else { 1. };

        match key {
            "z" | "y" if command => self.board_step(modifiers.shift || key == "y", cx),
            "a" if command => {
                ui.picked = ui
                    .board
                    .elements
                    .iter()
                    .filter(|element| element.container_id.is_none())
                    .map(|element| element.id.clone())
                    .collect();
                ui.tool = Tool::Select;
            }
            "c" | "x" if command => self.copy_drawn(key == "x", cx),
            "v" if command => self.paste_drawn(window, cx),
            "d" if command => {
                let copy = ui.board.copy(&ui.picked);

                self.put_drawn(&copy, cx);
            }
            "=" | "+" if command => ui.zoom_to(ui.zoom * 1.25, ui.middle()),
            "-" if command => ui.zoom_to(ui.zoom / 1.25, ui.middle()),
            "0" if command => ui.zoom_to(1., ui.middle()),
            _ if command => return false,
            "delete" | "backspace" => self.drop_drawn(cx),
            "escape" => {
                if ui.picked.is_empty() && ui.tool == Tool::Select {
                    return false;
                }

                ui.picked.clear();
                ui.tool = Tool::Select;
            }
            "enter" => {
                if let [only] = ui.picked.as_slice() {
                    let id = only.clone();

                    self.write_in(&id, window, cx);
                }
            }
            "left" | "right" | "up" | "down" => {
                let by = match key {
                    "left" => (-step, 0.),
                    "right" => (step, 0.),
                    "up" => (0., -step),
                    _ => (0., step),
                };

                if ui.picked.is_empty() {
                    ui.offset.0 += by.0 * 30. / ui.zoom;
                    ui.offset.1 += by.1 * 30. / ui.zoom;
                } else {
                    let picked = ui.picked.clone();

                    ui.remember();
                    ui.board.move_by(&picked, by.0, by.1);
                    self.note_changed(cx);
                }
            }
            "space" => ui.space = true,
            "!" => ui.fit(),
            "1" if modifiers.shift => ui.fit(),
            _ => {
                let Some((tool, _, _, _)) =
                    TOOLS.into_iter().find(|(_, _, _, letter)| *letter == key)
                else {
                    return false;
                };

                ui.tool = tool;

                if tool != Tool::Select {
                    ui.picked.clear();
                }
            }
        }

        cx.notify();
        true
    }

    fn board_step(&mut self, again: bool, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut() else {
            return;
        };
        let (from, to) = if again {
            (&mut ui.redo, &mut ui.undo)
        } else {
            (&mut ui.undo, &mut ui.redo)
        };

        if let Some(board) = from.pop() {
            to.push(std::mem::replace(&mut ui.board, board));
            ui.picked.clear();
            ui.typing = None;
            ui.hold = None;
            self.note_changed(cx);
        }

        cx.notify();
    }

    /// Copy what is picked, as Excalidraw does: it can be pasted there.
    fn copy_drawn(&mut self, cut: bool, cx: &mut Context<Self>) {
        let Some(ui) = self.board_mut().filter(|ui| !ui.picked.is_empty()) else {
            return;
        };

        ui.copied = ui.board.copy(&ui.picked);

        let text = serde_json::json!({
            "type": "excalidraw/clipboard",
            "elements": ui.copied,
        });

        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));

        if cut {
            self.drop_drawn(cx);
        }
    }

    fn paste_drawn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();

        if let Ok(board) = Board::parse(&text)
            && !board.elements.is_empty()
        {
            self.put_drawn(&board.elements, cx);
        } else if !text.trim().is_empty()
            && let Some(at) = self.board().map(BoardUi::middle)
        {
            self.write_at(at, window, cx);

            if let Some(area) = self.board().and_then(BoardUi::field) {
                area.update(cx, |area, cx| area.set_text(text.trim(), cx));
            }

            self.keep_board_text(window, cx);
            window.focus(&self.focus_handle, cx);
        }
    }

    fn put_drawn(&mut self, elements: &[Element], cx: &mut Context<Self>) {
        if elements.is_empty() {
            return;
        }

        if let Some(ui) = self.board_mut() {
            ui.remember();
            ui.picked = ui.board.paste(elements, 16.);
            ui.tool = Tool::Select;
        }

        self.note_changed(cx);
    }

    /// Delete what is picked. Ctrl+Z brings it back.
    fn drop_drawn(&mut self, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut().filter(|ui| !ui.picked.is_empty()) {
            ui.remember();

            let picked = std::mem::take(&mut ui.picked);

            ui.board.remove(&picked);
            self.note_changed(cx);
        }
    }

    fn export_board(&mut self, picture: bool, cx: &mut Context<Self>) {
        let look = self.look;
        let Some(form) = &self.form else {
            return;
        };
        let Some(ui) = self.board() else {
            return;
        };
        let Some(svg) = ui.board.to_svg(look.ink, look.canvas) else {
            self.fail("There is nothing on the board yet");
            cx.notify();
            return;
        };
        let title = form.title.read(cx).text();

        if picture {
            let name = super::notes::file_name(title, "board", "png");

            self.save_as(
                name,
                move || {
                    crate::thumbs::svg_to_png(&svg, 2.0)
                        .ok_or_else(|| "the board could not be made into a picture".to_owned())
                },
                cx,
            );
        } else {
            let name = super::notes::file_name(title, "board", "excalidraw");
            let text = ui.board.to_text();

            self.save_as(name, move || Ok(text.into_bytes()), cx);
        }
    }

    // ---- Drawing ---------------------------------------------------------------------------

    fn tools(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        let buttons: Vec<AnyElement> = TOOLS
            .into_iter()
            .map(|(tool, icon, name, key)| {
                self.icon_button(
                    name,
                    icon,
                    format!("{name}   {}", key.to_uppercase()),
                    ui.tool == tool,
                )
                .size(px(32.))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.keep_board_text(window, cx);

                    if let Some(ui) = this.board_mut() {
                        ui.tool = tool;

                        if tool != Tool::Select {
                            ui.picked.clear();
                        }
                    }

                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }))
                .into_any_element()
            })
            .collect();

        div()
            .absolute()
            .top(px(12.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                self.raised(11.)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(2.))
                    .p(px(4.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        self.icon_button(
                            "tool-lock",
                            "icons/lock.svg",
                            "Keep the tool after drawing",
                            ui.locked,
                        )
                        .size(px(32.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(ui) = this.board_mut() {
                                ui.locked = !ui.locked;
                            }

                            cx.notify();
                        })),
                    )
                    .child(self.separator())
                    .children(buttons),
            )
            .into_any_element()
    }

    fn restyler(change: Change, cx: &Context<Self>) -> Clicked {
        Box::new(
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                if let Some(ui) = this.board_mut() {
                    ui.restyle(&change);

                    if !ui.picked.is_empty() {
                        this.note_changed(cx);
                    }
                }

                cx.notify();
            }),
        )
    }

    /// How the picked things look, or the next one made.
    fn style_panel(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Option<AnyElement> {
        let making = !matches!(
            ui.tool,
            Tool::Hand | Tool::Select | Tool::Eraser | Tool::Sticky
        );

        if ui.picked.is_empty() && !making {
            return None;
        }

        let look = self.look;
        let now = ui
            .picked
            .first()
            .and_then(|id| ui.board.get(id))
            .unwrap_or(&ui.style);
        let swatch = |id: String, name: &'static str, on: bool| {
            let fill = match (name, shown(name, look.ink)) {
                (_, Some(color)) => rgb(color),
                _ => rgba(0),
            };

            rounded_px(div(), 6.)
                .id(SharedString::from(id))
                .size(px(22.))
                .cursor_pointer()
                .p(px(2.))
                .border_1()
                .border_color(if on { rgb(look.accent) } else { rgba(0) })
                .child(
                    rounded_px(div(), 4.)
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(fill)
                        .border_1()
                        .border_color(rgba(look.line2))
                        .when(color(name).is_none(), |this| {
                            this.child(self.icon("icons/x.svg", 10., look.ink3))
                        }),
                )
        };
        let strokes = STROKES.map(|name| {
            swatch(format!("stroke-{name}"), name, now.stroke_color == name).on_click(
                Self::restyler(
                    Box::new(move |element| name.clone_into(&mut element.stroke_color)),
                    cx,
                ),
            )
        });
        let grounds = GROUNDS.map(|name| {
            swatch(format!("ground-{name}"), name, now.background_color == name).on_click(
                Self::restyler(
                    Box::new(move |element| {
                        if element.is_shape() || element.kind.is_empty() {
                            name.clone_into(&mut element.background_color);
                        }
                    }),
                    cx,
                ),
            )
        });
        let widths = [("Thin", 1.), ("Medium", 2.), ("Thick", 4.)].map(|(name, width)| {
            self.chip(name, now.stroke_width == width, name)
                .on_click(Self::restyler(
                    Box::new(move |element| element.stroke_width = width),
                    cx,
                ))
        });
        let dashes = [
            ("Solid", "solid"),
            ("Dashed", "dashed"),
            ("Dotted", "dotted"),
        ]
        .map(|(name, style)| {
            self.chip(name, now.stroke_style == style, name)
                .on_click(Self::restyler(
                    Box::new(move |element| style.clone_into(&mut element.stroke_style)),
                    cx,
                ))
        });
        let rough = [("Exact", 0.), ("Sketchy", 1.), ("Wild", 2.)].map(|(name, rough)| {
            self.chip(name, now.roughness == rough, name)
                .on_click(Self::restyler(
                    Box::new(move |element| element.roughness = rough),
                    cx,
                ))
        });
        let edges = [("Sharp", false), ("Round", true)].map(|(name, round)| {
            self.chip(name, now.roundness.is_some() == round, name)
                .on_click(Self::restyler(
                    Box::new(move |element| {
                        element.roundness = round.then(|| serde_json::json!({ "type": 3 }));
                    }),
                    cx,
                ))
        });
        let opacity = [25., 50., 75., 100.].map(|part: f64| {
            self.chip(
                format!("opacity-{part}"),
                now.opacity == part,
                format!("{part}%"),
            )
            .on_click(Self::restyler(
                Box::new(move |element| element.opacity = part),
                cx,
            ))
        });
        let line = |name: &'static str, choices: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(self.dim(name).text_size(px(11.)))
                .child(div().flex().flex_wrap().gap(px(2.)).children(choices))
        };
        let any = |rows: Vec<gpui::Stateful<gpui::Div>>| -> Vec<AnyElement> {
            rows.into_iter()
                .map(IntoElement::into_any_element)
                .collect()
        };
        let text = now.kind == "text" || ui.tool == Tool::Text;
        let shape =
            now.is_shape() || matches!(ui.tool, Tool::Rectangle | Tool::Diamond | Tool::Ellipse);
        let acts = (!ui.picked.is_empty()).then(|| {
            let front = self
                .icon_button(
                    "to-front",
                    "icons/arrow-up-right.svg",
                    "Bring to the front",
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.stack_drawn(false, cx)));
            let back = self
                .icon_button("to-back", "icons/layers.svg", "Send to the back", false)
                .on_click(cx.listener(|this, _, _, cx| this.stack_drawn(true, cx)));
            let copy = self
                .icon_button(
                    "drawn-copy",
                    "icons/duplicate.svg",
                    "Duplicate   Ctrl+D",
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let copy = this.board().map(|ui| ui.board.copy(&ui.picked));

                    this.put_drawn(&copy.unwrap_or_default(), cx);
                }));
            let drop = self
                .icon_button("drawn-drop", "icons/trash.svg", "Delete   Del", false)
                .on_click(cx.listener(|this, _, _, cx| this.drop_drawn(cx)));

            line("Actions", any(vec![front, back, copy, drop]))
        });

        Some(
            self.raised(11.)
                .id("style-panel")
                .absolute()
                .left(px(12.))
                .top(px(64.))
                .bottom(px(60.))
                .w(px(206.))
                .h_auto()
                .overflow_y_scroll()
                .occlude()
                .flex()
                .flex_col()
                .gap(px(9.))
                .p(px(11.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(line("Stroke", any(strokes.into())))
                .when(shape, |this| {
                    this.child(line("Background", any(grounds.into())))
                })
                .when(!text, |this| {
                    this.child(line("Stroke width", any(widths.into())))
                        .child(line("Stroke style", any(dashes.into())))
                        .child(line("Sloppiness", any(rough.into())))
                })
                .when(shape, |this| this.child(line("Edges", any(edges.into()))))
                .child(line("Opacity", any(opacity.into())))
                .children(acts)
                .into_any_element(),
        )
    }

    fn stack_drawn(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(ui) = self.board_mut() {
            let picked = ui.picked.clone();

            ui.remember();
            ui.board.stack(&picked, back);
        }

        self.note_changed(cx);
    }

    /// The zoom, and undo.
    fn board_corner(&self, ui: &BoardUi, cx: &mut Context<Self>) -> AnyElement {
        type Act = fn(&mut BoardUi);

        let zoom = |id: &'static str,
                    icon: &'static str,
                    tip: &'static str,
                    act: Act,
                    cx: &mut Context<Self>| {
            self.icon_button(id, icon, tip, false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ui) = this.board_mut() {
                        act(ui);
                    }

                    cx.notify();
                }))
        };

        div()
            .absolute()
            .left(px(12.))
            .bottom(px(12.))
            .flex()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                self.raised(9.)
                    .flex()
                    .items_center()
                    .p(px(2.))
                    .child(zoom(
                        "zoom-out",
                        "icons/minus.svg",
                        "Smaller   Ctrl+-",
                        |ui| ui.zoom_to(ui.zoom / 1.25, ui.middle()),
                        cx,
                    ))
                    .child(
                        self.chip("zoom-one", false, format!("{}%", (ui.zoom * 100.).round()))
                            .w(px(48.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ui) = this.board_mut() {
                                    ui.zoom_to(1., ui.middle());
                                }

                                cx.notify();
                            })),
                    )
                    .child(zoom(
                        "zoom-in",
                        "icons/plus.svg",
                        "Larger   Ctrl+=",
                        |ui| ui.zoom_to(ui.zoom * 1.25, ui.middle()),
                        cx,
                    ))
                    .child(zoom(
                        "zoom-fit",
                        "icons/maximize.svg",
                        "Show everything   Shift+1",
                        BoardUi::fit,
                        cx,
                    )),
            )
            .child(
                self.raised(9.)
                    .flex()
                    .p(px(2.))
                    .child(
                        self.icon_button("board-undo", "icons/undo.svg", "Undo   Ctrl+Z", false)
                            .on_click(cx.listener(|this, _, _, cx| this.board_step(false, cx))),
                    )
                    .child(
                        self.icon_button("board-redo", "icons/redo.svg", "Redo   Ctrl+Y", false)
                            .on_click(cx.listener(|this, _, _, cx| this.board_step(true, cx))),
                    ),
            )
            .into_any_element()
    }

    /// The field over the text being typed.
    fn board_field(&self, ui: &BoardUi, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let (id, area) = ui.typing.as_ref()?;
        let element = ui.board.get(id)?;
        let shape = element
            .container_id
            .as_deref()
            .and_then(|id| ui.board.get(id));
        let see = |x: f64, from: f64| px(((x - from) * ui.zoom) as f32);

        Some(match shape {
            Some(shape) => {
                let (left, top, right, bottom) = shape.bounds();

                div()
                    .absolute()
                    .left(see(left, ui.offset.0))
                    .top(see(top, ui.offset.1))
                    .w(px(((right - left) * ui.zoom) as f32))
                    .h(px(((bottom - top) * ui.zoom) as f32))
                    .flex()
                    .items_center()
                    .p(px(8.))
                    .child(area.clone())
                    .into_any_element()
            }
            None => {
                let (width, _) = measure(area.read(cx).text(), element.font_size, window);

                div()
                    .absolute()
                    .left(see(element.x, ui.offset.0))
                    .top(see(element.y, ui.offset.1))
                    .w(px(((width + element.font_size * 2.) * ui.zoom) as f32))
                    .child(area.clone())
                    .into_any_element()
            }
        })
    }

    pub(super) fn board_body(
        &self,
        form: &NoteForm,
        ui: &BoardUi,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let elements: Vec<(Element, Option<u32>)> = ui
            .board
            .elements
            .iter()
            .map(|element| (element.clone(), ui.board.ink_of(element, look.ink)))
            .collect();
        let typing = ui.typing.as_ref().map(|(id, _)| id.clone());
        let (offset, zoom) = (ui.offset, ui.zoom);
        let grips = if ui.typing.is_none() && ui.tool == Tool::Select {
            ui.grips()
        } else {
            Vec::new()
        };
        let marquee = match ui.hold {
            Some(Hold::Box { from, to }) => Some((from, to)),
            _ => None,
        };
        let (stage, placed) = (ui.stage.clone(), ui.placed.clone());
        let this = cx.entity().downgrade();
        let surface = canvas(
            move |bounds, _, cx| {
                stage.set(bounds);

                if !placed.replace(true) {
                    // Now it is known how much room there is.
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |this, cx| {
                            if let Some(ui) = this.board_mut() {
                                ui.fit();
                                cx.notify();
                            }
                        });
                    });
                }
            },
            move |bounds, (), window, cx| {
                let eye = Eye {
                    origin: bounds.origin,
                    offset,
                    zoom,
                };

                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    paint(&elements, (eye, bounds), typing.as_deref(), window, cx);

                    if let [a, _, c, _] = grips.as_slice() {
                        paint_box([eye.see(*a), eye.see(*c)], look.accent, window);
                    }

                    for grip in &grips {
                        let side = px(CORNER as f32);
                        let corner = eye.see(*grip) - point(side / 2., side / 2.);

                        window.paint_quad(gpui::quad(
                            Bounds::new(corner, size(side, side)),
                            px(2.),
                            rgb(look.canvas),
                            px(1.5),
                            rgb(look.accent),
                            gpui::BorderStyle::Solid,
                        ));
                    }

                    if let Some((from, to)) = marquee {
                        let corners = [
                            eye.see((from.0.min(to.0), from.1.min(to.1))),
                            eye.see((from.0.max(to.0), from.1.max(to.1))),
                        ];

                        window.paint_quad(fill(
                            Bounds::from_corners(corners[0], corners[1]),
                            rgba((look.accent << 8) | 0x18),
                        ));
                        paint_box(corners, look.accent, window);
                    }
                });
            },
        );
        let cursor = match (ui.tool, &ui.hold) {
            _ if ui.space => CursorStyle::OpenHand,
            (_, Some(Hold::Pan { .. })) => CursorStyle::ClosedHand,
            (Tool::Hand, _) => CursorStyle::OpenHand,
            (Tool::Select, _) => CursorStyle::Arrow,
            (Tool::Text, _) => CursorStyle::IBeam,
            _ => CursorStyle::Crosshair,
        };
        let empty = ui.board.elements.is_empty() && ui.typing.is_none();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(rgba(look.line))
                    .child(div().flex_1().min_w_0().child(form.title.clone()))
                    .child(
                        self.button("board-png", "Export PNG", false)
                            .on_click(cx.listener(|this, _, _, cx| this.export_board(true, cx))),
                    )
                    .child(
                        self.button("board-file", "Export .excalidraw", false)
                            .on_click(cx.listener(|this, _, _, cx| this.export_board(false, cx))),
                    ),
            )
            .child(
                div()
                    .id("board")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .cursor(cursor)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::board_down))
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::board_down))
                    .on_scroll(cx.listener(|this, event, _, cx| this.board_wheel(event, cx)))
                    .child(surface.absolute().inset_0())
                    .when(empty, |this| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(17.))
                                        .text_color(rgb(look.ink2))
                                        .child("Pick a tool and start drawing"),
                                )
                                .child(self.dim(
                                    "Double-click to write. Scroll to move, Ctrl+scroll to zoom",
                                )),
                        )
                    })
                    .children(self.board_field(ui, window, cx))
                    .children(self.style_panel(ui, cx))
                    .child(self.tools(ui, cx))
                    .child(self.board_corner(ui, cx)),
            )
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

/// The box `around` with one corner (from the top left, clockwise) moved to `at`. `even` keeps
/// its proportions. It never turns over.
fn stretched(
    (left, top, right, bottom): (f64, f64, f64, f64),
    corner: usize,
    at: At,
    even: bool,
) -> (f64, f64, f64, f64) {
    const LEAST: f64 = 4.;

    let (to_right, down) = (matches!(corner, 1 | 2), matches!(corner, 2 | 3));
    let (wide, high) = ((right - left).max(1e-6), (bottom - top).max(1e-6));
    let mut width = if to_right { at.0 - left } else { right - at.0 }.max(LEAST);
    let mut height = if down { at.1 - top } else { bottom - at.1 }.max(LEAST);

    if even {
        let scale = (width / wide).max(height / high);

        width = wide * scale;
        height = high * scale;
    }

    let (left, right) = if to_right {
        (left, left + width)
    } else {
        (right - width, right)
    };
    let (top, bottom) = if down {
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
}

// endregion: --- Tests
