//! Pin to screen: a snip floating above other windows, for comparing a design or reading an
//! error while you work.
//!
//! Drag it anywhere to move it; scroll to zoom (25 % to 400 %); Ctrl+C copies it; double-click
//! or Esc closes it. Above other windows on Windows, macOS and X11; GNOME on Wayland does not let
//! an app keep a window on top, so there it is an ordinary window.

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, FocusHandle, Focusable, ImageFormat,
    KeyDownEvent, MouseButton, ObjectFit, RenderImage, ScrollEvent, StyledImage, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    img, prelude::*, px, rgb, rgba, size,
};
use image::RgbaImage;
use std::sync::Arc;

const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;

pub(crate) struct PinView {
    picture: RgbaImage,
    render: Arc<RenderImage>,
    focus_handle: FocusHandle,
    zoom: f32,
    /// Picture pixels per window pixel at 100 % (the display's scale), learned on first draw.
    scale: Option<f32>,
}

impl Focusable for PinView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// The window size for `picture` at `zoom`, in window pixels.
pub(crate) fn pin_size(picture: (u32, u32), scale: f32, zoom: f32) -> (f32, f32) {
    let k = zoom / scale.max(0.5);

    (
        (picture.0 as f32 * k).max(48.0),
        (picture.1 as f32 * k).max(32.0),
    )
}

/// The next zoom for a scroll of `delta` lines (up zooms in), in 10 % steps.
pub(crate) fn next_zoom(zoom: f32, delta: f32) -> f32 {
    let step = if delta > 0.0 { 1.1 } else { 1.0 / 1.1 };

    (zoom * step).clamp(MIN_ZOOM, MAX_ZOOM)
}

pub(crate) fn open(cx: &mut App, picture: RgbaImage) {
    // Logical size at a guessed 100 %; corrected on first draw for the display's real scale.
    let (width, height) = pin_size(picture.dimensions(), 1.0, 1.0);
    let bounds = Bounds::centered(None, size(px(width.min(1200.0)), px(height.min(900.0))), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Opaque,
        // Above other windows where the desktop allows it.
        kind: WindowKind::PopUp,
        is_movable: true,
        focus: true,
        show: true,
        app_id: Some("aujar".into()),
        ..Default::default()
    };

    // Detached: dropping the task would cancel the opening.
    cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| PinView {
            render: crate::snip::render_image(&picture),
            picture,
            focus_handle: cx.focus_handle(),
            zoom: 1.0,
            scale: None,
        });
        let focus = view.read(cx).focus_handle.clone();

        window.focus(&focus, cx);

        view
    })
    .detach_and_log_err(cx);
}

impl PinView {
    fn resize(&self, window: &mut Window) {
        let (width, height) = pin_size(
            self.picture.dimensions(),
            self.scale.unwrap_or(1.0),
            self.zoom,
        );

        window.resize(size(px(width), px(height)));
    }

    fn on_scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = f32::from(event.delta.pixel_delta(px(20.0)).y);

        if delta != 0.0 {
            self.zoom = next_zoom(self.zoom, delta);
            self.resize(window);
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = &event.keystroke.modifiers;
        let ctrl = modifiers.control || modifiers.platform;

        match event.keystroke.key.as_str() {
            "escape" => window.remove_window(),
            "c" if ctrl => {
                if let Ok(bytes) = crate::snip::png(&self.picture) {
                    crate::snip::write_clipboard(
                        cx,
                        ClipboardItem::new_image(&gpui::Image::from_bytes(ImageFormat::Png, bytes)),
                    );
                }
            }
            "0" if ctrl => {
                self.zoom = 1.0;
                self.resize(window);
                cx.notify();
            }
            _ => {}
        }
    }
}

impl Render for PinView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Learn the display's scale once, and fit the window to the picture's real size.
        if self.scale.is_none() {
            self.scale = Some(window.scale_factor());
            self.resize(window);
        }

        div()
            .id("pin")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(rgb(0x000000))
            .border_1()
            .border_color(rgba(0x3b82f6cc))
            .cursor(CursorStyle::OpenHand)
            .child(
                img(self.render.clone())
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, event: &gpui::MouseDownEvent, window, _| {
                    if event.click_count >= 2 {
                        window.remove_window();
                    } else {
                        window.start_window_move();
                    }
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_show_the_picture_at_its_real_size() {
        // A 400x200 picture from a 200 % display is 200x100 window pixels at 100 %.
        assert_eq!(pin_size((400, 200), 2.0, 1.0), (200.0, 100.0));
        assert_eq!(pin_size((400, 200), 1.0, 2.0), (800.0, 400.0));
        // Never smaller than something you can grab.
        assert_eq!(pin_size((10, 10), 1.0, 0.25), (48.0, 32.0));
    }

    #[test]
    fn zoom_steps_and_stays_in_range() {
        assert!(next_zoom(1.0, 1.0) > 1.0);
        assert!(next_zoom(1.0, -1.0) < 1.0);
        assert_eq!(next_zoom(4.0, 1.0), MAX_ZOOM);
        assert_eq!(next_zoom(0.25, -1.0), MIN_ZOOM);
    }
}
