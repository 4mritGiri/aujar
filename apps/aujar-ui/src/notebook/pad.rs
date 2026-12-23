//! The sketch pad in a note: pen, highlighter, eraser, shapes, arrows and text.

use super::{Grab, Notebook};
use crate::text_area::TextArea;
use aujar_vault::notes::sketch::{At, HEIGHTS, Shape, Sketch, Tool};
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, Entity, Focusable, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point, SharedString, Window, canvas, div,
    fill, point, prelude::*, px, rgb, rgba, size,
};
use std::{cell::Cell, rc::Rc};

const UNDO: usize = 60;
/// Small, medium and large.
const SIZES: [(&str, u16); 3] = [("S", 6), ("M", 14), ("L", 28)];
const COLORS: [(&str, Option<u32>); 5] = [
    ("Ink", None),
    ("Blue", Some(0x4f8cff)),
    ("Green", Some(0x10b981)),
    ("Amber", Some(0xf59e0b)),
    ("Red", Some(0xef4444)),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    Draw(Tool),
    Eraser,
}

const TOOLS: [(Hold, &str, &str); 9] = [
    (Hold::Draw(Tool::Pen), "icons/pen.svg", "Pen"),
    (
        Hold::Draw(Tool::Highlighter),
        "icons/highlighter.svg",
        "Highlighter",
    ),
    (Hold::Eraser, "icons/eraser.svg", "Eraser"),
    (Hold::Draw(Tool::Rect), "icons/square.svg", "Rectangle"),
    (Hold::Draw(Tool::Ellipse), "icons/ellipse.svg", "Ellipse"),
    (Hold::Draw(Tool::Diamond), "icons/diamond.svg", "Diamond"),
    (Hold::Draw(Tool::Arrow), "icons/arrow-up-right.svg", "Arrow"),
    (Hold::Draw(Tool::Line), "icons/line.svg", "Line"),
    (Hold::Draw(Tool::Text), "icons/type.svg", "Text"),
];

/// The open pad. The drawing itself is in the note.
pub(super) struct Pad {
    hold: Hold,
    color: Option<u32>,
    size: u16,
    undo: Vec<Vec<Shape>>,
    redo: Vec<Vec<Shape>>,
    /// The button is down.
    drawing: bool,
    cursor: Option<Point<Pixels>>,
    /// A text being typed onto the drawing.
    typing: Option<(At, Entity<TextArea>)>,
    /// Where the drawing was last painted.
    stage: Rc<Cell<Bounds<Pixels>>>,
}

impl Pad {
    pub(super) fn new() -> Self {
        Self {
            hold: Hold::Draw(Tool::Pen),
            color: None,
            size: 14,
            undo: Vec::new(),
            redo: Vec::new(),
            drawing: false,
            cursor: None,
            typing: None,
            stage: Rc::default(),
        }
    }

    pub(super) fn is_typing_in(&self, area: &Entity<TextArea>) -> bool {
        self.typing.as_ref().is_some_and(|(_, typed)| typed == area)
    }

    /// The text being typed.
    pub(super) fn field(&self) -> Option<Entity<TextArea>> {
        self.typing.as_ref().map(|(_, area)| area.clone())
    }

    pub(super) fn width(&self) -> u32 {
        (f32::from(self.stage.get().size.width).round() as u32).max(320)
    }

    fn remember(&mut self, shapes: &[Shape]) {
        self.undo.push(shapes.to_vec());
        self.redo.clear();

        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
    }

    /// A position in the window as one on the drawing.
    fn at(&self, position: Point<Pixels>) -> At {
        let stage = self.stage.get();
        let tenth = |length: Pixels, most: Pixels| {
            (f32::from(length.clamp(px(0.), most)) * 10.0).round() as i32
        };

        (
            tenth(position.x - stage.left(), stage.size.width),
            tenth(position.y - stage.top(), stage.size.height),
        )
    }

    /// The eraser's radius in tenths of a pixel.
    fn rubber(&self) -> i32 {
        i32::from(self.size) * 7
    }

    /// The line's width in tenths of a pixel.
    fn width_of(&self, tool: Tool) -> u16 {
        match tool {
            Tool::Pen => (self.size * 10 / 4).max(20),
            Tool::Highlighter => (self.size * 15).max(140),
            _ => (self.size * 10 / 4).max(18),
        }
    }
}

/// Paint `shapes` into `bounds`. Texts are elements of their own ([`Notebook::words`]).
fn paint(shapes: &[Shape], bounds: Bounds<Pixels>, ink: u32, window: &mut Window) {
    for shape in shapes {
        let color = shape.color.unwrap_or(ink);
        let alpha = if shape.tool == Tool::Highlighter {
            0x47
        } else {
            0xff
        };
        let width = px(f32::from(shape.width) / 10.0);

        for chain in shape.chains() {
            let place = |(x, y): (f64, f64)| {
                bounds.origin + point(px(x as f32 / 10.0), px(y as f32 / 10.0))
            };

            // A dot: a click without a stroke.
            if let [only] = chain.as_slice() {
                let corner = place(*only) - point(width / 2., width / 2.);

                window.paint_quad(
                    fill(
                        Bounds::new(corner, size(width, width)),
                        rgba((color << 8) | alpha),
                    )
                    .corner_radii(width / 2.),
                );
                continue;
            }

            let mut line = PathBuilder::stroke(width);

            for (index, point) in chain.into_iter().enumerate() {
                if index == 0 {
                    line.move_to(place(point));
                } else {
                    line.line_to(place(point));
                }
            }

            if let Ok(path) = line.build() {
                window.paint_path(path, rgba((color << 8) | alpha));
            }
        }
    }
}

impl Notebook {
    fn sketch(&self) -> Option<&Sketch> {
        self.form.as_ref()?.note.sketch.as_ref()
    }

    pub(super) fn toggle_pad(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };

        if form.pad.take().is_none() {
            form.pad = Some(Pad::new());
        } else if form.note.sketch.as_ref().is_some_and(Sketch::is_empty) {
            form.note.sketch = None;
        }

        cx.notify();
    }

    /// Change the drawing; `step` makes it one undo step.
    fn draw(&mut self, step: bool, change: impl FnOnce(&mut Pad, &mut Sketch)) {
        if let Some(form) = self.form.as_mut()
            && let Some(pad) = form.pad.as_mut()
        {
            let sketch = form.note.sketch.get_or_insert_default();

            if step {
                pad.remember(&sketch.shapes);
            }

            change(pad, sketch);
        }
    }

    fn pen_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.keep_words(cx);

        let Some(pad) = self.form.as_ref().and_then(|form| form.pad.as_ref()) else {
            return;
        };
        let at = pad.at(event.position);

        match pad.hold {
            Hold::Draw(Tool::Text) => {
                let area = self.field("", "Type\u{2026}", false, window, cx);

                window.focus(&area.focus_handle(cx), cx);

                if let Some(pad) = self.form.as_mut().and_then(|form| form.pad.as_mut()) {
                    pad.typing = Some((at, area));
                }
            }
            Hold::Draw(tool) => {
                let shape = Shape {
                    tool,
                    color: pad
                        .color
                        .or((tool == Tool::Highlighter).then_some(0xf59e0b)),
                    width: pad.width_of(tool),
                    points: vec![at],
                    text: String::new(),
                };

                window.focus(&self.focus_handle, cx);
                self.draw(true, |pad, sketch| {
                    pad.drawing = true;
                    sketch.shapes.push(shape);
                });
            }
            Hold::Eraser => self.draw(true, |pad, sketch| {
                pad.drawing = true;
                sketch.erase(at, pad.rubber());
            }),
        }

        cx.notify();
    }

    /// The mouse moved somewhere in the window. `true` while drawing.
    pub(super) fn pen_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(pad) = self.form.as_mut().and_then(|form| form.pad.as_mut()) else {
            return false;
        };
        let over = pad.stage.get().contains(&event.position);
        let before = pad.cursor;

        pad.cursor = (over && pad.hold == Hold::Eraser).then_some(event.position);

        if pad.cursor != before {
            cx.notify();
        }

        if !pad.drawing {
            return false;
        }

        if event.pressed_button != Some(MouseButton::Left) {
            self.pen_up(cx);
            return false;
        }

        let at = pad.at(event.position);

        self.draw(false, |pad, sketch| {
            let Hold::Draw(tool) = pad.hold else {
                sketch.erase(at, pad.rubber());
                return;
            };
            let Some(shape) = sketch.shapes.last_mut() else {
                return;
            };

            if matches!(tool, Tool::Pen | Tool::Highlighter) {
                // A pixel apart is close enough.
                let far = shape
                    .points
                    .last()
                    .is_none_or(|last| (last.0 - at.0).abs() + (last.1 - at.1).abs() >= 10);

                if far {
                    shape.points.push(at);
                }
            } else {
                shape.points.truncate(1);
                shape.points.push(at);
            }
        });
        cx.notify();
        true
    }

    pub(super) fn pen_up(&mut self, cx: &mut Context<Self>) {
        let mut done = false;

        if let Some(form) = self.form.as_mut()
            && let Some(pad) = form.pad.as_mut()
            && std::mem::take(&mut pad.drawing)
        {
            done = true;

            // A shape needs both corners; a click makes none.
            if let Some(sketch) = form.note.sketch.as_mut()
                && sketch.shapes.last().is_some_and(|shape| {
                    shape.points.len() < 2
                        && !matches!(shape.tool, Tool::Pen | Tool::Highlighter | Tool::Text)
                })
            {
                sketch.shapes.pop();
                pad.undo.pop();
            }
        }

        if done {
            self.note_changed(cx);
        }
    }

    /// Put the text being typed on the drawing.
    pub(super) fn keep_words(&mut self, cx: &mut Context<Self>) {
        let Some((at, area)) = self
            .form
            .as_mut()
            .and_then(|form| form.pad.as_mut())
            .and_then(|pad| pad.typing.take())
        else {
            return;
        };
        let text = area.read(cx).text().trim().to_owned();

        if !text.is_empty() {
            self.draw(true, |pad, sketch| {
                sketch.shapes.push(Shape {
                    tool: Tool::Text,
                    color: pad.color,
                    width: 0,
                    points: vec![at],
                    text,
                });
            });
            self.note_changed(cx);
        }

        cx.notify();
    }

    /// Esc while typing on the drawing: `false` when nothing was being typed.
    pub(super) fn drop_words(&mut self) -> bool {
        self.form
            .as_mut()
            .and_then(|form| form.pad.as_mut())
            .is_some_and(|pad| pad.typing.take().is_some())
    }

    pub(super) fn pad_step(&mut self, again: bool, cx: &mut Context<Self>) {
        self.draw(false, |pad, sketch| {
            let (from, to) = if again {
                (&mut pad.redo, &mut pad.undo)
            } else {
                (&mut pad.undo, &mut pad.redo)
            };

            if let Some(shapes) = from.pop() {
                to.push(std::mem::replace(&mut sketch.shapes, shapes));
            }
        });
        self.note_changed(cx);
    }

    pub(super) fn set_pad_height(&mut self, height: f32) {
        self.draw(false, |_, sketch| {
            sketch.height =
                height.clamp(f32::from(*HEIGHTS.start()), f32::from(*HEIGHTS.end())) as u16;
        });
    }

    /// Shrink the pad, or make it large again.
    fn next_pad_height(&mut self, cx: &mut Context<Self>) {
        let height = match self.sketch().cloned().unwrap_or_default().height {
            0..=150 => 240.,
            151..=379 => 420.,
            _ => 140.,
        };

        self.set_pad_height(height);
        self.note_changed(cx);
    }

    fn export_png(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let (Some(sketch), Some(pad)) = (form.note.sketch.as_ref(), form.pad.as_ref()) else {
            return;
        };

        if sketch.is_empty() {
            self.fail("There is nothing drawn yet");
            cx.notify();
            return;
        }

        let svg = sketch.to_svg(pad.width(), self.look.ink, self.look.canvas);
        let name = super::notes::file_name(form.title.read(cx).text(), "sketch", "png");

        self.save_as(
            name,
            move || {
                crate::thumbs::svg_to_png(&svg, 2.0)
                    .ok_or_else(|| "the drawing could not be made into a picture".to_owned())
            },
            cx,
        );
    }

    /// The drawing: lines painted, texts placed over them.
    fn drawing(&self, sketch: &Sketch, stage: Option<Rc<Cell<Bounds<Pixels>>>>) -> gpui::Div {
        let look = self.look;
        let shapes = sketch.shapes.clone();
        let words: Vec<AnyElement> = sketch
            .shapes
            .iter()
            .filter(|shape| shape.tool == Tool::Text)
            .filter_map(|shape| {
                let (x, y) = *shape.points.first()?;

                Some(
                    div()
                        .absolute()
                        .left(px(x as f32 / 10.0))
                        .top(px(y as f32 / 10.0 - 10.0))
                        .whitespace_nowrap()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(shape.color.unwrap_or(look.ink)))
                        .child(shape.text.clone())
                        .into_any_element(),
                )
            })
            .collect();

        div()
            .relative()
            .w_full()
            .h(px(f32::from(sketch.height)))
            .overflow_hidden()
            .child(
                canvas(
                    move |bounds, _, _| {
                        if let Some(stage) = stage {
                            stage.set(bounds);
                        }
                    },
                    move |bounds, (), window, _| {
                        super::paint_dots(bounds, 18., look.ink3, window);
                        paint(&shapes, bounds, look.ink, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(words)
    }

    /// The closed drawing in the note: a click opens the pad.
    pub(super) fn sketch_preview(&self, sketch: &Sketch, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;

        crate::theme::rounded_px(div(), 12.)
            .id("sketch-preview")
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(rgba(look.line2))
            .bg(rgba(look.fill))
            .cursor_pointer()
            .hover(move |style| style.border_color(rgb(look.accent)))
            .child(self.drawing(sketch, None))
            .child(
                self.raised(6.)
                    .absolute()
                    .right(px(12.))
                    .bottom(px(12.))
                    .px_2()
                    .py(px(3.))
                    .text_size(px(11.))
                    .text_color(rgb(look.ink2))
                    .child("Edit diagram"),
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_pad(cx)))
            .into_any_element()
    }

    pub(super) fn sketch_pad(&self, pad: &Pad, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look;
        let sketch = self.sketch().cloned().unwrap_or_default();
        let tool = |(hold, icon, tip): (Hold, &'static str, &'static str),
                    cx: &mut Context<Self>| {
            let on = pad.hold == hold;

            self.icon_button(format!("tool-{tip}"), icon, tip, on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.keep_words(cx);

                    if let Some(pad) = this.form.as_mut().and_then(|form| form.pad.as_mut()) {
                        pad.hold = hold;
                    }

                    cx.notify();
                }))
        };
        let color = |(name, color): (&'static str, Option<u32>), cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(format!("ink-{name}")))
                .size(px(20.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if pad.color == color {
                    rgb(look.accent)
                } else {
                    rgba(0)
                })
                .child(
                    div()
                        .size(px(13.))
                        .rounded_full()
                        .bg(rgb(color.unwrap_or(look.ink))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(pad) = this.form.as_mut().and_then(|form| form.pad.as_mut()) {
                        pad.color = color;
                    }

                    cx.notify();
                }))
        };
        let size = |(label, size): (&'static str, u16), cx: &mut Context<Self>| {
            self.chip(format!("size-{label}"), pad.size == size, label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(pad) = this.form.as_mut().and_then(|form| form.pad.as_mut()) {
                        pad.size = size;
                    }

                    cx.notify();
                }))
        };
        let bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(3.))
            .px(px(10.))
            .py(px(6.))
            .border_b_1()
            .border_color(rgba(look.line))
            .bg(rgba(look.fill))
            .children(TOOLS[..3].iter().map(|each| tool(*each, cx)))
            .child(self.separator())
            .children(TOOLS[3..].iter().map(|each| tool(*each, cx)))
            .child(self.separator())
            .children(COLORS.map(|each| color(each, cx)))
            .child(self.separator())
            .children(SIZES.map(|each| size(each, cx)))
            .child(self.separator())
            .child(
                self.icon_button("pad-undo", "icons/undo.svg", "Undo", false)
                    .on_click(cx.listener(|this, _, _, cx| this.pad_step(false, cx))),
            )
            .child(
                self.icon_button("pad-redo", "icons/redo.svg", "Redo", false)
                    .on_click(cx.listener(|this, _, _, cx| this.pad_step(true, cx))),
            )
            .child(
                self.icon_button("pad-size", "icons/maximize.svg", "Shrink or enlarge", false)
                    .on_click(cx.listener(|this, _, _, cx| this.next_pad_height(cx))),
            )
            .child(
                self.icon_button("pad-png", "icons/download.svg", "Export PNG\u{2026}", false)
                    .on_click(cx.listener(|this, _, _, cx| this.export_png(cx))),
            )
            .child(self.chip("pad-clear", false, "Clear").on_click(cx.listener(
                |this, _, _, cx| {
                    // Undo brings it back.
                    this.draw(true, |_, sketch| sketch.shapes.clear());
                    this.note_changed(cx);
                },
            )))
            .child(div().flex_1())
            .child(
                self.chip("pad-done", true, "Done")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keep_words(cx);
                        this.toggle_pad(cx);
                        this.note_changed(cx);
                    })),
            );
        let origin = pad.stage.get().origin;
        let across = px(f32::from(pad.size) * 1.4);
        let stage = self
            .drawing(&sketch, Some(pad.stage.clone()))
            .id("stage")
            .cursor(match pad.hold {
                Hold::Draw(Tool::Text) => CursorStyle::IBeam,
                _ => CursorStyle::Crosshair,
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pen_down))
            .children(pad.typing.as_ref().map(|((x, y), area)| {
                self.raised(6.)
                    .absolute()
                    .left(px(*x as f32 / 10.0 - 8.0))
                    .top(px(*y as f32 / 10.0 - 14.0))
                    .w(px(200.))
                    .px(px(7.))
                    .border_color(rgb(look.accent))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(area.clone())
            }))
            .children(pad.cursor.map(|cursor| {
                let place = cursor - origin;

                div()
                    .absolute()
                    .left(place.x - across / 2.)
                    .top(place.y - across / 2.)
                    .size(across)
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(look.ink))
                    .bg(rgba(0xffffff26))
            }));
        let height = f32::from(sketch.height);

        crate::theme::rounded_px(div(), 14.)
            .flex()
            .flex_col()
            .flex_shrink_0()
            .overflow_hidden()
            .border_1()
            .border_color(rgba(look.line2))
            .bg(rgb(look.raise))
            .child(bar)
            .child(stage)
            .child(
                div()
                    .id("pad-resize")
                    .h(px(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_t_1()
                    .border_color(rgba(look.line))
                    .cursor(CursorStyle::ResizeUpDown)
                    .hover(move |style| style.bg(rgba(look.selected)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.grab = Some(Grab::Pad {
                                from: event.position.y,
                                height,
                            });
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .w(px(34.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgba(look.line2)),
                    ),
            )
            .into_any_element()
    }
}
