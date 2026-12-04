//! The picture just taken with the desktop's own screenshot tool (`[snip] overlay`, GNOME by
//! default), in a window with Aujar Snip's actions: mark-up tools along the top (pen,
//! highlighter, arrow, box, text, hide, crop), and Copy, Extract Text, Auto-Redact, Pin and
//! Save along the bottom. The picture is already on the clipboard when the window opens, as on
//! Windows, and every edit copies the edited picture again.
//!
//! | Key | Action |
//! |---|---|
//! | 1 to 7 | pen, highlighter, arrow, box, text, hide, crop (again: put the tool down) |
//! | Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y | undo, redo |
//! | Ctrl+C, Enter | copy the picture as shown |
//! | T | copy the text in it |
//! | R | Auto-Redact (again: undo) |
//! | P | pin it above other windows |
//! | Ctrl+S | save a PNG |
//! | Esc | stop typing / put the tool down / close |
//!
//! While typing a text mark, keys type; Enter ends the mark (Shift+Enter: new line).

use crate::markup::{self, Area, COLORS, Edits, History, Mark, Point, Rgb, Tool};
use crate::snip::{self, copy_with_tool, notify, png, preview, render_image};
use aujar_text_extractor::redact::CoverStyle;
use gpui::{
    App, BorderStyle, Bounds, Context, CursorStyle, FocusHandle, Focusable, Hsla, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, RenderImage,
    SharedString, Stateful, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowKind, WindowOptions, canvas, div, fill, img, outline, point, prelude::*, px, rgb, rgba,
    size, svg,
};
use image::RgbaImage;
use std::sync::Arc;

/// Height of the action bar under the picture, in window pixels.
const BAR_H: f32 = 60.0;
/// Height of the mark-up tools above the picture.
const TOOLS_H: f32 = 44.0;
/// Space around the picture.
const PAD: f32 = 8.0;
/// The bars' buttons must fit, however small the picture.
const MIN_W: f32 = 640.0;
const MIN_PICTURE_H: f32 = 120.0;
/// Largest share of the screen the window takes.
const MAX_SCREEN_SHARE: f32 = 0.85;

const PANEL: u32 = 0x18181bff;
const PANEL_BORDER: u32 = 0xffffff24;

/// The window size for a `picture` (device pixels) shown at `scale` on a `screen` (window
/// pixels): the picture at its real size plus the bars, within limits.
pub(crate) fn window_size(picture: (u32, u32), scale: f32, screen: (f32, f32)) -> (f32, f32) {
    let scale = scale.max(0.5);
    let (w, h) = (picture.0 as f32 / scale, picture.1 as f32 / scale);

    (
        (w + 2.0 * PAD).max(MIN_W).min(screen.0 * MAX_SCREEN_SHARE),
        (h.max(MIN_PICTURE_H) + 2.0 * PAD + TOOLS_H + BAR_H).min(screen.1 * MAX_SCREEN_SHARE),
    )
}

/// Where the shown picture sits in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    /// Window position of the shown picture's top-left corner.
    x: f32,
    y: f32,
    /// Window pixels per picture pixel.
    k: f32,
    /// The part of the full picture that is shown (the crop).
    area: Area,
}

impl Fit {
    /// Fit `area` of the picture into the window `viewport`, between the bars, as large as it
    /// fits (like `object-fit: contain`).
    fn new(area: Area, viewport: (f32, f32)) -> Self {
        let room_w = (viewport.0 - 2.0 * PAD).max(1.0);
        let room_h = (viewport.1 - TOOLS_H - BAR_H - 2.0 * PAD).max(1.0);
        let (w, h) = (area.width.max(1) as f32, area.height.max(1) as f32);
        let k = (room_w / w).min(room_h / h);

        Self {
            x: PAD + (room_w - w * k) / 2.0,
            y: TOOLS_H + PAD + (room_h - h * k) / 2.0,
            k,
            area,
        }
    }

    /// The picture pixel under window position `at`, kept on the shown picture.
    fn to_picture(self, at: (f32, f32)) -> Point {
        let x = self.area.left as f32 + (at.0 - self.x) / self.k;
        let y = self.area.top as f32 + (at.1 - self.y) / self.k;

        (
            x.clamp(self.area.left as f32, self.area.right() as f32),
            y.clamp(self.area.top as f32, self.area.bottom() as f32),
        )
    }

    fn to_window(self, at: Point) -> gpui::Point<gpui::Pixels> {
        point(
            px(self.x + (at.0 - self.area.left as f32) * self.k),
            px(self.y + (at.1 - self.area.top as f32) * self.k),
        )
    }

    fn contains(self, at: (f32, f32)) -> bool {
        let (w, h) = (
            self.area.width as f32 * self.k,
            self.area.height as f32 * self.k,
        );

        at.0 >= self.x && at.1 >= self.y && at.0 <= self.x + w && at.1 <= self.y + h
    }

    fn bounds(self, area: Area) -> Bounds<gpui::Pixels> {
        let from = (area.left as f32, area.top as f32);
        let to = (area.right() as f32, area.bottom() as f32);

        Bounds::from_corners(self.to_window(from), self.to_window(to))
    }
}

/// A mark being drawn.
#[derive(Debug, Clone)]
enum Draft {
    /// Pen or highlighter: the points so far.
    Line { tool: Tool, points: Vec<Point> },
    /// Arrow, box, hide or crop: from where the drag started to the pointer.
    Drag { tool: Tool, from: Point, to: Point },
    /// Text being typed at a point.
    Text { at: Point, text: String },
}

/// Auto-Redact's result.
struct Redacted {
    picture: RgbaImage,
    count: usize,
}

#[derive(Clone, Copy)]
enum Busy {
    Text,
    Redact,
}

pub(crate) struct SnipResult {
    /// As taken.
    picture: RgbaImage,
    redacted: Option<Redacted>,
    history: History,
    /// The picture (redacted when redacted) with the marks, uncropped.
    marked: RgbaImage,
    /// What the window shows and the actions use: `marked`, cropped, with the text being typed.
    shown: RgbaImage,
    render: Arc<RenderImage>,
    tool: Option<Tool>,
    color: Rgb,
    draft: Option<Draft>,
    /// How redactions look (the Auto-Redact setting).
    hide_style: CoverStyle,
    /// Counts the edits, so an older picture's copy does not land after a newer one.
    copies: u64,
    busy: Option<Busy>,
    message: Option<String>,
    focus_handle: FocusHandle,
    /// Fitted to the display's scale on the first draw.
    sized: bool,
}

impl Focusable for SnipResult {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Show `picture` with the snip actions.
pub(crate) fn open(cx: &mut App, picture: RgbaImage) {
    let screen = cx.primary_display().map_or((1280.0, 800.0), |display| {
        let bounds = display.bounds();

        (f32::from(bounds.size.width), f32::from(bounds.size.height))
    });
    // At a guessed 100 %; corrected on the first draw for the display's real scale.
    let (width, height) = window_size(picture.dimensions(), 1.0, screen);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        ))),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Opaque,
        kind: WindowKind::Normal,
        is_movable: true,
        focus: true,
        show: true,
        app_id: Some("aujar".into()),
        ..Default::default()
    };
    let hide_style = aujar_config::Settings::load_or_default()
        .snip
        .redact_style
        .parse()
        .unwrap_or_default();

    let _ = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| SnipResult {
            render: render_image(&picture),
            marked: picture.clone(),
            shown: picture.clone(),
            picture,
            redacted: None,
            history: History::default(),
            tool: None,
            color: COLORS[0],
            draft: None,
            hide_style,
            copies: 0,
            busy: None,
            message: Some("Copied to the clipboard".to_owned()),
            focus_handle: cx.focus_handle(),
            sized: false,
        });
        let focus = view.read(cx).focus_handle.clone();

        window.focus(&focus, cx);
        window.activate_window();

        view
    });
}

impl SnipResult {
    /// The picture the marks are drawn on: the redacted one when it was redacted.
    fn base(&self) -> &RgbaImage {
        self.redacted
            .as_ref()
            .map_or(&self.picture, |redacted| &redacted.picture)
    }

    fn edits(&self) -> &Edits {
        self.history.now()
    }

    /// Where the picture is in a window of `viewport` size.
    fn fit(&self, viewport: (f32, f32)) -> Fit {
        Fit::new(self.edits().shown_area(&self.picture), viewport)
    }

    fn fit_in(&self, window: &Window) -> Fit {
        let viewport = window.viewport_size();

        self.fit((f32::from(viewport.width), f32::from(viewport.height)))
    }

    // ---- Keeping the picture up to date --------------------------------------------------

    /// Draw every mark again from the base (after undo, redo, a crop or Auto-Redact).
    fn redraw_all(&mut self, window: &mut Window) {
        self.marked = markup::draw_all(self.base(), &self.edits().marks, self.hide_style);
        self.refresh_shown(window);
    }

    /// Rebuild what is shown from `marked`, with the text being typed.
    fn refresh_shown(&mut self, window: &mut Window) {
        let crop = self.edits().crop;

        self.shown = match &self.draft {
            Some(Draft::Text { at, text }) if !text.is_empty() => {
                let mut picture = self.marked.clone();

                markup::draw(
                    &mut picture,
                    &self.text_mark(*at, text, window),
                    self.hide_style,
                );
                markup::crop(&picture, crop)
            }
            _ => markup::crop(&self.marked, crop),
        };

        let render = render_image(&self.shown);
        let old = std::mem::replace(&mut self.render, render);

        // The old frame is no longer drawn: free its GPU memory.
        let _ = window.drop_image(old);
    }

    /// Make an edit, show it and copy the result.
    fn edit(
        &mut self,
        change: impl FnOnce(&mut Edits),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marks_before = self.edits().marks.len();
        let crop_before = self.edits().crop;

        self.history.change(change);

        let edits = self.edits();
        // Only a mark added on top: draw just that one.
        let added = (edits.crop == crop_before && edits.marks.len() == marks_before + 1)
            .then(|| edits.marks.last().cloned())
            .flatten();

        if let Some(mark) = added {
            markup::draw(&mut self.marked, &mark, self.hide_style);
            self.refresh_shown(window);
        } else {
            self.redraw_all(window);
        }

        self.copy_in_background(window, cx);
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = None;

        if self.history.undo() {
            self.redraw_all(window);
            self.copy_in_background(window, cx);
        }
    }

    fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = None;

        if self.history.redo() {
            self.redraw_all(window);
            self.copy_in_background(window, cx);
        }
    }

    /// Put the edited picture on the clipboard, off the UI thread (encoding takes a moment).
    fn copy_in_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copies += 1;

        let generation = self.copies;
        let picture = self.shown.clone();

        self.message = Some("Copying\u{2026}".to_owned());
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move { png(&picture) })
                .await;

            let _ = this.update(cx, |this, cx| {
                // A newer edit is on its way.
                if this.copies != generation {
                    return;
                }

                this.message = Some(match bytes.and_then(|b| copy_with_tool(&b, "image/png")) {
                    Ok(()) => "Copied to the clipboard".to_owned(),
                    Err(error) => error,
                });
                cx.notify();
            });
        })
        .detach();
    }

    // ---- Drawing with the mouse ----------------------------------------------------------

    fn text_mark(&self, at: Point, text: &str, window: &Window) -> Mark {
        Mark::Text {
            at,
            text: text.to_owned(),
            color: self.color,
            size: markup::TEXT_SIZE / self.fit_in(window).k,
        }
    }

    fn pick_tool(&mut self, tool: Option<Tool>, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);
        self.draft = None;
        // Picking the tool in hand puts it down.
        self.tool = if tool == self.tool { None } else { tool };
        cx.notify();
    }

    fn pick_color(&mut self, color: Rgb, window: &mut Window, cx: &mut Context<Self>) {
        self.color = color;

        // Recolours the text being typed.
        if matches!(self.draft, Some(Draft::Text { .. })) {
            self.refresh_shown(window);
        }
        cx.notify();
    }

    /// End the text being typed, keeping it as a mark.
    fn finish_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Draft::Text { at, text }) = self.draft.take() {
            if text.trim().is_empty() {
                self.refresh_shown(window);
            } else {
                let mark = self.text_mark(at, &text, window);

                self.edit(|edits| edits.marks.push(mark), window, cx);
            }
        }
    }

    fn on_picture_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        let fit = self.fit_in(window);

        self.finish_text(window, cx);

        let Some(tool) = self.tool.filter(|_| fit.contains(at)) else {
            // Around the picture, or with no tool: move the window.
            window.start_window_move();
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
            Tool::Arrow | Tool::Box | Tool::Hide | Tool::Crop => Draft::Drag {
                tool,
                from,
                to: from,
            },
        });
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }

        let fit = self.fit_in(window);
        let at = fit.to_picture((f32::from(event.position.x), f32::from(event.position.y)));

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

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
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

        let width = markup::PEN_WIDTH / k;
        // A mark to add, or the area to crop to.
        let finished: Option<Result<Mark, Area>> = match draft {
            Draft::Line {
                tool: Tool::Highlighter,
                points,
            } => Some(Ok(Mark::Highlight {
                points,
                width: markup::HIGHLIGHT_WIDTH / k,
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
            Draft::Drag { tool, from, to } => {
                Area::between(from, to, within).map(|area| match tool {
                    Tool::Crop => Err(area),
                    Tool::Hide => Ok(Mark::Hide(area)),
                    _ => Ok(Mark::Box { area, color, width }),
                })
            }
            Draft::Text { .. } => None,
        };

        match finished {
            Some(Ok(mark)) => self.edit(|edits| edits.marks.push(mark), window, cx),
            Some(Err(area)) => {
                self.edit(|edits| edits.crop = Some(area), window, cx);
                // One crop at a time: the picture just changed size under the pointer.
                self.tool = None;
            }
            None => cx.notify(),
        }
    }

    /// Typing into a text mark; false when the key is not for the text.
    fn type_text(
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

    // ---- Actions -------------------------------------------------------------------------

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);

        let copied = png(&self.shown).and_then(|bytes| copy_with_tool(&bytes, "image/png"));

        // Supersedes any copy still being made in the background.
        self.copies += 1;
        self.message = Some(match copied {
            Ok(()) if self.redacted.is_some() => "Redacted picture copied".to_owned(),
            Ok(()) => "Copied to the clipboard".to_owned(),
            Err(error) => error,
        });
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);

        match snip::save_png(&self.shown) {
            Ok(path) => {
                notify("Snip saved", &path.display().to_string());
                window.remove_window();
            }
            Err(error) => {
                self.message = Some(error);
                cx.notify();
            }
        }
    }

    fn pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);
        crate::pin::open(cx, self.shown.clone());
        window.remove_window();
    }

    fn extract_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }

        self.finish_text(window, cx);

        let picture = image::DynamicImage::ImageRgba8(self.shown.clone());
        let settings = aujar_config::Settings::load_or_default().text_extractor;
        let options = aujar_text_extractor::Options {
            engine: settings.engine.parse().unwrap_or_default(),
            languages: settings.languages,
            single_line: settings.single_line,
            backend: aujar_text_extractor::Backend::Auto,
        };

        self.busy = Some(Busy::Text);
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let extracted = aujar_text_extractor::extract_from_image(&picture, &options)
                        .map_err(|error| format!("{error:#}"))?;

                    if !extracted.text.is_empty() {
                        copy_with_tool(extracted.text.as_bytes(), "text/plain;charset=utf-8")?;
                    }

                    Ok::<_, String>(extracted)
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;

                match result {
                    Ok(extracted) if !extracted.text.is_empty() => {
                        notify("Text copied", &preview(&extracted.text, 120));
                        window.remove_window();
                    }
                    Ok(extracted) => {
                        this.message =
                            Some(format!("No text found ({})", extracted.languages.join("+")));
                    }
                    Err(error) => this.message = Some(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_redact(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }

        self.finish_text(window, cx);

        if self.redacted.take().is_some() {
            self.redraw_all(window);
            self.copy_in_background(window, cx);
            return;
        }

        let picture = self.picture.clone();
        let all = aujar_config::Settings::load_or_default();
        let style = all.snip.redact_style.parse().unwrap_or_default();
        let (languages, engine) = (
            all.text_extractor.languages,
            all.text_extractor.engine.parse().unwrap_or_default(),
        );

        self.busy = Some(Busy::Redact);
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    aujar_text_extractor::redact_image(&picture, &languages, engine, style)
                        .map_err(|error| format!("{error:#}"))
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = None;

                match result {
                    Ok((covered, count)) => {
                        this.redacted = Some(Redacted {
                            picture: covered,
                            count,
                        });
                        this.redraw_all(window);
                        this.copy_in_background(window, cx);
                        this.message = Some(if count == 0 {
                            "Nothing sensitive found. Check before sharing.".to_owned()
                        } else {
                            format!(
                                "Covered {count} item{} and copied. R undoes.",
                                if count == 1 { "" } else { "s" }
                            )
                        });
                    }
                    Err(error) => this.message = Some(error),
                }

                cx.notify();
            });
        })
        .detach();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.type_text(event, window, cx) {
            return;
        }

        let modifiers = &event.keystroke.modifiers;
        let ctrl = modifiers.control || modifiers.platform;
        let key = event.keystroke.key.as_str();

        match key {
            "escape" if self.draft.is_some() => {
                self.draft = None;
                cx.notify();
            }
            "escape" if self.tool.is_some() => self.pick_tool(None, window, cx),
            "escape" => window.remove_window(),
            "z" if ctrl && modifiers.shift => self.redo(window, cx),
            "z" if ctrl => self.undo(window, cx),
            "y" if ctrl => self.redo(window, cx),
            "enter" => self.copy(window, cx),
            "c" if ctrl => self.copy(window, cx),
            "s" if ctrl => self.save(window, cx),
            "t" if !ctrl => self.extract_text(window, cx),
            "r" if !ctrl => self.toggle_redact(window, cx),
            "p" if !ctrl => self.pin(window, cx),
            _ if !ctrl => {
                if let Some(tool) = Tool::for_key(key) {
                    self.pick_tool(Some(tool), window, cx);
                }
            }
            _ => {}
        }
    }

    // ---- Drawing the window --------------------------------------------------------------

    fn icon(path: &'static str, color: impl Into<Hsla>) -> impl IntoElement {
        svg()
            .path(path)
            .size(px(15.))
            .flex_shrink_0()
            .text_color(color)
    }

    fn button(
        id: impl Into<gpui::ElementId>,
        icon: &'static str,
        label: &'static str,
        (bg, hover, fg): (u32, u32, u32),
    ) -> Stateful<gpui::Div> {
        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .px_2p5()
            .py_1p5()
            .rounded_md()
            .cursor(CursorStyle::PointingHand)
            .text_sm()
            .text_color(rgb(fg))
            .bg(rgba(bg))
            .hover(move |b| b.bg(rgba(hover)))
            .child(Self::icon(icon, rgb(fg)))
            .when(!label.is_empty(), |b| b.child(label))
    }

    fn tools_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colored = self.tool.is_none_or(Tool::uses_color);
        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h(px(TOOLS_H))
            .px_3()
            .bg(rgba(PANEL))
            .border_b_1()
            .border_color(rgba(PANEL_BORDER));

        for tool in Tool::ALL {
            let active = self.tool == Some(tool);

            bar = bar.child(
                Self::button(
                    SharedString::from(format!("tool-{}", tool.name())),
                    tool.icon(),
                    "",
                    if active { ACTIVE } else { PLAIN },
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.pick_tool(Some(tool), window, cx)),
                ),
            );
        }

        bar = bar.child(div().w(px(1.)).h(px(20.)).mx_2().bg(rgba(PANEL_BORDER)));

        for color in COLORS {
            let selected = self.color == color;

            bar = bar.child(
                div()
                    .id(SharedString::from(format!(
                        "color-{:02x}{:02x}{:02x}",
                        color[0], color[1], color[2]
                    )))
                    .size(px(18.))
                    .mx(px(2.))
                    .rounded_full()
                    .cursor(CursorStyle::PointingHand)
                    .bg(rgb(to_u32(color)))
                    .border_2()
                    .border_color(rgba(if selected { 0xffffffff } else { 0xffffff30 }))
                    .when(!colored, |d| d.opacity(0.35))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.pick_color(color, window, cx)),
                    ),
            );
        }

        let dim = |on: bool| if on { PLAIN } else { DISABLED };

        bar.child(
            // The empty middle moves the window.
            div()
                .id("tools-space")
                .flex_1()
                .h_full()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()),
        )
        .child(
            Self::button(
                "tool-undo",
                "icons/undo.svg",
                "",
                dim(self.history.can_undo()),
            )
            .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))),
        )
        .child(
            Self::button(
                "tool-redo",
                "icons/redo.svg",
                "",
                dim(self.history.can_redo()),
            )
            .on_click(cx.listener(|this, _, window, cx| this.redo(window, cx))),
        )
    }

    /// The mark being drawn, painted over the picture until it is finished.
    fn draft_layer(&self, fit: Fit) -> impl IntoElement {
        let draft = self.draft.clone();
        let color = Hsla::from(rgb(to_u32(self.color)));
        let hide_style = self.hide_style;

        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let Some(draft) = draft else {
                    return;
                };

                match draft {
                    Draft::Line { tool, points } => {
                        let (width, color) = if tool == Tool::Highlighter {
                            (
                                markup::HIGHLIGHT_WIDTH,
                                Hsla::from(rgb(to_u32(markup::HIGHLIGHT))).opacity(0.45),
                            )
                        } else {
                            (markup::PEN_WIDTH, color)
                        };
                        let mut path = PathBuilder::stroke(px(width));

                        for (index, at) in points.iter().enumerate() {
                            if index == 0 {
                                path.move_to(fit.to_window(*at));
                            } else {
                                path.line_to(fit.to_window(*at));
                            }
                        }
                        if points.len() == 1 {
                            path.line_to(fit.to_window((points[0].0 + 0.5 / fit.k, points[0].1)));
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
                        let head = markup::arrow_head(from, to, markup::PEN_WIDTH / fit.k);
                        let mut shaft = PathBuilder::stroke(px(markup::PEN_WIDTH));

                        shaft.move_to(fit.to_window(from));
                        shaft.line_to(fit.to_window((
                            (head[1].0 + head[2].0) / 2.0,
                            (head[1].1 + head[2].1) / 2.0,
                        )));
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
                    Draft::Drag { tool, from, to } => {
                        let Some(area) = Area::between(from, to, fit.area) else {
                            return;
                        };
                        let bounds = fit.bounds(area);

                        match tool {
                            Tool::Box => {
                                let mut quad = outline(bounds, color, BorderStyle::Solid);

                                quad.border_widths = px(markup::PEN_WIDTH).into();
                                window.paint_quad(quad);
                            }
                            Tool::Hide => {
                                let cover = match hide_style {
                                    CoverStyle::Solid => rgba(0x111111e6),
                                    CoverStyle::Pixelate => rgba(0x52525be6),
                                };

                                window.paint_quad(fill(bounds, cover));
                                window.paint_quad(outline(
                                    bounds,
                                    rgba(0xffffff99),
                                    BorderStyle::Dashed,
                                ));
                            }
                            _ => {
                                // Crop: dim what will be cut away.
                                let all = fit.bounds(fit.area);
                                let shade = rgba(0x000000a0);
                                let (top, bottom) = (bounds.top(), bounds.bottom());

                                for part in [
                                    Bounds::from_corners(all.origin, point(all.right(), top)),
                                    Bounds::from_corners(
                                        point(all.left(), bottom),
                                        all.bottom_right(),
                                    ),
                                    Bounds::from_corners(
                                        point(all.left(), top),
                                        point(bounds.left(), bottom),
                                    ),
                                    Bounds::from_corners(
                                        point(bounds.right(), top),
                                        point(all.right(), bottom),
                                    ),
                                ] {
                                    window.paint_quad(fill(part, shade));
                                }
                                window.paint_quad(outline(
                                    bounds,
                                    rgba(0xffffffff),
                                    BorderStyle::Dashed,
                                ));
                            }
                        }
                    }
                    Draft::Text { at, text } => {
                        // The text itself is in the picture; this is the caret after it.
                        let text_size = markup::TEXT_SIZE / fit.k;
                        let (widths, line) = markup::text_extent(&text, text_size);
                        let last = widths.len().saturating_sub(1);
                        let x = at.0 + widths.last().copied().unwrap_or(0.0);
                        let y = at.1 + last as f32 * line;
                        let top = fit.to_window((x, y));

                        window.paint_quad(fill(
                            Bounds::new(top, size(px(2.), px(markup::TEXT_SIZE * 1.2))),
                            color,
                        ));
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }
}

fn to_u32(color: Rgb) -> u32 {
    u32::from(color[0]) << 16 | u32::from(color[1]) << 8 | u32::from(color[2])
}

const PRIMARY: (u32, u32, u32) = (0x2563ebff, 0x3b82f6ff, 0xffffff);
const GREEN: (u32, u32, u32) = (0x10b98126, 0x10b98140, 0x6ee7b7);
const AMBER: (u32, u32, u32) = (0xf59e0b26, 0xf59e0b40, 0xfcd34d);
const PLAIN: (u32, u32, u32) = (0x00000000, 0xffffff1f, 0xe4e4e7);
const ACTIVE: (u32, u32, u32) = (0x2563eb59, 0x2563eb80, 0xffffff);
const DISABLED: (u32, u32, u32) = (0x00000000, 0x00000000, 0x52525b);

impl Render for SnipResult {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Fit the window to the picture's real size on this display, once.
        if !self.sized {
            self.sized = true;

            let viewport = window.viewport_size();
            let screen = window.display(cx).map_or(
                (f32::from(viewport.width), f32::from(viewport.height)),
                |display| {
                    let bounds = display.bounds();

                    (f32::from(bounds.size.width), f32::from(bounds.size.height))
                },
            );
            let (width, height) =
                window_size(self.picture.dimensions(), window.scale_factor(), screen);

            window.resize(size(px(width), px(height)));
        }

        let fit = self.fit_in(window);
        let (w, h) = self.shown.dimensions();
        let status = match self.busy {
            Some(Busy::Text) => "Reading text\u{2026}".to_owned(),
            Some(Busy::Redact) => "Looking for secrets and personal data\u{2026}".to_owned(),
            None => self.message.clone().unwrap_or_default(),
        };
        let redacted = self.redacted.as_ref().map(|r| r.count);
        let cursor = match self.tool {
            None => CursorStyle::Arrow,
            Some(Tool::Text) => CursorStyle::IBeam,
            Some(_) => CursorStyle::Crosshair,
        };

        let bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h(px(BAR_H))
            .px_3()
            .bg(rgba(PANEL))
            .border_t_1()
            .border_color(rgba(PANEL_BORDER))
            .child(
                Self::button("result-copy", "icons/copy.svg", "Copy", PRIMARY)
                    .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child(
                Self::button("result-text", "icons/type.svg", "Extract Text", GREEN)
                    .on_click(cx.listener(|this, _, window, cx| this.extract_text(window, cx))),
            )
            .child(
                Self::button(
                    "result-redact",
                    "icons/shield.svg",
                    if redacted.is_some() {
                        "Undo Redact"
                    } else {
                        "Auto-Redact"
                    },
                    AMBER,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_redact(window, cx))),
            )
            .child(
                Self::button("result-pin", "icons/pin.svg", "Pin", PLAIN)
                    .on_click(cx.listener(|this, _, window, cx| this.pin(window, cx))),
            )
            .child(
                Self::button("result-save", "icons/download.svg", "Save", PLAIN)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(rgb(0xa1a1aa))
                    .px_2()
                    .child(SharedString::from(format!(
                        "{w} \u{d7} {h} px{}  {status}",
                        redacted.map_or(String::new(), |n| format!(" \u{b7} {n} covered"))
                    ))),
            )
            .child(
                Self::button("result-close", "icons/x.svg", "", PLAIN)
                    .on_click(cx.listener(|_, _, window, _| window.remove_window())),
            );

        let picture = div()
            .absolute()
            .left(px(fit.x))
            .top(px(fit.y - TOOLS_H))
            .w(px(fit.area.width as f32 * fit.k))
            .h(px(fit.area.height as f32 * fit.k))
            .cursor(cursor)
            .child(img(self.render.clone()).size_full());

        div()
            .id("snip-result")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x09090b))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(self.tools_bar(cx))
            .child(
                div()
                    .id("result-picture")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // Drawing on the picture; the empty space around it moves the window.
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_picture_down))
                    .child(picture),
            )
            .child(self.draft_layer(fit))
            .child(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_the_picture_and_the_bars() {
        // A 1600x400 picture from a 200 % display is 800x200 window pixels, plus the bars.
        assert_eq!(
            window_size((1600, 400), 2.0, (1920.0, 1080.0)),
            (800.0 + 2.0 * PAD, 200.0 + 2.0 * PAD + TOOLS_H + BAR_H)
        );
        // Small pictures still fit the bars' buttons.
        assert_eq!(window_size((50, 20), 1.0, (1920.0, 1080.0)).0, MIN_W);
        // Huge ones stay within the screen.
        let (w, h) = window_size((8000, 6000), 1.0, (1920.0, 1080.0));
        assert!(w <= 1920.0 * MAX_SCREEN_SHARE && h <= 1080.0 * MAX_SCREEN_SHARE);
    }

    #[test]
    fn window_points_map_to_picture_pixels_and_back() {
        let area = Area {
            left: 100,
            top: 50,
            width: 400,
            height: 200,
        };
        // Room for 784 x 388: the picture is shown at 1.94x... limited by its height.
        let fit = Fit::new(area, (800.0, 388.0 + 2.0 * PAD + TOOLS_H + BAR_H));

        assert!((fit.k - 1.94).abs() < 0.01);

        let corner = fit.to_window((100.0, 50.0));

        assert_eq!((f32::from(corner.x), f32::from(corner.y)), (fit.x, fit.y));

        let middle = (fit.x + 200.0 * fit.k, fit.y + 100.0 * fit.k);
        let (x, y) = fit.to_picture(middle);

        assert!((x - 300.0).abs() < 0.01 && (y - 150.0).abs() < 0.01);
        assert!(fit.contains(middle));
        assert!(!fit.contains((fit.x - 1.0, fit.y)));
        // Points off the picture land on its edge.
        assert_eq!(fit.to_picture((0.0, 0.0)), (100.0, 50.0));
    }
}
