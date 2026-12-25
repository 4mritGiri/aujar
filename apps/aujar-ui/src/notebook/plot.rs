//! A graph in a document: a block with equations, one in a line, and their curves above them. It is
//! kept as code called `graph`, so other Markdown programs show the equations. `aujar-math` reads
//! them; here is how it looks, and moving and zooming in it.

use super::{Notebook, document::Piece, look::Look};
use crate::theme::{rounded_px, ui_font};
use aujar_math::graph::{Drawn, Graph, Row, View, label, ticks};
use aujar_vault::notes::blocks::{Block, Kind};
use gpui::{
    AnyElement, App, Bounds, Context, EntityId, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathBuilder, Pixels, Point, ScrollEvent, SharedString, TextRun, Window, canvas, div, fill,
    font, point, prelude::*, px, rgb, rgba, size,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

/// What the block's code is called.
pub(super) const CODE: &str = "graph";
const HIGH: f32 = 340.;
/// On a note on the desktop.
const LOW: f32 = 190.;
/// About so far apart are the lines of the axes.
const SPREAD: f32 = 74.;
const LINE: f32 = 2.2;
/// How much closer a click on + or - gets, and a turn of the wheel.
const STEP: f64 = 1.5;
const TURN: f64 = 1.15;

type Curves = Rc<Vec<Drawn>>;
/// The last curves, and what they were worked out for: the graph, the part seen and the width.
type Worked = (Rc<Graph>, View, usize, Curves);

/// What is known of a graph while its note is open.
#[derive(Default)]
struct Shown {
    text: String,
    graph: Rc<Graph>,
    /// Where it was moved to; none while all of it is shown as it comes.
    view: Option<View>,
    /// The curves for a graph, a view and a width: worked out again only when these change.
    drawn: Rc<RefCell<Option<Worked>>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    pointer: Option<Point<Pixels>>,
    dragged: Option<Point<Pixels>>,
}

#[derive(Default)]
pub(super) struct Plots(RefCell<HashMap<EntityId, Shown>>);

impl Shown {
    fn seen(&self) -> View {
        self.view
            .unwrap_or_else(|| self.graph.view(shape_of(self.bounds.get())))
    }

    /// A place in the window as parts of the graph's width and height, from its lower left.
    fn part(&self, at: Point<Pixels>) -> (f64, f64) {
        let bounds = self.bounds.get();

        (
            f64::from((at.x - bounds.left()) / bounds.size.width.max(px(1.))),
            f64::from((bounds.bottom() - at.y) / bounds.size.height.max(px(1.))),
        )
    }
}

/// How high it is for its width.
fn shape_of(bounds: Bounds<Pixels>) -> f64 {
    if bounds.size.width > px(1.) {
        f64::from(bounds.size.height / bounds.size.width)
    } else {
        0.45
    }
}

pub(super) fn kind() -> Kind {
    Kind::Code(CODE.to_owned())
}

/// Whether to offer a graph for these words: an equation, and no sum or price.
pub(super) fn offers(text: &str) -> bool {
    let text = text.trim();

    text.contains('=') && !text.contains('\n') && text.len() < 200 && {
        let graph = Graph::read(text, []);

        // `x = 3` in a sentence gives a letter a number.
        !graph.is_empty() && (text.contains('y') || text.contains("(x)"))
    }
}

/// The colors of the curves, in turn.
fn color(look: Look, curve: usize) -> u32 {
    let own = if look.dark {
        [0xc792ea, 0x4dd0c8, 0xf48fb1]
    } else {
        [0x8b32b8, 0x0e8a80, 0xc2185b]
    };

    [
        look.accent,
        look.bad,
        look.good,
        look.warn,
        own[0],
        own[1],
        own[2],
    ][curve % 7]
}

/// What the painting needs.
struct Paint {
    graph: Rc<Graph>,
    view: Option<View>,
    drawn: Rc<RefCell<Option<Worked>>>,
    pointer: Option<Point<Pixels>>,
    look: Look,
    family: SharedString,
}

/// Where a point of the plane is in the window.
fn place(view: View, bounds: Bounds<Pixels>, (x, y): (f64, f64)) -> Point<Pixels> {
    let part = |(from, to): (f64, f64), at: f64| ((at - from) / (to - from)) as f32;

    point(
        bounds.left() + bounds.size.width * part(view.x, x),
        bounds.bottom() - bounds.size.height * part(view.y, y),
    )
}

fn dot(at: Point<Pixels>, radius: f32, color: Hsla, window: &mut Window) {
    window.paint_quad(
        fill(
            Bounds::new(
                at - point(px(radius), px(radius)),
                size(px(radius * 2.), px(radius * 2.)),
            ),
            color,
        )
        .corner_radii(px(radius)),
    );
}

impl Paint {
    fn curves(&self, view: View, across: usize) -> Curves {
        let mut kept = self.drawn.borrow_mut();

        if let Some((graph, seen, width, curves)) = &*kept
            && *seen == view
            && *width == across
            && (Rc::ptr_eq(graph, &self.graph) || **graph == *self.graph)
        {
            return Rc::clone(curves);
        }

        let curves = Rc::new(self.graph.draw(view, across));

        *kept = Some((Rc::clone(&self.graph), view, across, Rc::clone(&curves)));
        curves
    }

    fn write(
        &self,
        text: String,
        color: u32,
        window: &mut Window,
        cx: &mut App,
        at: impl FnOnce(Pixels) -> Point<Pixels>,
    ) {
        let run = TextRun {
            len: text.len(),
            font: font(self.family.clone()),
            color: rgb(color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text.into(), px(10.5), &[run], None);
        let at = at(line.width);
        let edges = window.content_mask().bounds;

        // Half a number is worse than none.
        if at.x < edges.left() || at.x + line.width > edges.right() {
            return;
        }

        if let Err(error) = line.paint(at, px(14.), gpui::TextAlign::Left, None, window, cx) {
            tracing::debug!(%error, "a number of a graph was not drawn");
        }
    }

    fn axes(&self, view: View, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let look = self.look;
        let count = |length: Pixels| (f32::from(length) / SPREAD).max(2.) as usize;
        let across = ticks(view.x, count(bounds.size.width));
        let up = ticks(view.y, count(bounds.size.height * 1.4));
        let zero = place(view, bounds, (0., 0.));
        let rule = |bounds: Bounds<Pixels>, axis: bool, window: &mut Window| {
            window.paint_quad(fill(
                bounds,
                if axis {
                    rgb(look.ink3)
                } else {
                    rgba(look.line)
                },
            ));
        };
        let step = |ticks: &[f64]| match ticks {
            [a, b, ..] => b - a,
            _ => 1.,
        };
        // Beside its axis, but at the edge when that is out of sight.
        let foot = (zero.y + px(3.))
            .min(bounds.bottom() - px(16.))
            .max(bounds.top() + px(3.));
        let (wide, high) = (step(&across), step(&up));

        for x in &across {
            let at = place(view, bounds, (*x, 0.)).x;

            rule(
                Bounds::new(point(at, bounds.top()), size(px(1.), bounds.size.height)),
                *x == 0.,
                window,
            );

            if *x != 0. {
                self.write(label(*x, wide), look.ink3, window, cx, |long| {
                    point(at - long / 2., foot)
                });
            }
        }

        for y in &up {
            let at = place(view, bounds, (0., *y)).y;

            rule(
                Bounds::new(point(bounds.left(), at), size(bounds.size.width, px(1.))),
                *y == 0.,
                window,
            );

            if *y != 0. {
                self.write(label(*y, high), look.ink3, window, cx, |long| {
                    let x = (zero.x - long - px(5.))
                        .max(bounds.left() + px(5.))
                        .min(bounds.right() - long - px(5.));

                    point(x, at - px(7.))
                });
            }
        }
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let look = self.look;
        let view = self
            .view
            .unwrap_or_else(|| self.graph.view(shape_of(bounds)));

        self.axes(view, bounds, window, cx);

        let curves = self.curves(view, f32::from(bounds.size.width) as usize);

        for (at, curve) in curves.iter().enumerate() {
            let color = color(look, at);
            let mut path = PathBuilder::stroke(px(LINE));

            for line in &curve.lines {
                for (step, on) in line.iter().enumerate() {
                    let on = place(view, bounds, *on);

                    if step == 0 {
                        path.move_to(on);
                    } else {
                        path.line_to(on);
                    }
                }
            }

            if !curve.lines.is_empty()
                && let Ok(path) = path.build()
            {
                window.paint_path(path, rgb(color));
            }

            for on in &curve.points {
                dot(place(view, bounds, *on), 4.5, rgb(color).into(), window);
            }
        }

        let Some(pointer) = self.pointer.filter(|pointer| bounds.contains(pointer)) else {
            return;
        };
        let part = f64::from((pointer.x - bounds.left()) / bounds.size.width);
        let x = view.x.0 + (view.x.1 - view.x.0) * part;
        let mut guide = false;

        for curve in 0..curves.len() {
            let Some(y) = self.graph.height(curve, x) else {
                continue;
            };
            let on = place(view, bounds, (x, y));

            if !guide {
                guide = true;
                window.paint_quad(fill(
                    Bounds::new(point(on.x, bounds.top()), size(px(1.), bounds.size.height)),
                    rgba(look.line2),
                ));
            }

            if bounds.contains(&on) {
                dot(on, 5., rgb(look.canvas).into(), window);
                dot(on, 3.5, rgb(color(look, curve)).into(), window);
            }
        }
    }
}

impl Notebook {
    /// Forget the graphs of notes that are closed.
    pub(super) fn tidy_plots(&self) {
        let open: Vec<EntityId> = self
            .doc()
            .into_iter()
            .flat_map(|doc| &doc.pieces)
            .map(|piece| piece.area.entity_id())
            .collect();

        self.plots.0.borrow_mut().retain(|id, _| open.contains(id));
    }

    fn change_plot(&self, id: EntityId, change: impl FnOnce(&mut Shown), cx: &mut Context<Self>) {
        if let Some(shown) = self.plots.0.borrow_mut().get_mut(&id) {
            change(shown);
        }

        cx.notify();
    }

    fn zoom_plot(&self, id: EntityId, by: f64, part: (f64, f64), cx: &mut Context<Self>) {
        self.change_plot(
            id,
            |shown| shown.view = Some(shown.seen().zoomed(by, part)),
            cx,
        );
    }

    /// A graph of the equation at `at`, below it.
    pub(super) fn plot_below(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self
            .doc()
            .and_then(|doc| doc.pieces.get(at))
            .map(|piece| piece.area.read(cx).text().trim().to_owned())
        else {
            return;
        };

        self.add_block(at, Block::new(kind(), text), window, cx);
    }

    /// The button beside an equation that can be drawn.
    pub(super) fn plot_offer(
        &self,
        at: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        self.icon_button(
            format!("plot-{at}"),
            "icons/trend.svg",
            "Draw its graph",
            false,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.plot_below(at, window, cx);
        }))
    }

    /// What is under the pointer: `x 1.2   y 1.44`, a `y` for each curve.
    fn plot_reading(&self, shown: &Shown) -> Option<AnyElement> {
        let look = self.look;
        let pointer = shown.pointer.filter(|_| shown.dragged.is_none())?;
        let bounds = shown.bounds.get();

        if !bounds.contains(&pointer) {
            return None;
        }

        let view = shown.seen();
        let part = shown.part(pointer);
        let x = view.x.0 + (view.x.1 - view.x.0) * part.0;
        let y = view.y.0 + (view.y.1 - view.y.0) * part.1;
        // As exactly as the pointer can say it.
        let dot = |(from, to): (f64, f64), length: Pixels| (to - from) / f64::from(length);
        let (fine, tall) = (
            dot(view.x, bounds.size.width),
            dot(view.y, bounds.size.height),
        );
        let mut heights: Vec<(u32, String)> = (0..shown.graph.len())
            .filter_map(|curve| {
                let y = shown.graph.height(curve, x)?;

                Some((
                    color(look, curve),
                    label(y, (y.abs() * 1e-4).clamp(1e-6, tall)),
                ))
            })
            .take(6)
            .collect();

        if heights.is_empty() {
            heights.push((look.ink2, label(y, tall)));
        }

        Some(
            rounded_px(div(), 6.)
                .absolute()
                .left(px(8.))
                .top(px(8.))
                .px(px(7.))
                .py(px(3.))
                .flex()
                .gap(px(9.))
                .bg(rgba((look.raise << 8) | 0xe6))
                .border_1()
                .border_color(rgba(look.line))
                .text_size(px(11.5))
                .line_height(px(16.))
                .child(
                    div()
                        .text_color(rgb(look.ink2))
                        .child(format!("x {}", label(x, fine))),
                )
                .children(
                    heights
                        .into_iter()
                        .map(|(color, y)| div().text_color(rgb(color)).child(format!("y {y}"))),
                )
                .into_any_element(),
        )
    }

    pub(super) fn graph_block(
        &self,
        at: usize,
        piece: &Piece,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = self.look;
        let id = piece.area.entity_id();
        let text = piece.area.read(cx).text();
        let names = self.sum_names();
        let mut plots = self.plots.0.borrow_mut();
        let shown = plots.entry(id).or_default();
        let graph = Graph::read(text, names);

        if *shown.graph != graph {
            // Another equation is looked at anew; one that is being written is not lost by that.
            if shown.graph.len() != graph.len() {
                shown.view = None;
            }

            shown.graph = Rc::new(graph);
        }

        text.clone_into(&mut shown.text);

        let paint = Paint {
            graph: Rc::clone(&shown.graph),
            view: shown.view,
            drawn: Rc::clone(&shown.drawn),
            pointer: shown.pointer.filter(|_| shown.dragged.is_none()),
            look,
            family: ui_font(cx).unwrap_or_else(|| "Cantarell".into()),
        };
        let place = Rc::clone(&shown.bounds);
        let moved = shown.view.is_some();
        let over = shown.pointer.is_some();
        let high = if self.sticky.is_some() { LOW } else { HIGH };
        let middle = (0.5, 0.5);
        let buttons = div()
            .absolute()
            .right(px(6.))
            .top(px(6.))
            .flex()
            .gap(px(2.))
            .child(
                self.icon_button(format!("graph-in-{at}"), "icons/plus.svg", "Closer", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.zoom_plot(id, 1. / STEP, middle, cx);
                    })),
            )
            .child(
                self.icon_button(
                    format!("graph-out-{at}"),
                    "icons/minus.svg",
                    "Further away",
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.zoom_plot(id, STEP, middle, cx);
                })),
            )
            .when(moved, |this| {
                this.child(
                    self.icon_button(
                        format!("graph-reset-{at}"),
                        "icons/undo.svg",
                        "As it was   Double-click",
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_plot(id, |shown| shown.view = None, cx);
                    })),
                )
            });
        let sheet = div()
            .id(SharedString::from(format!("graph-{at}")))
            .relative()
            .w_full()
            .h(px(high))
            .overflow_hidden()
            .cursor(if shown.dragged.is_some() {
                gpui::CursorStyle::ClosedHand
            } else {
                gpui::CursorStyle::Crosshair
            })
            .child(
                canvas(
                    move |bounds, _, _| place.set(bounds),
                    move |bounds, (), window, cx| {
                        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                            paint.paint(bounds, window, cx);
                        });
                    },
                )
                .size_full(),
            )
            .children(self.plot_reading(shown))
            .when(over || moved, |this| this.child(buttons))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !*over {
                    this.change_plot(
                        id,
                        |shown| {
                            shown.pointer = None;
                            shown.dragged = None;
                        },
                        cx,
                    );
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let twice = event.click_count == 2;

                    cx.stop_propagation();
                    this.change_plot(
                        id,
                        |shown| {
                            if twice {
                                shown.view = None;
                            } else {
                                shown.dragged = Some(event.position);
                            }
                        },
                        cx,
                    );
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.change_plot(id, |shown| shown.dragged = None, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.change_plot(
                    id,
                    |shown| {
                        shown.pointer = Some(event.position);

                        // Let go outside of the window.
                        if event.pressed_button != Some(MouseButton::Left) {
                            shown.dragged = None;
                        }

                        let Some(from) = shown.dragged else {
                            return;
                        };
                        let (from, to) = (shown.part(from), shown.part(event.position));

                        shown.view = Some(shown.seen().moved(from.0 - to.0, from.1 - to.1));
                        shown.dragged = Some(event.position);
                    },
                    cx,
                );
            }))
            // The wheel alone scrolls the note.
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                if !event.modifiers.control && !event.modifiers.platform {
                    return;
                }

                let turned = f64::from(event.delta.pixel_delta(px(20.)).y);

                if turned != 0. {
                    let part = this
                        .plots
                        .0
                        .borrow()
                        .get(&id)
                        .map_or(middle, |shown| shown.part(event.position));

                    this.zoom_plot(id, TURN.powf(-(turned / 20.).clamp(-3., 3.)), part, cx);
                }

                cx.stop_propagation();
            }));
        let wrong = shown
            .graph
            .rows()
            .iter()
            .enumerate()
            .find_map(|(line, row)| match row {
                Row::Wrong(why) => Some(format!("Line {}: {why}", line + 1)),
                _ => None,
            });
        // A dot in its color beside every line.
        let dots = shown.graph.rows().iter().map(|row| {
            let color = match row {
                Row::Curve(curve) => rgb(color(look, *curve)),
                Row::Wrong(_) => rgba(look.line2),
                Row::Blank | Row::Setting => rgba(0),
            };

            div()
                .h(px(21.))
                .flex()
                .items_center()
                .child(div().size(px(8.)).rounded_full().bg(color))
        });

        rounded_px(div(), 10.)
            .w_full()
            .overflow_hidden()
            .bg(rgba(look.fill))
            .border_1()
            .border_color(rgba(look.line))
            .child(sheet)
            .child(
                div()
                    .flex()
                    .gap(px(9.))
                    .px(px(12.))
                    .py(px(9.))
                    .border_t_1()
                    .border_color(rgba(look.line))
                    .child(div().flex_shrink_0().children(dots))
                    .child(div().flex_1().min_w_0().child(piece.area.clone())),
            )
            .children(wrong.map(|wrong| {
                div()
                    .px(px(12.))
                    .pb(px(8.))
                    .text_size(px(11.5))
                    .text_color(rgb(look.warn))
                    .child(wrong)
            }))
            .into_any_element()
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graph_is_offered_for_equations_only() {
        for text in [
            "y = x^2",
            " f(x) = 2x + 1 ",
            "x^2 + y^2 = 25",
            r"y = \frac{1}{x}",
        ] {
            assert!(offers(text), "{text}");
        }

        for text in [
            "",
            "x = 3",
            "sin x",
            "rent = 500",
            "Buy 3 = three",
            "240 * 2 =",
            "why = because",
            "y = x\ny = 2x",
        ] {
            assert!(!offers(text), "{text}");
        }
    }

    #[test]
    fn a_place_is_where_it_should_be() {
        let bounds = Bounds::new(point(px(100.), px(50.)), size(px(400.), px(200.)));
        let view = View {
            x: (-10., 10.),
            y: (-5., 5.),
        };

        assert_eq!(place(view, bounds, (0., 0.)), point(px(300.), px(150.)));
        assert_eq!(place(view, bounds, (10., 5.)), point(px(500.), px(50.)));
    }
}

// endregion: --- Tests
