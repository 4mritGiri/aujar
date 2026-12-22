//! Screen Ruler: measure the screen in pixels (`aujar ruler`, `ruler` in the launcher).
//!
//! The screen is captured once (through the daemon, as for Aujar Snip) and shown frozen, one
//! overlay per monitor. Around the pointer the ruler finds where the color changes (the edges
//! of a button, a margin, a line of text) and shows the distance between them.
//!
//! | Key | Action |
//! |---|---|
//! | 1 | Spacing: across and up-down from the pointer |
//! | 2 / 3 | Horizontal / Vertical only |
//! | 4 | Bounds: drag a box to measure it |
//! | + / - | more / less tolerance for what counts as the same color |
//! | Arrows | move the pointer by one pixel |
//! | Click, Ctrl+C | copy the measurement (`120 × 32`) |
//! | Right-click, Esc | close |
//!
//! Distances are in the picture's pixels: physical pixels on a scaled display.

use crate::{bridge::UiMessage, color_picker::send_to_ui, snip};
use aujar_ipc::ScreenMonitor;
use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, ClipboardItem, Context, CursorStyle, FocusHandle,
    Focusable, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit,
    Pixels, RenderImage, SharedString, Window, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
};
use image::RgbaImage;
use std::{cell::RefCell, sync::Arc, time::Duration};

/// The ruler's lines.
const LINE: u32 = 0xff3b6b;
const PANEL: u32 = 0x18181bf2;
const PANEL_BORDER: u32 = 0xffffff24;
/// How long the launcher gets to disappear before the screen is captured.
const SETTLE: Duration = Duration::from_millis(250);
/// Tolerance to start with: a channel may differ this much and still be "the same color".
const TOLERANCE: u8 = 24;
const TOLERANCE_STEP: u8 = 8;
/// A drag shorter than this (window pixels) is a click.
const MIN_DRAG: f32 = 3.0;

thread_local! {
    /// The ruler's overlays, so Esc on one closes them all and a second start does nothing.
    static OPEN: RefCell<Vec<AnyWindowHandle>> = const { RefCell::new(Vec::new()) };
}

/// The picture of the screen, for the overlays.
pub(crate) struct Shot {
    pub pixels: Arc<RgbaImage>,
    pub monitors: Vec<ScreenMonitor>,
}

/// What the ruler measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Spacing,
    Horizontal,
    Vertical,
    Bounds,
}

impl Mode {
    const ALL: [Mode; 4] = [
        Mode::Spacing,
        Mode::Horizontal,
        Mode::Vertical,
        Mode::Bounds,
    ];

    fn name(self) -> &'static str {
        match self {
            Mode::Spacing => "Spacing",
            Mode::Horizontal => "Horizontal",
            Mode::Vertical => "Vertical",
            Mode::Bounds => "Bounds",
        }
    }
}

// ---- Edges (picture pixels; pure, tested) -------------------------------------------------

/// Where the color stops being the pointer's, around a point: the first and last pixel of the
/// run on each axis (inclusive), in picture pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Edges {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl Edges {
    pub fn width(&self) -> u32 {
        self.right - self.left + 1
    }

    pub fn height(&self) -> u32 {
        self.bottom - self.top + 1
    }
}

/// Whether two pixels are different colors: a channel differs by more than `tolerance`.
fn differs(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
    a.iter()
        .zip(b.iter())
        .take(3)
        .any(|(a, b)| a.abs_diff(*b) > tolerance)
}

/// The run of pixels the color of `(x, y)` covers, inside `area` (`x`, `y`, width, height).
pub(crate) fn edges(
    picture: &RgbaImage,
    area: (u32, u32, u32, u32),
    (x, y): (u32, u32),
    tolerance: u8,
) -> Edges {
    let (ax, ay, aw, ah) = area;
    let (max_x, max_y) = (
        (ax + aw).min(picture.width()).saturating_sub(1),
        (ay + ah).min(picture.height()).saturating_sub(1),
    );
    let (x, y) = (x.clamp(ax, max_x), y.clamp(ay, max_y));
    let start = picture.get_pixel(x, y).0;
    let same = |px: u32, py: u32| !differs(picture.get_pixel(px, py).0, start, tolerance);

    let mut left = x;
    while left > ax && same(left - 1, y) {
        left -= 1;
    }

    let mut right = x;
    while right < max_x && same(right + 1, y) {
        right += 1;
    }

    let mut top = y;
    while top > ay && same(x, top - 1) {
        top -= 1;
    }

    let mut bottom = y;
    while bottom < max_y && same(x, bottom + 1) {
        bottom += 1;
    }

    Edges {
        left,
        right,
        top,
        bottom,
    }
}

/// `120 × 32`, `120`, ... as copied and shown.
fn label(mode: Mode, width: u32, height: u32) -> String {
    match mode {
        Mode::Horizontal => format!("{width}"),
        Mode::Vertical => format!("{height}"),
        Mode::Spacing | Mode::Bounds => format!("{width} \u{d7} {height}"),
    }
}

// ---- Opening --------------------------------------------------------------------------------

/// Whether a ruler is open now.
fn is_open(cx: &mut App) -> bool {
    OPEN.with(|open| {
        let mut open = open.borrow_mut();

        open.retain(|handle| handle.update(cx, |_, _, _| ()).is_ok());
        !open.is_empty()
    })
}

/// Capture the screen, then open the ruler over it. Does nothing while one is open.
pub(crate) fn start(cx: &mut App) {
    if is_open(cx) {
        return;
    }

    cx.spawn(async move |cx| {
        cx.background_executor().timer(SETTLE).await;

        let shot = cx
            .background_executor()
            .spawn(async move { snip::capture() })
            .await;

        match shot {
            Ok((pixels, _windows, monitors)) => {
                send_to_ui(UiMessage::RulerReady(Shot { pixels, monitors }))
            }
            Err(error) => {
                crate::view::debug(&format!("ruler: {error}"));
                snip::notify("Screen Ruler", &error);
            }
        }
    })
    .detach();
}

/// One full-screen overlay per monitor, frozen on `shot`.
pub(crate) fn open(cx: &mut App, shot: Shot) {
    if is_open(cx) {
        return;
    }

    let displays: Vec<_> = cx
        .displays()
        .iter()
        .map(|display| (display.id(), display.bounds()))
        .collect();
    let primary = cx.primary_display().map(|display| display.id());
    let targets: Vec<Option<_>> = if displays.is_empty() {
        vec![None]
    } else {
        displays.into_iter().map(Some).collect()
    };
    let shot = Arc::new(shot);

    for target in targets {
        let bounds: Bounds<Pixels> = target.map_or_else(
            || Bounds::centered(None, size(px(1280.), px(800.)), cx),
            |(_, bounds)| bounds,
        );
        let opened = target.map(|(_, bounds)| {
            (
                f32::from(bounds.origin.x),
                f32::from(bounds.origin.y),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
            )
        });
        let is_primary = target.is_none_or(|(id, _)| Some(id) == primary);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Fullscreen(bounds)),
            display_id: target.map(|(id, _)| id),
            titlebar: None,
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Opaque,
            app_id: Some("aujar".into()),
            focus: is_primary,
            show: true,
            ..Default::default()
        };
        let shot = Arc::clone(&shot);

        let opening = cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| RulerView::new(shot, opened, cx));

            if is_primary {
                let focus = view.read(cx).focus_handle.clone();
                window.focus(&focus, cx);
            }

            view
        });

        // GPUI opens windows on the next turn of the loop.
        cx.spawn(async move |cx| {
            match opening.await {
                Ok(handle) => {
                    OPEN.with(|open| open.borrow_mut().push(handle.into()));

                    // The desktop may ignore a fullscreen request made before the window was
                    // shown: ask again once it is up.
                    cx.background_executor()
                        .timer(Duration::from_millis(150))
                        .await;
                    let _ = handle.update(cx, |_, window, _| {
                        if !window.is_fullscreen() {
                            window.toggle_fullscreen();
                        }
                    });
                }
                Err(error) => tracing::warn!(%error, "could not open a ruler overlay"),
            }
        })
        .detach();
    }
}

/// Close every ruler overlay.
fn close_all(cx: &mut App) {
    let handles = OPEN.with(|open| std::mem::take(&mut *open.borrow_mut()));

    for handle in handles {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

// ---- The overlay ----------------------------------------------------------------------------

/// This overlay's part of the picture.
struct Picture {
    crop: snip::Crop,
    render: Arc<RenderImage>,
    /// The window size it was worked out for.
    size: (f32, f32),
}

pub(crate) struct RulerView {
    shot: Arc<Shot>,
    /// The monitor it was opened on (logical pixels).
    opened: Option<(f32, f32, f32, f32)>,
    picture: Option<Picture>,
    focus_handle: FocusHandle,
    mode: Mode,
    tolerance: u8,
    /// Window pixels; off screen until the pointer moves.
    pointer: (f32, f32),
    /// Bounds: where the drag started, and the box (window pixels).
    drag_from: Option<(f32, f32)>,
    bounds: Option<((f32, f32), (f32, f32))>,
    /// `Copied 120 × 32`, shown in the toolbar.
    copied: Option<String>,
}

impl Focusable for RulerView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl RulerView {
    fn new(shot: Arc<Shot>, opened: Option<(f32, f32, f32, f32)>, cx: &mut Context<Self>) -> Self {
        Self {
            shot,
            opened,
            picture: None,
            focus_handle: cx.focus_handle(),
            mode: Mode::Spacing,
            tolerance: TOLERANCE,
            pointer: (-1000.0, -1000.0),
            drag_from: None,
            bounds: None,
            copied: None,
        }
    }

    /// Work out this window's part of the picture (again when its size changes: it becomes
    /// full screen after opening).
    fn ensure_picture(&mut self, window: &Window, cx: &App) {
        let size = snip::SnipView::window_size(window);

        if self
            .picture
            .as_ref()
            .is_some_and(|picture| picture.size == size)
        {
            return;
        }

        let pixels = &self.shot.pixels;
        let crop = snip::overlay_crop(
            window,
            cx,
            self.opened,
            &self.shot.monitors,
            (pixels.width(), pixels.height()),
        );
        let frame =
            image::imageops::crop_imm(pixels.as_ref(), crop.x, crop.y, crop.width, crop.height)
                .to_image();

        self.picture = Some(Picture {
            crop,
            render: snip::render_image(&frame),
            size,
        });
        self.bounds = None;
    }

    /// Picture pixels per window pixel, on each axis.
    fn scale(picture: &Picture) -> (f32, f32) {
        (
            picture.crop.width as f32 / picture.size.0.max(1.0),
            picture.crop.height as f32 / picture.size.1.max(1.0),
        )
    }

    /// A window point as a picture pixel.
    fn to_picture(picture: &Picture, (x, y): (f32, f32)) -> (u32, u32) {
        let (kx, ky) = Self::scale(picture);
        let px = ((x * kx).floor().max(0.0) as u32).min(picture.crop.width.saturating_sub(1));
        let py = ((y * ky).floor().max(0.0) as u32).min(picture.crop.height.saturating_sub(1));

        (picture.crop.x + px, picture.crop.y + py)
    }

    /// A picture pixel's left/top edge in window pixels.
    fn to_window(picture: &Picture, (x, y): (u32, u32)) -> (f32, f32) {
        let (kx, ky) = Self::scale(picture);

        (
            (x.saturating_sub(picture.crop.x)) as f32 / kx,
            (y.saturating_sub(picture.crop.y)) as f32 / ky,
        )
    }

    fn pointer_on_screen(&self) -> bool {
        self.picture.as_ref().is_some_and(|picture| {
            (0.0..picture.size.0).contains(&self.pointer.0)
                && (0.0..picture.size.1).contains(&self.pointer.1)
        })
    }

    /// The edges around the pointer.
    fn edges_here(&self) -> Option<Edges> {
        let picture = self.picture.as_ref().filter(|_| self.pointer_on_screen())?;
        let crop = picture.crop;

        Some(edges(
            &self.shot.pixels,
            (crop.x, crop.y, crop.width, crop.height),
            Self::to_picture(picture, self.pointer),
            self.tolerance,
        ))
    }

    /// The bounds box in picture pixels: (width, height).
    fn bounds_size(&self) -> Option<(u32, u32)> {
        let picture = self.picture.as_ref()?;
        let (a, b) = self.bounds?;
        let (ax, ay) = Self::to_picture(picture, (a.0.min(b.0), a.1.min(b.1)));
        let (bx, by) = Self::to_picture(picture, (a.0.max(b.0), a.1.max(b.1)));

        Some((bx - ax + 1, by - ay + 1))
    }

    /// What is measured now, as text.
    fn measurement(&self) -> Option<String> {
        match self.mode {
            Mode::Bounds => self
                .bounds_size()
                .map(|(width, height)| label(Mode::Bounds, width, height)),
            mode => self
                .edges_here()
                .map(|edges| label(mode, edges.width(), edges.height())),
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.measurement() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            self.copied = Some(format!("Copied {text}"));
            cx.notify();
        }
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.bounds = None;
        self.drag_from = None;
        self.copied = None;
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer = (f32::from(event.position.x), f32::from(event.position.y));

        if let Some(from) = self.drag_from {
            self.bounds = Some((from, self.pointer));
        }

        cx.notify();
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = (f32::from(event.position.x), f32::from(event.position.y));

        match event.button {
            MouseButton::Right => close_all(cx),
            MouseButton::Left if self.mode == Mode::Bounds => {
                window.focus(&self.focus_handle, cx);
                self.drag_from = Some(at);
                self.bounds = None;
                self.copied = None;
                cx.notify();
            }
            MouseButton::Left => {
                window.focus(&self.focus_handle, cx);
                self.pointer = at;
                self.copy(cx);
            }
            _ => {}
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.drag_from.take() else {
            return;
        };
        let to = (f32::from(event.position.x), f32::from(event.position.y));

        if (to.0 - from.0).abs() < MIN_DRAG && (to.1 - from.1).abs() < MIN_DRAG {
            self.bounds = None;
        } else {
            self.bounds = Some((from, to));
            self.copy(cx);
        }

        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let step = self
            .picture
            .as_ref()
            .map_or(1.0, |picture| 1.0 / Self::scale(picture).0.max(0.01));

        match keystroke.key.as_str() {
            "escape" => close_all(cx),
            "c" if keystroke.modifiers.control || keystroke.modifiers.platform => self.copy(cx),
            "1" | "2" | "3" | "4" => {
                if let Some(mode) = keystroke
                    .key
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| Mode::ALL.get(n - 1))
                {
                    self.set_mode(*mode, cx);
                }
            }
            "+" | "=" => {
                self.tolerance = self.tolerance.saturating_add(TOLERANCE_STEP).min(128);
                cx.notify();
            }
            "-" => {
                self.tolerance = self.tolerance.saturating_sub(TOLERANCE_STEP);
                cx.notify();
            }
            "left" => self.nudge((-step, 0.0), cx),
            "right" => self.nudge((step, 0.0), cx),
            "up" => self.nudge((0.0, -step), cx),
            "down" => self.nudge((0.0, step), cx),
            _ => {}
        }
    }

    fn nudge(&mut self, (dx, dy): (f32, f32), cx: &mut Context<Self>) {
        if self.pointer_on_screen() {
            self.pointer = (self.pointer.0 + dx, self.pointer.1 + dy);
            cx.notify();
        }
    }

    // ---- Drawing ----

    fn line(left: f32, top: f32, width: f32, height: f32) -> AnyElement {
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width.max(1.0)))
            .h(px(height.max(1.0)))
            .bg(rgb(LINE))
            .into_any_element()
    }

    fn tag(text: String, at: (f32, f32), window: (f32, f32)) -> AnyElement {
        let (width, height) = (text.chars().count() as f32 * 8.0 + 20.0, 24.0);
        let (x, y) = snip::place_beside(at, (width, height), window);

        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .px_2()
            .py_0p5()
            .rounded_md()
            .bg(rgb(LINE))
            .text_sm()
            .text_color(rgb(0xffffff))
            .child(text)
            .into_any_element()
    }

    /// The lines between the edges around the pointer, with ticks at the ends.
    fn spacing_layers(&self, picture: &Picture, layers: &mut Vec<AnyElement>) {
        let Some(edges) = self.edges_here() else {
            return;
        };
        let (left, top) = Self::to_window(picture, (edges.left, edges.top));
        let (right, bottom) = Self::to_window(picture, (edges.right + 1, edges.bottom + 1));
        let (x, y) = self.pointer;
        const TICK: f32 = 10.0;

        if self.mode != Mode::Vertical {
            layers.push(Self::line(left, y, right - left, 1.0));
            layers.push(Self::line(left, y - TICK / 2.0, 1.0, TICK));
            layers.push(Self::line(right - 1.0, y - TICK / 2.0, 1.0, TICK));
        }

        if self.mode != Mode::Horizontal {
            layers.push(Self::line(x, top, 1.0, bottom - top));
            layers.push(Self::line(x - TICK / 2.0, top, TICK, 1.0));
            layers.push(Self::line(x - TICK / 2.0, bottom - 1.0, TICK, 1.0));
        }

        layers.push(Self::tag(
            label(self.mode, edges.width(), edges.height()),
            self.pointer,
            picture.size,
        ));
    }

    fn bounds_layers(&self, picture: &Picture, layers: &mut Vec<AnyElement>) {
        let (x, y) = self.pointer;

        let Some(((ax, ay), (bx, by))) = self.bounds else {
            // A crosshair to aim the drag.
            if self.pointer_on_screen() {
                layers.push(Self::line(0.0, y, picture.size.0, 1.0));
                layers.push(Self::line(x, 0.0, 1.0, picture.size.1));
            }

            return;
        };
        let (left, top) = (ax.min(bx), ay.min(by));
        let (width, height) = ((ax - bx).abs(), (ay - by).abs());

        layers.push(
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .h(px(height))
                .border_1()
                .border_color(rgb(LINE))
                .bg(rgba((LINE << 8) | 0x22))
                .into_any_element(),
        );

        if let Some((w, h)) = self.bounds_size() {
            layers.push(Self::tag(
                label(Mode::Bounds, w, h),
                (left + width, top + height),
                picture.size,
            ));
        }
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .p_1()
            .rounded_xl()
            .bg(rgba(PANEL))
            .border_1()
            .border_color(rgba(PANEL_BORDER))
            .shadow_lg()
            .text_sm();

        for (index, mode) in Mode::ALL.into_iter().enumerate() {
            let selected = mode == self.mode;

            bar = bar.child(
                div()
                    .id(SharedString::from(format!("ruler-mode-{index}")))
                    .px_3()
                    .py_1()
                    .rounded_lg()
                    .cursor_pointer()
                    .text_color(rgb(if selected { 0xffffff } else { 0xa1a1aa }))
                    .when(selected, |pill| pill.bg(rgba(0xffffff26)))
                    .hover(|pill| pill.bg(rgba(0xffffff1a)))
                    .child(format!("{}  {}", index + 1, mode.name()))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_mode(mode, cx))),
            );
        }

        let note = self.copied.clone().unwrap_or_else(|| {
            format!(
                "Tolerance {} (+/-) \u{b7} click copies \u{b7} Esc closes",
                self.tolerance
            )
        });

        bar.child(div().px_3().text_color(rgb(0xd4d4d8)).child(note))
            .into_any_element()
    }
}

impl Render for RulerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_picture(window, cx);

        let mut layers: Vec<AnyElement> = Vec::new();

        if let Some(picture) = self.picture.as_ref() {
            layers.push(
                img(picture.render.clone())
                    .absolute()
                    .left_0()
                    .top_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .into_any_element(),
            );

            match self.mode {
                Mode::Bounds => self.bounds_layers(picture, &mut layers),
                _ => self.spacing_layers(picture, &mut layers),
            }
        }

        layers.push(
            div()
                .absolute()
                .top(px(16.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(self.toolbar(cx))
                .into_any_element(),
        );

        div()
            .id("ruler")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .bg(rgb(0x000000))
            .cursor(CursorStyle::Crosshair)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .children(layers)
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// White, with a gray box from (10, 20) to (29, 34) inclusive.
    fn picture() -> RgbaImage {
        RgbaImage::from_fn(64, 48, |x, y| {
            if (10..30).contains(&x) && (20..35).contains(&y) {
                Rgba([128, 128, 128, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        })
    }

    #[test]
    fn finds_the_box_around_a_point() {
        let found = edges(&picture(), (0, 0, 64, 48), (15, 25), TOLERANCE);

        assert_eq!(
            found,
            Edges {
                left: 10,
                right: 29,
                top: 20,
                bottom: 34
            }
        );
        assert_eq!((found.width(), found.height()), (20, 15));
    }

    #[test]
    fn stops_at_the_area_and_clamps_the_point() {
        // Outside the box the run reaches the area's edges.
        // Above the box: across the whole picture, down to the box's top.
        let found = edges(&picture(), (0, 0, 64, 48), (15, 2), TOLERANCE);

        assert_eq!((found.left, found.right, found.top), (0, 63, 0));
        assert_eq!(found.bottom, 19);

        let clamped = edges(&picture(), (32, 0, 32, 48), (0, 25), TOLERANCE);

        assert_eq!((clamped.left, clamped.right), (32, 63));
    }

    #[test]
    fn tolerance_decides_what_is_the_same_color() {
        let gradient = RgbaImage::from_fn(10, 1, |x, _| Rgba([(x * 10) as u8, 0, 0, 255]));

        assert_eq!(edges(&gradient, (0, 0, 10, 1), (0, 0), 0).right, 0);
        assert_eq!(edges(&gradient, (0, 0, 10, 1), (0, 0), 35).right, 3);
    }

    #[test]
    fn labels() {
        assert_eq!(label(Mode::Spacing, 120, 32), "120 \u{d7} 32");
        assert_eq!(label(Mode::Horizontal, 120, 32), "120");
        assert_eq!(label(Mode::Vertical, 120, 32), "32");
    }
}

// endregion: --- Tests
