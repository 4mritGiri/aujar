//! The picture just taken with the desktop's own screenshot tool (`[snip] overlay`, GNOME by
//! default), in a window with Aujar Snip's actions: Copy, Extract Text, Auto-Redact, Pin and
//! Save. The picture is already on the clipboard when the window opens, as on Windows.
//!
//! | Key | Action |
//! |---|---|
//! | Ctrl+C, Enter | copy the picture (the redacted one when redacted) |
//! | T | copy the text in it |
//! | R | Auto-Redact (again: undo) |
//! | P | pin it above other windows |
//! | Ctrl+S | save a PNG |
//! | Esc | close |

use crate::snip::{self, copy_with_tool, notify, png, preview, render_image};
use gpui::{
    App, Bounds, Context, CursorStyle, FocusHandle, Focusable, Hsla, KeyDownEvent, MouseButton,
    ObjectFit, RenderImage, SharedString, Stateful, StyledImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    img, prelude::*, px, rgb, rgba, size, svg,
};
use image::RgbaImage;
use std::sync::Arc;

/// Height of the action bar under the picture, in window pixels.
const BAR_H: f32 = 60.0;
/// The bar's buttons must fit, however small the picture.
const MIN_W: f32 = 640.0;
const MIN_PICTURE_H: f32 = 120.0;
/// Largest share of the screen the window takes.
const MAX_SCREEN_SHARE: f32 = 0.85;

const PANEL: u32 = 0x18181bff;
const PANEL_BORDER: u32 = 0xffffff24;

/// The window size for a `picture` (device pixels) shown at `scale` on a `screen` (window
/// pixels): the picture at its real size plus the bar, within limits.
pub(crate) fn window_size(picture: (u32, u32), scale: f32, screen: (f32, f32)) -> (f32, f32) {
    let scale = scale.max(0.5);
    let (w, h) = (picture.0 as f32 / scale, picture.1 as f32 / scale);

    (
        w.max(MIN_W).min(screen.0 * MAX_SCREEN_SHARE),
        (h.max(MIN_PICTURE_H) + BAR_H).min(screen.1 * MAX_SCREEN_SHARE),
    )
}

/// Auto-Redact's result.
struct Redacted {
    picture: RgbaImage,
    render: Arc<RenderImage>,
    count: usize,
}

#[derive(Clone, Copy)]
enum Busy {
    Text,
    Redact,
}

pub(crate) struct SnipResult {
    picture: RgbaImage,
    render: Arc<RenderImage>,
    redacted: Option<Redacted>,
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

    let _ = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| SnipResult {
            render: render_image(&picture),
            picture,
            redacted: None,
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
    /// The picture the actions use: the redacted one when it was redacted.
    fn current(&self) -> &RgbaImage {
        self.redacted
            .as_ref()
            .map_or(&self.picture, |redacted| &redacted.picture)
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let copied = png(self.current()).and_then(|bytes| copy_with_tool(&bytes, "image/png"));

        self.message = Some(match copied {
            Ok(()) if self.redacted.is_some() => "Redacted picture copied".to_owned(),
            Ok(()) => "Copied to the clipboard".to_owned(),
            Err(error) => error,
        });
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match snip::save_png(self.current()) {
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
        crate::pin::open(cx, self.current().clone());
        window.remove_window();
    }

    fn extract_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }

        let picture = image::DynamicImage::ImageRgba8(self.current().clone());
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

        if self.redacted.take().is_some() {
            self.message = Some("Redaction removed".to_owned());
            cx.notify();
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

            let _ = this.update_in(cx, |this, _window, cx| {
                this.busy = None;

                match result {
                    Ok((covered, count)) => {
                        this.message = Some(if count == 0 {
                            "Nothing sensitive found. Check before sharing.".to_owned()
                        } else {
                            format!(
                                "Covered {count} item{}. Copy to use it; R undoes.",
                                if count == 1 { "" } else { "s" }
                            )
                        });
                        this.redacted = Some(Redacted {
                            render: render_image(&covered),
                            picture: covered,
                            count,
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
        let modifiers = &event.keystroke.modifiers;
        let ctrl = modifiers.control || modifiers.platform;

        match event.keystroke.key.as_str() {
            "escape" => window.remove_window(),
            "enter" => self.copy(cx),
            "c" if ctrl => self.copy(cx),
            "s" if ctrl => self.save(window, cx),
            "t" if !ctrl => self.extract_text(window, cx),
            "r" if !ctrl => self.toggle_redact(window, cx),
            "p" if !ctrl => self.pin(window, cx),
            _ => {}
        }
    }

    fn icon(path: &'static str, color: impl Into<Hsla>) -> impl IntoElement {
        svg()
            .path(path)
            .size(px(15.))
            .flex_shrink_0()
            .text_color(color)
    }

    fn button(
        id: &'static str,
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
}

const PRIMARY: (u32, u32, u32) = (0x2563ebff, 0x3b82f6ff, 0xffffff);
const GREEN: (u32, u32, u32) = (0x10b98126, 0x10b98140, 0x6ee7b7);
const AMBER: (u32, u32, u32) = (0xf59e0b26, 0xf59e0b40, 0xfcd34d);
const PLAIN: (u32, u32, u32) = (0x00000000, 0xffffff1f, 0xe4e4e7);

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

        let picture = self
            .redacted
            .as_ref()
            .map_or(self.render.clone(), |redacted| redacted.render.clone());
        let (w, h) = self.current().dimensions();
        let status = match self.busy {
            Some(Busy::Text) => "Reading text\u{2026}".to_owned(),
            Some(Busy::Redact) => "Looking for secrets and personal data\u{2026}".to_owned(),
            None => self.message.clone().unwrap_or_default(),
        };
        let redacted = self.redacted.as_ref().map(|r| r.count);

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
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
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

        div()
            .id("snip-result")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x09090b))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(
                div()
                    .id("result-picture")
                    .flex_1()
                    .min_h_0()
                    .p_2()
                    // The empty space around the picture moves the window.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(img(picture).size_full().object_fit(ObjectFit::Contain)),
            )
            .child(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_the_picture_and_the_bar() {
        // A 1600x400 picture from a 200 % display is 800x200 window pixels, plus the bar.
        assert_eq!(
            window_size((1600, 400), 2.0, (1920.0, 1080.0)),
            (800.0, 200.0 + BAR_H)
        );
        // Small pictures still fit the bar's buttons.
        assert_eq!(window_size((50, 20), 1.0, (1920.0, 1080.0)).0, MIN_W);
        // Huge ones stay within the screen.
        let (w, h) = window_size((8000, 6000), 1.0, (1920.0, 1080.0));
        assert!(w <= 1920.0 * MAX_SCREEN_SHARE && h <= 1080.0 * MAX_SCREEN_SHARE);
    }
}
