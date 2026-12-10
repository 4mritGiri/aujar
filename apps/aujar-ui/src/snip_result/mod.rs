//! The picture just taken with the desktop's own screenshot tool (`[snip] overlay`, GNOME by
//! default), in a window to mark it up and use it.
//!
//! The top bar has the window buttons, the file name, undo/redo and the zoom. The mark-up
//! tools (arrow, box, pen, highlighter, numbered step, text, hide, crop) and the colours are on
//! the left. The side panel has three tabs: OCR Text (the text laid out as it looks), Backdrop
//! (the picture on a gradient with rounded corners and a shadow, as it is copied and saved) and
//! Layers (each mark, to turn off or delete). The bottom bar has Copy, Extract Text,
//! Auto-Redact, Backdrop, Pin and Save, the colour under the pointer, the layers and the size.
//! The picture is already on the clipboard when the window opens, as on Windows, and every
//! edit copies the edited picture again.
//!
//! | Key | Action |
//! |---|---|
//! | 1 to 8 | the tools, top to bottom (again: put the tool down) |
//! | Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y | undo, redo |
//! | Ctrl+C, Enter | copy the picture as shown |
//! | Ctrl+= / Ctrl+- / Ctrl+0 | zoom in, out, fit (also Ctrl+scroll; scroll moves around) |
//! | T, B, L | the OCR Text, Backdrop and Layers tabs |
//! | F | the backdrop on or off |
//! | R | Auto-Redact (again: undo) |
//! | P | pin it above other windows |
//! | Ctrl+S | save a PNG |
//! | Esc | stop typing / put the tool down / close the panel / close |
//!
//! While typing a text mark, keys type; Enter ends the mark (Shift+Enter: new line).
//!
//! The parts: [`layout`] (sizes, zoom and the window-to-picture mapping), [`drawing`] (marks
//! with the mouse), [`panel`] (the side panel's tabs), [`text_panel`] (OCR Text) and [`view`]
//! (the bars and the stage).

mod drawing;
mod layout;
mod panel;
mod text_panel;
mod view;

use crate::markup::{self, Backdrop, COLORS, Edits, History, Rgb, Tool};
use crate::snip::{self, copy_with_tool, notify, png, render_image};
use aujar_text_extractor::redact::CoverStyle;
use drawing::Draft;
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, Pixels, RenderImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
    prelude::*, px, size,
};
use image::RgbaImage;
use layout::{Fit, next_zoom, stage, window_size};
use panel::{Slider, Tab};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use text_panel::TextPanel;

/// The backdrop last chosen, for the next snip (whether it is on is not kept).
static LAST_BACKDROP: Mutex<Option<Backdrop>> = Mutex::new(None);

/// What the status in the top bar says, and its dot's colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    /// Green: done, or ready.
    Ok,
    /// Amber: working on it.
    Busy,
    /// Red: it failed.
    Error,
}

/// Auto-Redact's result.
struct Redacted {
    picture: RgbaImage,
    count: usize,
}

pub(crate) struct SnipResult {
    /// The name it is saved under.
    name: String,
    /// As taken.
    picture: RgbaImage,
    redacted: Option<Redacted>,
    /// Auto-Redact is running.
    redacting: bool,
    history: History,
    /// The picture (redacted when redacted) with the marks, uncropped.
    marked: RgbaImage,
    /// What the window shows and the actions use: `marked`, cropped, with the text being typed.
    shown: RgbaImage,
    render: Arc<RenderImage>,
    tool: Option<Tool>,
    color: Rgb,
    draft: Option<Draft>,
    /// Copy, Save and Pin put the picture on the backdrop.
    backdrop_on: bool,
    backdrop: Backdrop,
    /// The side panel's open tab.
    panel: Option<Tab>,
    /// The tab the panel button opens.
    last_tab: Tab,
    /// The text read for the OCR Text tab (kept while other tabs are open).
    text_panel: Option<TextPanel>,
    /// Window pixels per picture pixel; `None` fits the picture to the window.
    zoom: Option<f32>,
    /// How far a zoomed picture is moved from the middle.
    pan: (f32, f32),
    /// Where the pointer was while dragging a zoomed picture around.
    panning: Option<(f32, f32)>,
    /// The backdrop slider being dragged.
    sliding: Option<Slider>,
    /// Where each slider's track is, from the last frame.
    slider_tracks: Rc<Cell<[Bounds<Pixels>; 3]>>,
    /// The mark under the pointer in the layers list, outlined on the picture.
    hovered_layer: Option<usize>,
    /// The colour of the pixel last under the pointer.
    hover_color: Option<Rgb>,
    /// How redactions look (the Auto-Redact setting).
    hide_style: CoverStyle,
    /// Counts the copies, so an older picture's copy does not land after a newer one.
    copies: u64,
    status: (Tone, String),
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
    let (width, height) = window_size(picture.dimensions(), 1.0, screen, false);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        ))),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        // See-through outside the rounded corners.
        window_background: WindowBackgroundAppearance::Transparent,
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

    // The window opens on the next turn of the loop; nothing needs its handle.
    cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| SnipResult {
            name: snip::file_name(),
            render: render_image(&picture),
            marked: picture.clone(),
            shown: picture.clone(),
            picture,
            redacted: None,
            redacting: false,
            history: History::default(),
            tool: None,
            color: COLORS[0],
            draft: None,
            backdrop_on: false,
            backdrop: LAST_BACKDROP
                .lock()
                .ok()
                .and_then(|last| *last)
                .unwrap_or_default(),
            panel: None,
            last_tab: Tab::Backdrop,
            text_panel: None,
            zoom: None,
            pan: (0.0, 0.0),
            panning: None,
            sliding: None,
            slider_tracks: Rc::default(),
            hovered_layer: None,
            hover_color: None,
            hide_style,
            copies: 0,
            status: (Tone::Ok, "Copied to the clipboard".to_owned()),
            focus_handle: cx.focus_handle(),
            sized: false,
        });
        let focus = view.read(cx).focus_handle.clone();

        window.focus(&focus, cx);
        window.activate_window();

        view
    })
    // Detached: dropping the task would cancel the opening.
    .detach_and_log_err(cx);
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

    fn viewport(window: &Window) -> (f32, f32) {
        let viewport = window.viewport_size();

        (f32::from(viewport.width), f32::from(viewport.height))
    }

    /// The backdrop, when on.
    fn backdrop(&self) -> Option<Backdrop> {
        self.backdrop_on.then_some(self.backdrop)
    }

    /// Where the picture is in the window.
    fn fit_in(&self, window: &Window) -> Fit {
        Fit::new(
            self.edits().shown_area(&self.picture),
            stage(Self::viewport(window), self.panel.is_some()),
            self.backdrop()
                .map_or(0.0, |backdrop| backdrop.padding as f32),
            self.zoom,
            self.pan,
        )
    }

    /// The size of the screen the window is on, in window pixels. Wayland does not say which
    /// display a window is on, so then the primary display's (never the window's own size,
    /// which would shrink the window a little more on each call).
    fn screen(&self, window: &Window, cx: &App) -> (f32, f32) {
        window
            .display(cx)
            .or_else(|| cx.primary_display())
            .map_or((1920.0, 1080.0), |display| {
                let bounds = display.bounds();

                (f32::from(bounds.size.width), f32::from(bounds.size.height))
            })
    }

    /// Make room for the side panel, or give it back.
    fn resize_for_panel(&self, window: &mut Window, cx: &App) {
        let (width, height) = window_size(
            self.picture.dimensions(),
            window.scale_factor(),
            self.screen(window, cx),
            self.panel.is_some(),
        );
        let viewport = window.viewport_size();

        // Keep a height the user may have changed (maximised); only the width follows.
        window.resize(size(px(width), viewport.height.max(px(height))));
    }

    /// The picture Copy, Save and Pin hand over: as shown, on the backdrop when it is on.
    fn output(&self) -> RgbaImage {
        match self.backdrop() {
            Some(backdrop) => markup::backdrop(&self.shown, backdrop),
            None => self.shown.clone(),
        }
    }

    fn set_status(&mut self, status: (Tone, String), cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    // ---- Keeping the picture up to date --------------------------------------------------

    /// Draw every mark again from the base (after undo, redo, a crop or Auto-Redact).
    fn redraw_all(&mut self, window: &mut Window) {
        self.marked = markup::draw_all(self.base(), self.edits().shown_marks(), self.hide_style);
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
        let before = self.edits().clone();

        self.history.change(change);

        let edits = self.edits();
        // Only a mark added on top: draw just that one.
        let added = (edits.crop == before.crop
            && edits.hidden == before.hidden
            && edits.marks.len() == before.marks.len() + 1
            && edits.marks.starts_with(&before.marks))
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

    /// Put the picture on the clipboard, off the UI thread (encoding takes a moment).
    fn copy_in_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copies += 1;

        let generation = self.copies;
        let backdrop = self.backdrop();
        let picture = self.shown.clone();

        self.set_status((Tone::Busy, "Copying\u{2026}".to_owned()), cx);

        cx.spawn_in(window, async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move {
                    match backdrop {
                        Some(backdrop) => png(&markup::backdrop(&picture, backdrop)),
                        None => png(&picture),
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                // A newer copy is on its way.
                if this.copies != generation {
                    return;
                }

                let status = match bytes.and_then(|b| copy_with_tool(&b, "image/png")) {
                    Ok(()) => (Tone::Ok, "Copied".to_owned()),
                    Err(error) => (Tone::Error, error),
                };

                this.set_status(status, cx);
            });
        })
        .detach();
    }

    // ---- Tools ---------------------------------------------------------------------------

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

    /// Put the picture on the backdrop, or take it off.
    fn toggle_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_backdrop(!self.backdrop_on, self.backdrop, window, cx);
    }

    /// Change the backdrop, keep it for the next snip and copy the result.
    fn set_backdrop(
        &mut self,
        on: bool,
        backdrop: Backdrop,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_text(window, cx);
        self.backdrop_on = on;
        self.backdrop = backdrop;

        if let Ok(mut last) = LAST_BACKDROP.lock() {
            *last = Some(backdrop);
        }

        self.copy_in_background(window, cx);
    }

    // ---- Zoom ----------------------------------------------------------------------------

    /// The zoom as a share of the picture's real size (1 = one picture pixel per screen
    /// pixel).
    fn zoom_share(&self, window: &Window) -> f32 {
        self.fit_in(window).k * window.scale_factor()
    }

    /// Zoom one step in or out, keeping the picture point under `around` (a window position)
    /// in place; the middle of the stage when `None`.
    fn zoom_step(
        &mut self,
        zoom_in: bool,
        around: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scale = window.scale_factor();
        let share = next_zoom(self.zoom_share(window), zoom_in);

        self.zoom_to(Some(share / scale), around, window, cx);
    }

    fn zoom_to(
        &mut self,
        zoom: Option<f32>,
        around: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.fit_in(window);
        let around = around.unwrap_or_else(|| {
            let (x, y, w, h) = stage(Self::viewport(window), self.panel.is_some());

            (x + w / 2.0, y + h / 2.0)
        });
        let point = before.to_picture(around);

        self.zoom = zoom;

        if zoom.is_none() {
            self.pan = (0.0, 0.0);
        } else {
            // Where that point lands now, and the move that puts it back under the pointer.
            let after = self.fit_in(window).to_window(point);

            self.pan.0 += around.0 - f32::from(after.x);
            self.pan.1 += around.1 - f32::from(after.y);
            self.pan = self.fit_in(window).pan;
        }

        cx.notify();
    }

    // ---- Actions -------------------------------------------------------------------------

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);

        let copied = png(&self.output()).and_then(|bytes| copy_with_tool(&bytes, "image/png"));

        // Supersedes any copy still being made in the background.
        self.copies += 1;
        self.set_status(
            match copied {
                Ok(()) => (Tone::Ok, "Copied".to_owned()),
                Err(error) => (Tone::Error, error),
            },
            cx,
        );
    }

    /// Copy a colour's hex code (the colour under the pointer).
    fn copy_color(&mut self, color: Rgb, cx: &mut Context<Self>) {
        let hex = format!("#{:06X}", view::to_u32(color));
        let copied = copy_with_tool(hex.as_bytes(), "text/plain;charset=utf-8");

        self.copies += 1;
        self.set_status(
            match copied {
                Ok(()) => (Tone::Ok, format!("{hex} copied")),
                Err(error) => (Tone::Error, error),
            },
            cx,
        );
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);

        match snip::save_png_as(&self.output(), &self.name) {
            Ok(path) => {
                notify("Snip saved", &path.display().to_string());
                window.remove_window();
            }
            Err(error) => self.set_status((Tone::Error, error), cx),
        }
    }

    fn pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);
        crate::pin::open(cx, self.output());
        window.remove_window();
    }

    fn toggle_redact(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.redacting {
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
        let (languages, engine) = (
            all.text_extractor.languages,
            all.text_extractor.engine.parse().unwrap_or_default(),
        );
        let style = self.hide_style;

        self.redacting = true;
        self.set_status(
            (
                Tone::Busy,
                "Looking for secrets and personal data\u{2026}".to_owned(),
            ),
            cx,
        );

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    aujar_text_extractor::redact_image(&picture, &languages, engine, style)
                        .map_err(|error| format!("{error:#}"))
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.redacting = false;

                match result {
                    Ok((covered, count)) => {
                        this.redacted = Some(Redacted {
                            picture: covered,
                            count,
                        });
                        this.redraw_all(window);
                        this.copy_in_background(window, cx);
                        // Said after the copy started, so it is not replaced by "Copying".
                        this.status = if count == 0 {
                            (
                                Tone::Error,
                                "Nothing sensitive found. Check before sharing.".to_owned(),
                            )
                        } else {
                            (
                                Tone::Ok,
                                format!(
                                    "Covered {count} item{}",
                                    if count == 1 { "" } else { "s" }
                                ),
                            )
                        };
                    }
                    Err(error) => this.status = (Tone::Error, error),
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
            "escape" if self.panel.is_some() => self.close_panel(window, cx),
            "escape" => window.remove_window(),
            "=" | "+" if ctrl => self.zoom_step(true, None, window, cx),
            "-" if ctrl => self.zoom_step(false, None, window, cx),
            "0" if ctrl => self.zoom_to(None, None, window, cx),
            "z" if ctrl && modifiers.shift => self.redo(window, cx),
            "z" if ctrl => self.undo(window, cx),
            "y" if ctrl => self.redo(window, cx),
            "enter" => self.copy(window, cx),
            "c" if ctrl => self.copy(window, cx),
            "s" if ctrl => self.save(window, cx),
            "t" if !ctrl => self.toggle_tab(Tab::Text, window, cx),
            "b" if !ctrl => self.toggle_tab(Tab::Backdrop, window, cx),
            "l" if !ctrl => self.toggle_tab(Tab::Layers, window, cx),
            "r" if !ctrl => self.toggle_redact(window, cx),
            "f" if !ctrl => self.toggle_backdrop(window, cx),
            "p" if !ctrl => self.pin(window, cx),
            _ if !ctrl => {
                if let Some(tool) = Tool::for_key(key) {
                    self.pick_tool(Some(tool), window, cx);
                }
            }
            _ => {}
        }
    }
}
