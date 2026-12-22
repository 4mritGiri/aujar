//! Drawing on the picture with the mouse and keyboard: the mark being drawn (a draft) until
//! it is finished, then kept as a [`Mark`]; moving a zoomed picture around; and the layer that
//! paints drafts, the OCR line boxes and the mark hovered in the layers list over the picture.

use super::layout::{Fit, stage_bounds};
use super::panel::Tab;
use super::view::to_u32;
use super::window::SnipResult;
use crate::markup::{self, Area, Edits, Mark, Point, Tool};
use aujar_text_extractor::redact::CoverStyle;
use gpui::{
    BorderStyle, Bounds, ContentMask, Context, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, ScrollDelta, ScrollEvent, Window,
    canvas, fill, outline, point, prelude::*, px, quad, rgb, rgba, size,
};

/// A mark being drawn.
#[derive(Debug, Clone)]
pub(super) enum Draft {
    /// Pen or highlighter: the points so far.
    Line { tool: Tool, points: Vec<Point> },
    /// Arrow, line, box, ellipse, step, magnify, hide or crop: from where the drag started to
    /// the pointer.
    Drag { tool: Tool, from: Point, to: Point },
    /// Text being typed at a point.
    Text { at: Point, text: String },
}

impl SnipResult {
    /// The factor of the chosen size (Thin, Medium, Thick) on mark widths and sizes.
    pub(super) fn size_factor(&self) -> f32 {
        markup::SIZES
            .get(self.size)
            .map_or(1.0, |(_, factor)| *factor)
    }

    pub(super) fn text_mark(&self, at: Point, text: &str, window: &Window) -> Mark {
        Mark::Text {
            at,
            text: text.to_owned(),
            color: self.color,
            size: markup::TEXT_SIZE * self.size_factor() / self.fit_in(window).k,
        }
    }

    /// End the text being typed, keeping it as a mark.
    pub(super) fn finish_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Draft::Text { at, text }) = self.draft.take() {
            if text.trim().is_empty() {
                self.refresh_shown(window);
            } else {
                let mark = self.text_mark(at, &text, window);

                self.edit(|edits| edits.marks.push(mark), window, cx);
            }
        }
    }

    pub(super) fn on_picture_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        let fit = self.fit_in(window);

        self.finish_text(window, cx);

        let Some(tool) = self.tool.filter(|_| fit.contains(at)) else {
            if fit.pannable {
                // Zoomed in: move the picture around.
                self.panning = Some(at);
                cx.notify();
            } else {
                // Around the picture, or with no tool: move the window.
                window.start_window_move();
            }
            return;
        };
        let from = fit.to_picture(at);

        self.draft = Some(match tool {
            Tool::Pen | Tool::Highlighter => Draft::Line {
                tool,
                points: vec![from],
            },
            Tool::Text => Draft::Text {
                at: from,
                text: String::new(),
            },
            Tool::Arrow
            | Tool::Line
            | Tool::Box
            | Tool::Ellipse
            | Tool::Step
            | Tool::Magnify
            | Tool::Hide
            | Tool::Crop => Draft::Drag {
                tool,
                from,
                to: from,
            },
        });
        cx.notify();
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(slider) = self.sliding {
            self.slide(slider, event.position.x, cx);
            return;
        }

        let fit = self.fit_in(window);
        let position = (f32::from(event.position.x), f32::from(event.position.y));

        if let Some(last) = self.panning {
            self.pan.0 += position.0 - last.0;
            self.pan.1 += position.1 - last.1;
            self.pan = self.fit_in(window).pan;
            self.panning = Some(position);
            cx.notify();
            return;
        }

        if event.pressed_button != Some(MouseButton::Left) {
            self.track_color(fit, position, cx);
            return;
        }

        let at = fit.to_picture(position);

        match &mut self.draft {
            Some(Draft::Line { points, .. }) => {
                // Skip moves under a window pixel: they add points, not detail.
                if points
                    .last()
                    .is_none_or(|last| (last.0 - at.0).hypot(last.1 - at.1) * fit.k >= 1.0)
                {
                    points.push(at);
                    cx.notify();
                }
            }
            Some(Draft::Drag { to, .. }) => {
                *to = at;
                cx.notify();
            }
            _ => {}
        }
    }

    /// Remember the colour of the pixel under the pointer, for the action bar.
    fn track_color(&mut self, fit: Fit, position: (f32, f32), cx: &mut Context<Self>) {
        if !fit.contains(position) {
            return;
        }

        let (x, y) = fit.to_picture(position);
        let (width, height) = self.shown.dimensions();
        let column = (x as u32)
            .saturating_sub(fit.area.left)
            .min(width.saturating_sub(1));
        let row = (y as u32)
            .saturating_sub(fit.area.top)
            .min(height.saturating_sub(1));
        let [r, g, b, _] = self.shown.get_pixel(column, row).0;

        if self.hover_color != Some([r, g, b]) {
            self.hover_color = Some([r, g, b]);
            cx.notify();
        }
    }

    pub(super) fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.end_slide(window, cx) {
            return;
        }
        if self.panning.take().is_some() {
            cx.notify();
            return;
        }

        let k = self.fit_in(window).k;
        let within = self.edits().shown_area(&self.picture);
        let draft = match self.draft.take() {
            Some(Draft::Text { at, text }) => {
                // Typing goes on after the click.
                self.draft = Some(Draft::Text { at, text });
                return;
            }
            Some(draft) => draft,
            None => return,
        };
        let color = self.color;
        let factor = self.size_factor();
        let width = markup::PEN_WIDTH * factor / k;
        // A mark to add, or the area to crop to.
        let finished: Option<Result<Mark, Area>> = match draft {
            Draft::Line {
                tool: Tool::Highlighter,
                points,
            } => Some(Ok(Mark::Highlight {
                points,
                width: markup::HIGHLIGHT_WIDTH * factor / k,
            })),
            Draft::Line { points, .. } => Some(Ok(Mark::Pen {
                points,
                color,
                width,
            })),
            Draft::Drag {
                tool: Tool::Arrow,
                from,
                to,
            } => ((to.0 - from.0).hypot(to.1 - from.1) * k >= 6.0).then_some(Ok(Mark::Arrow {
                from,
                to,
                color,
                width,
            })),
            Draft::Drag {
                tool: Tool::Line,
                from,
                to,
            } => ((to.0 - from.0).hypot(to.1 - from.1) * k >= 4.0).then_some(Ok(Mark::Line {
                from,
                to,
                color,
                width,
            })),
            Draft::Drag {
                tool: Tool::Step,
                to,
                ..
            } => Some(Ok(Mark::Step {
                at: to,
                number: self.edits().next_step(),
                color,
                radius: markup::STEP_RADIUS * factor / k,
            })),
            Draft::Drag { tool, from, to } => {
                Area::between(from, to, within).map(|area| match tool {
                    Tool::Crop => Err(area),
                    Tool::Hide => Ok(Mark::Hide(area)),
                    Tool::Ellipse => Ok(Mark::Ellipse { area, color, width }),
                    Tool::Magnify => Ok(Mark::Magnify {
                        area,
                        zoom: markup::MAGNIFY_ZOOM,
                        color,
                        width,
                    }),
                    _ => Ok(Mark::Box { area, color, width }),
                })
            }
            Draft::Text { .. } => None,
        };

        match finished {
            Some(Ok(mark)) => self.edit(|edits: &mut Edits| edits.marks.push(mark), window, cx),
            Some(Err(area)) => {
                self.edit(|edits| edits.crop = Some(area), window, cx);
                // One crop at a time: the picture just changed size under the pointer.
                self.tool = None;
            }
            None => cx.notify(),
        }
    }

    /// Scrolling moves a zoomed picture; with Ctrl (Cmd), it zooms around the pointer.
    pub(super) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (dx, dy) = match event.delta {
            ScrollDelta::Pixels(delta) => (f32::from(delta.x), f32::from(delta.y)),
            ScrollDelta::Lines(delta) => (delta.x * 40.0, delta.y * 40.0),
        };

        if event.modifiers.control || event.modifiers.platform {
            if dy != 0.0 {
                let at = (f32::from(event.position.x), f32::from(event.position.y));

                self.zoom_step(dy > 0.0, Some(at), window, cx);
            }
            return;
        }

        let before = self.pan;

        self.pan.0 += dx;
        self.pan.1 += dy;
        self.pan = self.fit_in(window).pan;

        if self.pan != before {
            cx.notify();
        }
    }

    /// Typing into a text mark; false when the key is not for the text.
    pub(super) fn type_text(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(Draft::Text { text, .. }) = &mut self.draft else {
            return false;
        };
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;

        if modifiers.control || modifiers.platform {
            return false;
        }

        match keystroke.key.as_str() {
            "escape" => {
                self.draft = None;
                self.refresh_shown(window);
            }
            "enter" if modifiers.shift => text.push('\n'),
            "enter" => self.finish_text(window, cx),
            "backspace" => {
                text.pop();
            }
            _ => match keystroke.key_char.as_deref() {
                Some(typed) if !typed.chars().any(char::is_control) => text.push_str(typed),
                _ => return true,
            },
        }

        if matches!(self.draft, Some(Draft::Text { .. })) {
            self.refresh_shown(window);
        }
        cx.notify();
        true
    }

    /// Painted over the picture, kept on the stage: the mark being drawn until it is
    /// finished, the OCR line boxes and the mark hovered in the layers list.
    pub(super) fn overlay_layer(&self, fit: Fit, window: &Window) -> impl IntoElement {
        let draft = self.draft.clone();
        let color = Hsla::from(rgb(to_u32(self.color)));
        let hide_style = self.hide_style;
        let factor = self.size_factor();
        let lines = self
            .text_panel
            .as_ref()
            .filter(|panel| panel.overlay && self.panel == Some(Tab::Text))
            .map(|panel| panel.line_areas())
            .unwrap_or_default();
        let hovered = self
            .hovered_layer
            .filter(|_| self.panel == Some(Tab::Layers))
            .and_then(|index| self.edits().marks.get(index))
            .map(|mark| mark.extent());
        let stage = stage_bounds(Self::viewport(window), self.panel.is_some());

        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.with_content_mask(Some(ContentMask { bounds: stage }), |window| {
                    for line in lines {
                        paint_line_box(window, fit, line);
                    }

                    if let Some((left, top, right, bottom)) = hovered {
                        let bounds = Bounds::from_corners(
                            fit.to_window((left, top)),
                            fit.to_window((right, bottom)),
                        )
                        .dilate(px(3.));

                        window.paint_quad(quad(
                            bounds,
                            px(4.),
                            rgba(0x3b82f61f),
                            px(1.5),
                            rgba(0x60a5faff),
                            BorderStyle::Dashed,
                        ));
                    }

                    if let Some(draft) = draft {
                        paint_draft(window, fit, draft, (color, factor), hide_style);
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}

/// A recognised line's box, kept on the shown picture.
fn paint_line_box(window: &mut Window, fit: Fit, line: Area) {
    let shown = fit.area;
    let left = line.left.max(shown.left);
    let top = line.top.max(shown.top);
    let right = line.right().min(shown.right());
    let bottom = line.bottom().min(shown.bottom());

    if right <= left || bottom <= top {
        return;
    }

    let area = Area {
        left,
        top,
        width: right - left,
        height: bottom - top,
    };
    let bounds = fit.bounds(area).dilate(px(2.));

    window.paint_quad(quad(
        bounds,
        px(3.),
        rgba(0x4ade801a),
        px(1.),
        rgba(0x4ade80cc),
        BorderStyle::Solid,
    ));
}

/// Paint the mark being drawn, in `color` at the size `factor`.
fn paint_draft(
    window: &mut Window,
    fit: Fit,
    draft: Draft,
    (color, factor): (Hsla, f32),
    hide_style: CoverStyle,
) {
    let pen = markup::PEN_WIDTH * factor;

    match draft {
        Draft::Line { tool, points } => {
            let (width, color) = if tool == Tool::Highlighter {
                (
                    markup::HIGHLIGHT_WIDTH * factor,
                    Hsla::from(rgb(to_u32(markup::HIGHLIGHT))).opacity(0.45),
                )
            } else {
                (pen, color)
            };
            let mut path = PathBuilder::stroke(px(width));

            for (index, at) in points.iter().enumerate() {
                if index == 0 {
                    path.move_to(fit.to_window(*at));
                } else {
                    path.line_to(fit.to_window(*at));
                }
            }
            if let [only] = points.as_slice() {
                path.line_to(fit.to_window((only.0 + 0.5 / fit.k, only.1)));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
        Draft::Drag {
            tool: Tool::Arrow,
            from,
            to,
        } => {
            let head = markup::arrow_head(from, to, pen / fit.k);
            let mut shaft = PathBuilder::stroke(px(pen));

            shaft.move_to(fit.to_window(from));
            shaft.line_to(
                fit.to_window(((head[1].0 + head[2].0) / 2.0, (head[1].1 + head[2].1) / 2.0)),
            );
            if let Ok(path) = shaft.build() {
                window.paint_path(path, color);
            }

            let mut tip = PathBuilder::fill();

            tip.move_to(fit.to_window(head[0]));
            tip.line_to(fit.to_window(head[1]));
            tip.line_to(fit.to_window(head[2]));
            tip.close();
            if let Ok(path) = tip.build() {
                window.paint_path(path, color);
            }
        }
        Draft::Drag {
            tool: Tool::Line,
            from,
            to,
        } => {
            let mut line = PathBuilder::stroke(px(pen));

            line.move_to(fit.to_window(from));
            line.line_to(fit.to_window(to));
            if let Ok(path) = line.build() {
                window.paint_path(path, color);
            }
        }
        Draft::Drag {
            tool: Tool::Step,
            to,
            ..
        } => {
            // The circle where it will land (its number is drawn when it is placed).
            let centre = fit.to_window(to);
            let r = markup::STEP_RADIUS * factor;

            window.paint_quad(quad(
                Bounds::new(
                    point(centre.x - px(r), centre.y - px(r)),
                    size(px(2.0 * r), px(2.0 * r)),
                ),
                px(r),
                color,
                px(0.),
                color,
                BorderStyle::Solid,
            ));
        }
        Draft::Drag { tool, from, to } => {
            let Some(area) = Area::between(from, to, fit.area) else {
                return;
            };
            let bounds = fit.bounds(area);

            match tool {
                Tool::Box => {
                    let mut frame = outline(bounds, color, BorderStyle::Solid);

                    frame.border_widths = px(pen).into();
                    window.paint_quad(frame);
                }
                Tool::Magnify => {
                    let mut frame = outline(bounds, color, BorderStyle::Solid);

                    frame.border_widths = px(pen).into();
                    window.paint_quad(fill(bounds, rgba(0xffffff1f)));
                    window.paint_quad(frame);
                }
                Tool::Ellipse => {
                    // An ellipse as a closed line of short segments.
                    let (cx, cy) = (
                        (bounds.left() + bounds.right()) / 2.0,
                        (bounds.top() + bounds.bottom()) / 2.0,
                    );
                    let (rx, ry) = (
                        f32::from(bounds.size.width) / 2.0,
                        f32::from(bounds.size.height) / 2.0,
                    );
                    let mut path = PathBuilder::stroke(px(pen));

                    for step in 0..=48 {
                        let angle = step as f32 / 48.0 * std::f32::consts::TAU;
                        let at = point(cx + px(rx * angle.cos()), cy + px(ry * angle.sin()));

                        if step == 0 {
                            path.move_to(at);
                        } else {
                            path.line_to(at);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
                Tool::Hide => {
                    let cover = match hide_style {
                        CoverStyle::Solid => rgba(0x111111e6),
                        CoverStyle::Pixelate => rgba(0x52525be6),
                    };

                    window.paint_quad(fill(bounds, cover));
                    window.paint_quad(outline(bounds, rgba(0xffffff99), BorderStyle::Dashed));
                }
                _ => {
                    // Crop: dim what will be cut away.
                    let all = fit.bounds(fit.area);
                    let shade = rgba(0x000000a0);
                    let (top, bottom) = (bounds.top(), bounds.bottom());

                    for part in [
                        Bounds::from_corners(all.origin, point(all.right(), top)),
                        Bounds::from_corners(point(all.left(), bottom), all.bottom_right()),
                        Bounds::from_corners(point(all.left(), top), point(bounds.left(), bottom)),
                        Bounds::from_corners(
                            point(bounds.right(), top),
                            point(all.right(), bottom),
                        ),
                    ] {
                        window.paint_quad(fill(part, shade));
                    }
                    window.paint_quad(outline(bounds, rgba(0xffffffff), BorderStyle::Dashed));
                }
            }
        }
        Draft::Text { at, text } => {
            // The text itself is in the picture; this is the caret after it.
            let text_size = markup::TEXT_SIZE * factor / fit.k;
            let (widths, line) = markup::text_extent(&text, text_size);
            let last = widths.len().saturating_sub(1);
            let x = at.0 + widths.last().copied().unwrap_or(0.0);
            let y = at.1 + last as f32 * line;

            window.paint_quad(fill(
                Bounds::new(
                    fit.to_window((x, y)),
                    size(px(2.), px(markup::TEXT_SIZE * factor * 1.2)),
                ),
                color,
            ));
        }
    }
}
