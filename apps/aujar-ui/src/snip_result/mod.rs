//! The picture just taken with the desktop's own screenshot tool (`[snip] overlay`, GNOME by
//! default), in a window to mark it up and use it.
//!
//! The top bar has the window buttons, the mark-up tools (pen, highlighter, arrow, box,
//! numbered step, text, hide, crop), the colours, Frame (the picture on a gradient, as it is
//! copied and saved) and undo/redo. The bottom bar has Copy, Extract Text (a panel with the
//! text laid out as it looks), Auto-Redact, Pin and Save, the colour under the pointer and the
//! size. The picture is already on the clipboard when the window opens, as on Windows, and
//! every edit copies the edited picture again.
//!
//! | Key | Action |
//! |---|---|
//! | 1 to 8 | pen, highlighter, arrow, box, step, text, hide, crop (again: put the tool down) |
//! | Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y | undo, redo |
//! | Ctrl+C, Enter | copy the picture as shown |
//! | T | the text panel |
//! | R | Auto-Redact (again: undo) |
//! | F | Frame on or off |
//! | P | pin it above other windows |
//! | Ctrl+S | save a PNG |
//! | Esc | stop typing / put the tool down / close the text panel / close |
//!
//! While typing a text mark, keys type; Enter ends the mark (Shift+Enter: new line).
//!
//! The parts: [`layout`] (sizes and the window-to-picture mapping), [`drawing`] (marks with
//! the mouse), [`text_panel`] and [`view`] (how it looks).

mod drawing;
mod layout;
mod text_panel;
mod view;

use crate::markup::{self, COLORS, Edits, History, Rgb, Tool};
use crate::snip::{self, copy_with_tool, notify, png, render_image};
use aujar_text_extractor::redact::CoverStyle;
use drawing::Draft;
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, RenderImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
    prelude::*, px, size,
};
use image::RgbaImage;
use layout::{Fit, stage, window_size};
use std::sync::Arc;
use text_panel::TextPanel;

/// What the status in the action bar says, and its dot's colour.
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
    /// Copy, Save and Pin put the picture on the gradient frame.
    framed: bool,
    text_panel: Option<TextPanel>,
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

    let _ = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| SnipResult {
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
            framed: false,
            text_panel: None,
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

    /// Where the picture is in the window.
    fn fit_in(&self, window: &Window) -> Fit {
        let viewport = window.viewport_size();
        let viewport = (f32::from(viewport.width), f32::from(viewport.height));

        Fit::new(
            self.edits().shown_area(&self.picture),
            stage(viewport, self.text_panel.is_some()),
            self.framed,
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

    /// Make room for the text panel, or give it back.
    fn resize_for_panel(&self, window: &mut Window, cx: &App) {
        let (width, height) = window_size(
            self.picture.dimensions(),
            window.scale_factor(),
            self.screen(window, cx),
            self.text_panel.is_some(),
        );
        let viewport = window.viewport_size();

        // Keep a height the user may have changed (maximised); only the width follows.
        window.resize(size(px(width), viewport.height.max(px(height))));
    }

    /// The picture Copy, Save and Pin hand over: as shown, framed when Frame is on.
    fn output(&self) -> RgbaImage {
        if self.framed {
            markup::frame(&self.shown)
        } else {
            self.shown.clone()
        }
    }

    fn set_status(&mut self, status: (Tone, String), cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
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

    /// Put the picture on the clipboard, off the UI thread (encoding takes a moment).
    fn copy_in_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copies += 1;

        let generation = self.copies;
        let framed = self.framed;
        let picture = self.shown.clone();

        self.set_status((Tone::Busy, "Copying\u{2026}".to_owned()), cx);

        cx.spawn_in(window, async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move {
                    if framed {
                        png(&markup::frame(&picture))
                    } else {
                        png(&picture)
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

    fn toggle_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);
        self.framed = !self.framed;
        self.copy_in_background(window, cx);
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

        match snip::save_png(&self.output()) {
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
            "escape" if self.text_panel.is_some() => self.toggle_text_panel(window, cx),
            "escape" => window.remove_window(),
            "z" if ctrl && modifiers.shift => self.redo(window, cx),
            "z" if ctrl => self.undo(window, cx),
            "y" if ctrl => self.redo(window, cx),
            "enter" => self.copy(window, cx),
            "c" if ctrl => self.copy(window, cx),
            "s" if ctrl => self.save(window, cx),
            "t" if !ctrl => self.toggle_text_panel(window, cx),
            "r" if !ctrl => self.toggle_redact(window, cx),
            "f" if !ctrl => self.toggle_frame(window, cx),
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
