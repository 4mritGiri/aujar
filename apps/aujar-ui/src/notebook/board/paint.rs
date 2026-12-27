//! How a board is drawn on screen.

use super::{
    BoardUi, CORNER, GRID, Hold, Tool, between, corners_of, family,
    pictures::Store,
    run,
    sums::{Said, pieces_of, turned_with},
};
use crate::{notebook::Notebook, theme::rounded_px};
use aujar_vault::notes::{
    arrange::{Area, DAY, Face, PAD, Side},
    board::{At, Board, Element, LINE, Tint, shown},
    design::Dab,
};
use gpui::{
    AnyElement, Bounds, Canvas, Context, FillOptions, FillRule, LineCap, LineJoin, MouseButton,
    PathBuilder, PathStyle, Pixels, Point, SharedString, StrokeOptions, TextAlign, TextRun, Window,
    canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, size,
};
use std::time::Duration;

/// How long the trail of the laser pointer is seen.
const TRAIL: Duration = Duration::from_millis(900);

/// Where the board's things are on screen.
#[derive(Clone, Copy)]
pub(super) struct Eye {
    pub(super) origin: Point<Pixels>,
    pub(super) offset: At,
    pub(super) zoom: f64,
}

impl Eye {
    pub(super) fn see(self, (x, y): At) -> Point<Pixels> {
        self.origin
            + point(
                px(((x - self.offset.0) * self.zoom) as f32),
                px(((y - self.offset.1) * self.zoom) as f32),
            )
    }

    fn see_area(self, (left, top, right, bottom): Area) -> Bounds<Pixels> {
        Bounds::from_corners(self.see((left, top)), self.see((right, bottom)))
    }
}

/// An element and all that is known of how it is drawn.
pub(super) struct Drawn {
    element: Element,
    strokes: Vec<Vec<At>>,
    dabs: Option<Vec<Dab>>,
    ink: Option<u32>,
    dark: bool,
    family: SharedString,
    day: Option<String>,
    /// What its sums come to.
    said: Vec<Said>,
}

/// Get the board's elements ready to be drawn.
pub(super) fn drawn(board: &Board, tint: Tint, cx: &gpui::App) -> Vec<Drawn> {
    board
        .elements
        .iter()
        .map(|element| Drawn {
            ink: board.ink_of(element, tint),
            dark: tint.dark,
            family: family(&element.face(), cx),
            day: element.made().map(day),
            strokes: board.strokes_of(element),
            dabs: element.dabs(),
            element: element.clone(),
            said: Vec::new(),
        })
        .collect()
}

/// `24 Dec`.
pub(super) fn day(at: u64) -> String {
    super::super::when::day_month(at)
}

/// Paint the elements; the one whose text is typed in goes without it.
pub(super) fn paint(
    elements: &[Drawn],
    (eye, bounds): (Eye, Bounds<Pixels>),
    typing: Option<&str>,
    store: &Store,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    for drawn in elements {
        let element = &drawn.element;
        let seen = eye.see_area(element.bounds());

        // With some room for thick lines, arrowheads, what is turned, and answers.
        let room = if drawn.said.is_empty() { 40. } else { 600. };

        if element.angle == 0. && !seen.dilate(px(room)).intersects(&bounds) {
            continue;
        }

        if element.kind == "image" {
            store.paint(element, eye, window);
            continue;
        }

        if super::web::is_page(element) {
            store.paint_page(element, eye, window);
            continue;
        }

        paint_shape(drawn, eye, window);

        if typing == Some(element.id.as_str()) {
            continue;
        }

        if !element.text.is_empty() && element.angle != 0. {
            if let Some(ink) = drawn.ink {
                let ink = (ink, &drawn.family);

                if drawn.said.is_empty() {
                    store.paint_turned(element, ink, eye, window);
                } else {
                    let element = turned_with(element, &drawn.said, &drawn.family, window);

                    store.paint_turned(&element, ink, eye, window);
                }
            }
        } else {
            paint_words(drawn, eye, window, cx);
        }
    }
}

fn alpha(element: &Element) -> u32 {
    (element.opacity.clamp(0., 100.) * 2.55) as u32
}

fn paint_shape(drawn: &Drawn, eye: Eye, window: &mut Window) {
    let element = &drawn.element;
    let zoom = eye.zoom as f32;
    let alpha = alpha(element);

    if let Some((ground, color)) = element.ground(drawn.dark) {
        let points: Vec<Point<Pixels>> = ground.into_iter().map(|at| eye.see(at)).collect();
        let mut path = PathBuilder::fill();

        path.add_polygon(&points, true);

        if let Ok(path) = path.build() {
            let from = rgba((color << 8) | alpha);

            match element.fades(drawn.dark) {
                Some((to, angle)) => window.paint_path(
                    path,
                    linear_gradient(
                        angle as f32,
                        linear_color_stop(from, 0.),
                        linear_color_stop(rgba((to << 8) | alpha), 1.),
                    ),
                ),
                None => window.paint_path(path, from),
            }
        }
    }

    let Some(color) = drawn.ink else {
        return;
    };

    if let Some(dabs) = &drawn.dabs {
        for dab in dabs {
            let alpha = (f64::from(alpha) * dab.alpha).round() as u32;

            paint_dab(dab, rgba((color << 8) | alpha), eye, window);
        }

        return;
    }

    let color = rgba((color << 8) | alpha);
    let width = px((element.stroke_width as f32 * zoom).max(0.6));

    for chain in &drawn.strokes {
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

        for (index, at) in chain.iter().enumerate() {
            if index == 0 {
                line.move_to(eye.see(*at));
            } else {
                line.line_to(eye.see(*at));
            }
        }

        if let Ok(path) = line.build() {
            window.paint_path(path, color);
        }
    }
}

/// One pass of a brush.
fn paint_dab(dab: &Dab, color: gpui::Rgba, eye: Eye, window: &mut Window) {
    let mut path = match dab.width {
        Some(width) => PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
            line_width: ((width * eye.zoom) as f32).max(0.4),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        })),
        // It may cross itself: that is no hole.
        None => PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
            fill_rule: FillRule::NonZero,
        })),
    };

    for (index, at) in dab.path.iter().enumerate() {
        if index == 0 {
            path.move_to(eye.see(*at));
        } else {
            path.line_to(eye.see(*at));
        }
    }

    // A dot has a round end to both sides.
    if let [only] = dab.path.as_slice() {
        path.line_to(eye.see((only.0 + 0.1, only.1)));
    }

    if dab.width.is_none() {
        path.close();
    }

    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint_words(drawn: &Drawn, eye: Eye, window: &mut Window, cx: &mut gpui::App) {
    let element = &drawn.element;
    let zoom = eye.zoom as f32;
    let alpha = alpha(element);
    let plain = family(&Face::Normal, cx);
    let tone = |color: u32| gpui::Hsla::from(rgba((color << 8) | alpha));
    let mut write = |text: &str, at: At, size: f64, side: Side, runs: &[TextRun]| {
        let text_size = px(size as f32 * zoom);

        // Too small to read.
        if text_size < px(3.) {
            return;
        }

        let line = window.text_system().shape_line(
            SharedString::from(text.to_owned()),
            text_size,
            runs,
            None,
        );
        let shift = match side {
            Side::Start => px(0.),
            Side::Middle => line.width / 2.,
            Side::End => line.width,
        };
        let _ = line.paint(
            eye.see(at) - point(shift, px(0.)),
            text_size * LINE as f32,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    };
    let (left, top, right, bottom) = element.bounds();

    if element.kind == "frame" {
        let size = 12. / eye.zoom;

        write(
            element.name(),
            (left, top - size * LINE - 3. / eye.zoom),
            size,
            Side::Start,
            &[run(
                element.name(),
                &plain,
                tone(drawn.ink.unwrap_or(0x0088_8888)),
            )],
        );
    }

    if let Some(day) = drawn.day.as_deref().filter(|_| element.angle == 0.) {
        let ink = element
            .ground(drawn.dark)
            .map_or(0x0088_8888, |(_, ground)| {
                let part = |shift: u32| (ground >> shift) & 0xff;

                if part(16) + part(8) + part(0) > 380 {
                    0x005c_5330
                } else {
                    0x00c9_bf9a
                }
            });

        write(
            day,
            (right - PAD, bottom - PAD - DAY * LINE),
            DAY,
            Side::End,
            &[run(day, &plain, tone(ink))],
        );
    }

    let Some(ink) = drawn.ink else {
        return;
    };
    let side = element.text_side();
    let x = match side {
        Side::Start => left,
        Side::Middle => f64::midpoint(left, right),
        Side::End => right,
    };

    let mut start = 0;

    for (index, text) in element.text.split('\n').enumerate() {
        let pieces = pieces_of(text, start, &drawn.said);

        start += text.len() + 1;

        if !pieces.is_empty() {
            let y = top + element.font_size * LINE * index as f64;
            let line: String = pieces.iter().map(|(text, _)| *text).collect();
            let runs: Vec<TextRun> = pieces
                .into_iter()
                .map(|(text, color)| {
                    let color =
                        color.map_or_else(|| tone(ink), |color| color.opacity(alpha as f32 / 255.));

                    run(text, &drawn.family, color)
                })
                .collect();

            write(&line, (x, y), element.font_size, side, &runs);
        }
    }
}

/// A line through screen points.
fn paint_line(points: &[Point<Pixels>], width: f32, color: gpui::Rgba, window: &mut Window) {
    let mut line = PathBuilder::stroke(px(width));

    for (index, at) in points.iter().enumerate() {
        if index == 0 {
            line.move_to(*at);
        } else {
            line.line_to(*at);
        }
    }

    if let Ok(path) = line.build() {
        window.paint_path(path, color);
    }
}

/// What a handle looks like: a small square with round corners, or a dot.
fn paint_handle(at: Point<Pixels>, side: f32, round: bool, look: (u32, u32), window: &mut Window) {
    window.paint_quad(gpui::quad(
        Bounds::new(
            at - point(px(side / 2.), px(side / 2.)),
            size(px(side), px(side)),
        ),
        px(if round { side / 2. } else { 2.5 }),
        rgb(look.0),
        px(1.),
        rgb(look.1),
        gpui::BorderStyle::Solid,
    ));
}

fn paint_grid(eye: Eye, bounds: Bounds<Pixels>, dark: bool, window: &mut Window) {
    let step = GRID * eye.zoom;

    if step < 6. {
        return;
    }

    let line = |many: bool| match (dark, many) {
        (true, false) => 0xffffff0a,
        (true, true) => 0xffffff16,
        (false, false) => 0x0f11150c,
        (false, true) => 0x0f11151c,
    };
    let (wide, high) = (
        f64::from(f32::from(bounds.size.width)),
        f64::from(f32::from(bounds.size.height)),
    );

    for (from, length, down) in [(eye.offset.0, wide, true), (eye.offset.1, high, false)] {
        let mut index = (from / GRID).ceil();

        while (index * GRID - from) * eye.zoom < length {
            let at = px(((index * GRID - from) * eye.zoom) as f32);
            let area = if down {
                Bounds::new(
                    bounds.origin + point(at, px(0.)),
                    size(px(1.), bounds.size.height),
                )
            } else {
                Bounds::new(
                    bounds.origin + point(px(0.), at),
                    size(bounds.size.width, px(1.)),
                )
            };

            window.paint_quad(fill(area, rgba(line(index % 5. == 0.))));
            index += 1.;
        }
    }
}

/// What is drawn over the elements while something is done with them.
struct Marks {
    /// The four corners of what is picked, and the handle to turn it by.
    corners: Option<[At; 4]>,
    turner: Option<At>,
    /// Around each of several things.
    each: Vec<[At; 4]>,
    /// The points of a line, and between them.
    points: Vec<At>,
    halves: Vec<At>,
    marquee: Option<Area>,
    lasso: Vec<At>,
    lines: Vec<(At, At)>,
    /// The shape an arrow would hold on to, and the middles of its sides.
    aim: Option<(Area, Vec<At>)>,
    found: Vec<(Area, bool)>,
    /// The picture being cropped, all of it.
    whole: Option<(Area, Area)>,
}

fn paint_marks(marks: &Marks, eye: Eye, (canvas, accent): (u32, u32), window: &mut Window) {
    let soft = rgba((accent << 8) | 0x18);
    let ring = |corners: &[At; 4], color: gpui::Rgba, window: &mut Window| {
        let mut points: Vec<Point<Pixels>> = corners.iter().map(|at| eye.see(*at)).collect();

        points.extend(points.first().copied());
        paint_line(&points, 1., color, window);
    };

    for (area, now) in &marks.found {
        window.paint_quad(
            fill(
                eye.see_area(*area).dilate(px(4.)),
                rgba(if *now { 0xff9f0a55 } else { 0xffd60a33 }),
            )
            .corner_radii(px(4.)),
        );
    }

    if let Some((area, middles)) = &marks.aim {
        window.paint_quad(gpui::quad(
            eye.see_area(*area).dilate(px(4.)),
            px(8.),
            rgba(0),
            px(3.),
            rgba((accent << 8) | 0x66),
            gpui::BorderStyle::Solid,
        ));

        for middle in middles {
            paint_handle(eye.see(*middle), 7., true, (canvas, accent), window);
        }
    }

    for (from, to) in &marks.lines {
        paint_line(
            &[eye.see(*from), eye.see(*to)],
            1.,
            rgb(0x00ff_6b6b),
            window,
        );
    }

    for corners in &marks.each {
        ring(corners, rgba((accent << 8) | 0x99), window);
    }

    if let Some((whole, area)) = marks.whole {
        window.paint_quad(gpui::outline(
            eye.see_area(whole),
            rgba((accent << 8) | 0x88),
            gpui::BorderStyle::Dashed,
        ));

        // Thick corners, as cameras have.
        let area = eye.see_area(area);

        window.paint_quad(gpui::quad(
            area,
            px(0.),
            rgba(0),
            px(1.5),
            rgb(accent),
            gpui::BorderStyle::Solid,
        ));

        for at in [
            area.origin,
            area.top_right(),
            area.bottom_right(),
            area.bottom_left(),
        ] {
            paint_handle(at, 11., false, (accent, canvas), window);
        }
    }

    if let Some(corners) = &marks.corners {
        ring(corners, rgb(accent), window);

        for corner in corners {
            paint_handle(
                eye.see(*corner),
                CORNER as f32,
                false,
                (canvas, accent),
                window,
            );
        }
    }

    if let Some(turner) = marks.turner {
        paint_handle(
            eye.see(turner),
            CORNER as f32,
            true,
            (canvas, accent),
            window,
        );
    }

    for half in &marks.halves {
        paint_handle(eye.see(*half), 7., true, (accent, accent), window);
    }

    for at in &marks.points {
        paint_handle(eye.see(*at), 9., true, (canvas, accent), window);
    }

    if let Some(area) = marks.marquee {
        let area = eye.see_area(area);

        window.paint_quad(fill(area, soft));
        window.paint_quad(gpui::outline(area, rgb(accent), gpui::BorderStyle::Solid));
    }

    if marks.lasso.len() > 1 {
        let points: Vec<Point<Pixels>> = marks.lasso.iter().map(|at| eye.see(*at)).collect();
        let mut path = PathBuilder::fill();

        path.add_polygon(&points, true);

        if let Ok(path) = path.build() {
            window.paint_path(path, soft);
        }

        paint_line(&points, 1.5, rgb(accent), window);
    }
}

impl BoardUi {
    fn marks(&self, accent_all: bool) -> Marks {
        let picks = self.typing.is_none()
            && self.cropping.is_none()
            && self.drafting.is_none()
            && !accent_all
            && matches!(self.tool, Tool::Select | Tool::Pick(_))
            && !matches!(self.hold, Some(Hold::Opacity));
        let pointed = self.pointed().filter(|_| picks).map(Element::path);
        let halves = pointed
            .iter()
            .flat_map(|path| path.windows(2))
            .map(|pair| (between(pair[0], pair[1]), pair))
            // Not where there is no room between the points.
            .filter(|(_, pair)| {
                (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1) * self.zoom > 40.
            })
            .map(|(half, _)| half)
            .collect();
        let locked = self.only().is_some_and(Element::is_locked);

        Marks {
            corners: self.corners().filter(|_| picks),
            turner: self.turner().filter(|_| picks && !locked),
            each: if picks && self.picked.len() > 1 {
                self.picked
                    .iter()
                    .filter_map(|id| self.board.around(std::slice::from_ref(id)))
                    .map(corners_of)
                    .collect()
            } else {
                Vec::new()
            },
            points: pointed.unwrap_or_default(),
            halves,
            marquee: match self.hold {
                Some(Hold::Box { from, to }) => Some((
                    from.0.min(to.0),
                    from.1.min(to.1),
                    from.0.max(to.0),
                    from.1.max(to.1),
                )),
                _ => None,
            },
            lasso: match &self.hold {
                Some(Hold::Lasso(path)) => path.clone(),
                _ => Vec::new(),
            },
            lines: self.lines.clone(),
            aim: self
                .aim
                .as_deref()
                .and_then(|id| self.board.get(id))
                .map(|shape| {
                    let middles = shape.midpoints().map(|(_, at)| at).to_vec();

                    (shape.bounds(), middles)
                }),
            found: self
                .found
                .iter()
                .enumerate()
                .filter(|_| self.shelf == Some(super::Shelf::Find))
                .filter_map(|(index, id)| {
                    let area = self.board.around(std::slice::from_ref(id))?;

                    Some((area, index == self.found_at))
                })
                .collect(),
            whole: self
                .cropping
                .as_deref()
                .and_then(|id| self.board.get(id))
                .map(|picture| (picture.uncropped(), picture.bounds())),
        }
    }
}

type Painted = Canvas<()>;

impl Notebook {
    /// The ground of the board, in this theme.
    pub(super) fn board_paper(&self, ui: &BoardUi) -> u32 {
        ui.board
            .paper()
            .and_then(|paper| shown(paper, self.tint()))
            .unwrap_or(self.look.canvas)
    }

    pub(super) fn surface(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Painted {
        let look = self.look;
        let paper = self.board_paper(ui);
        let mut elements = drawn(&ui.board, self.tint(), cx);

        for drawn in &mut elements {
            drawn.said = ui.said(&drawn.element, look.rich_ink(), self.tint());
        }

        let typing = ui.typing.as_ref().map(|(id, _)| id.clone());
        let (offset, zoom) = (ui.offset, ui.zoom);
        let marks = ui.marks(self.is_fixed() || ui.view);
        let grid = self.settings.notes.board.grid;
        let (stage, placed, trail) = (ui.stage.clone(), ui.placed.clone(), ui.trail.clone());
        let store = ui.store.clone();
        let this = cx.entity().downgrade();

        canvas(
            move |bounds, _, cx| {
                stage.set(bounds);

                if !placed.replace(true) {
                    // Now it is known how much room there is.
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |this, cx| {
                            if let Some(ui) = this.board_mut() {
                                ui.fit(&[], 1.);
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
                    if paper != look.canvas {
                        window.paint_quad(fill(bounds, rgb(paper)));
                    }

                    if grid {
                        paint_grid(eye, bounds, look.dark, window);
                    }

                    paint(
                        &elements,
                        (eye, bounds),
                        typing.as_deref(),
                        &store,
                        window,
                        cx,
                    );
                    paint_marks(&marks, eye, (paper, look.accent), window);
                    paint_trail(&trail, eye, window);
                });
                store.tidy(cx);
            },
        )
    }

    /// A small picture of some elements.
    pub(super) fn miniature(
        &self,
        ui: &BoardUi,
        elements: &[Element],
        cx: &mut Context<Self>,
    ) -> Painted {
        self.miniature_in(ui, elements, self.look.dark, cx)
    }

    /// One in a theme of its own.
    pub(super) fn miniature_in(
        &self,
        ui: &BoardUi,
        elements: &[Element],
        dark: bool,
        cx: &mut Context<Self>,
    ) -> Painted {
        let tint = if dark == self.look.dark {
            self.tint()
        } else {
            Tint {
                ink: if dark { 0x00f4_f6fb } else { 0x000f_1115 },
                dark,
            }
        };
        let board = Board::of(elements.to_vec());
        let area = board.around(&[]).unwrap_or((0., 0., 1., 1.));
        let elements = drawn(&board, tint, cx);
        let store = ui.store.clone();

        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let room = |length: Pixels| f64::from(f32::from(length)) - 12.;
                let (wide, high) = ((area.2 - area.0).max(1.), (area.3 - area.1).max(1.));
                let zoom = (room(bounds.size.width) / wide)
                    .min(room(bounds.size.height) / high)
                    .clamp(0.02, 1.);
                let half = |length: Pixels| f64::from(f32::from(length)) / 2. / zoom;
                let eye = Eye {
                    origin: bounds.origin,
                    offset: (
                        f64::midpoint(area.0, area.2) - half(bounds.size.width),
                        f64::midpoint(area.1, area.3) - half(bounds.size.height),
                    ),
                    zoom,
                };

                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    paint(&elements, (eye, bounds), None, &store, window, cx);
                });
            },
        )
    }

    /// The small signs on things that lead somewhere.
    pub(super) fn badges(&self, ui: &BoardUi, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let look = self.look;

        ui.board
            .elements
            .iter()
            .filter_map(|element| Some((element, element.link()?.to_owned())))
            .filter_map(|(element, link)| {
                let (_, top, right, _) = ui.board.around(std::slice::from_ref(&element.id))?;
                let x = (right - ui.offset.0) * ui.zoom;
                let y = (top - ui.offset.1) * ui.zoom;

                Some(
                    rounded_px(div(), 6.)
                        .id(SharedString::from(format!("link-{}", element.id)))
                        .absolute()
                        .left(px(x as f32 - 8.))
                        .top(px(y as f32 - 14.))
                        .size(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(rgb(look.raise))
                        .border_1()
                        .border_color(rgba(look.line2))
                        .tooltip(look.tip(link.clone()))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_address(&link, cx);
                            cx.notify();
                        }))
                        .child(self.icon("icons/link.svg", 11., look.accent_ink))
                        .into_any_element(),
                )
            })
            .collect()
    }
}

/// The red line behind the laser pointer, thinner the older it is.
fn paint_trail(trail: &super::Trail, eye: Eye, window: &mut Window) {
    let mut trail = trail.borrow_mut();

    trail.retain(|(_, at, _)| at.elapsed() < TRAIL);

    if trail.is_empty() {
        return;
    }

    for pair in trail.windows(2) {
        let left = 1. - pair[0].1.elapsed().as_secs_f32() / TRAIL.as_secs_f32();

        if !pair[1].2 {
            paint_line(
                &[eye.see(pair[0].0), eye.see(pair[1].0)],
                (6. * left).max(0.5),
                rgba(0xff2d_2d00 | (left.clamp(0., 1.) * 255.) as u32),
                window,
            );
        }
    }

    window.request_animation_frame();
}
