//! Drawing the snip window: the top bar (window buttons, the file name, undo/redo and zoom,
//! the status), the tool rail on the left, the picture on its dotted stage, the side panel
//! and the action bar.

use super::layout::{BAR_H, RAIL_W, TITLE_H, window_size};
use super::panel::Tab;
use super::text_panel::MONO;
use super::window::{SnipResult, Tone};
use crate::markup::{self, COLORS, Rgb, Tool};
use gpui::{
    Bounds, BoxShadow, Context, CursorStyle, ElementId, Hsla, IntoElement, MouseButton,
    SharedString, Stateful, Window, canvas, div, fill, hsla, img, linear_color_stop,
    linear_gradient, point, prelude::*, px, rgb, rgba, size, svg,
};

pub(super) const WINDOW_BG: u32 = 0x16161e;
pub(super) const BAR_BG: u32 = 0x1c1c27;
pub(super) const PANEL_BG: u32 = 0x18181f;
pub(super) const STAGE_BG: u32 = 0x101016;
pub(super) const BORDER: u32 = 0xffffff1a;
pub(super) const TEXT: u32 = 0xe4e4e7;
pub(super) const DIM: u32 = 0xa1a1aa;

/// The keys for Copy, shown on its button.
const COPY_KEYS: &str = if cfg!(target_os = "macos") {
    "\u{2318}C"
} else {
    "Ctrl+C"
};

/// How a button looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// The main action (blue).
    Primary,
    /// Extract Text (green tint).
    Green,
    /// Auto-Redact (amber tint).
    Amber,
    /// Backdrop while on (purple tint).
    Purple,
    /// A grey pill.
    Muted,
    /// No background until hovered.
    Plain,
    /// Switched on.
    Active,
    /// Nothing to do now.
    Disabled,
    /// Deletes: red, with a red wash on hover.
    Danger,
}

impl Style {
    /// Background, hover background, text and border colours (RGBA).
    fn colors(self) -> (u32, u32, u32, u32) {
        match self {
            Style::Primary => (0x2563ebff, 0x3b82f6ff, 0xffffffff, 0x00000000),
            Style::Green => (0x10b9811f, 0x10b98138, 0x6ee7b7ff, 0x10b98159),
            Style::Amber => (0xf59e0b1f, 0xf59e0b38, 0xfcd34dff, 0xf59e0b59),
            Style::Purple => (0xa855f733, 0xa855f74d, 0xe9d5ffff, 0xa855f780),
            Style::Muted => (0xffffff14, 0xffffff24, 0xe4e4e7ff, 0x00000000),
            Style::Plain => (0x00000000, 0xffffff1a, 0xd4d4d8ff, 0x00000000),
            Style::Active => (0xffffff2e, 0xffffff38, 0xffffffff, 0x00000000),
            Style::Disabled => (0x00000000, 0x00000000, 0x52525bff, 0x00000000),
            Style::Danger => (0x00000000, 0xf871712e, 0xf87171ff, 0x00000000),
        }
    }
}

pub(super) fn icon(path: &'static str, size: f32, color: impl Into<Hsla>) -> impl IntoElement {
    svg()
        .path(path)
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

/// A button with an icon and, unless empty, a label.
pub(super) fn button(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    label: &'static str,
    style: Style,
) -> Stateful<gpui::Div> {
    let (bg, hover, fg, border) = style.colors();

    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .when(label.is_empty(), |b| b.p(px(6.)))
        .when(!label.is_empty(), |b| b.px_3().py(px(7.)))
        .rounded_md()
        .when(style != Style::Disabled, |b| {
            b.cursor(CursorStyle::PointingHand)
        })
        .text_xs()
        .whitespace_nowrap()
        .text_color(rgba(fg))
        .bg(rgba(bg))
        .when(border & 0xff != 0, |b| {
            b.border_1().border_color(rgba(border))
        })
        .hover(move |b| b.bg(rgba(hover)))
        .child(icon(icon_path, 15.0, rgba(fg)))
        .when(!label.is_empty(), |b| b.child(label))
}

/// A tooltip in the snip window's dark colours.
pub(super) fn tip(
    text: &'static str,
) -> impl Fn(&mut gpui::Window, &mut gpui::App) -> gpui::AnyView + 'static {
    crate::theme::tooltip(text, 0x27272aff, 0xe4e4e7, 0xffffff24)
}

/// A small button showing `text` (the zoom's minus and plus).
fn glyph_button(id: &'static str, text: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor(CursorStyle::PointingHand)
        .text_sm()
        .text_color(rgb(0xd4d4d8))
        .hover(|b| b.bg(rgba(0xffffff1a)))
        .child(text)
}

/// A tool on the rail: blue while in hand.
fn rail_button(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    active: bool,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(34.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_lg()
        .cursor(CursorStyle::PointingHand)
        .when(active, |b| b.bg(rgb(0x2563eb)))
        .when(!active, |b| b.hover(|b| b.bg(rgba(0xffffff14))))
        .child(icon(
            icon_path,
            17.0,
            rgb(if active { 0xffffff } else { 0xd4d4d8 }),
        ))
}

/// A small boxed value in the action bar.
fn chip(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgba(0xffffff0d))
        .border_1()
        .border_color(rgba(BORDER))
        .text_xs()
        .text_color(rgb(DIM))
        .whitespace_nowrap()
}

pub(super) fn to_u32(color: Rgb) -> u32 {
    u32::from(color[0]) << 16 | u32::from(color[1]) << 8 | u32::from(color[2])
}

fn divider() -> impl IntoElement {
    div().w(px(1.)).h(px(18.)).mx_1().bg(rgba(BORDER))
}

/// Empty space that moves the window when dragged.
fn grip(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_1()
        .h_full()
        .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
}

impl SnipResult {
    /// Close, minimise and maximise, as coloured dots.
    fn window_buttons(&self) -> impl IntoElement {
        let dot = |id: &'static str, color: u32| {
            div()
                .id(id)
                .size(px(12.))
                .rounded_full()
                .bg(rgb(color))
                .cursor(CursorStyle::PointingHand)
                .hover(|d| d.opacity(0.75))
        };

        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .gap_2()
            .child(dot("window-close", 0xff5f57).on_click(|_, window, _| window.remove_window()))
            .child(
                dot("window-minimize", 0xfebc2e).on_click(|_, window, _| window.minimize_window()),
            )
            .child(dot("window-zoom", 0x28c840).on_click(|_, window, _| window.zoom_window()))
    }

    /// The tools, then the colours, down the left side.
    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colored = self.tool.is_none_or(Tool::uses_color);
        let mut tools = div().flex().flex_col().items_center().gap_0p5();

        for tool in Tool::ALL {
            tools = tools.child(
                rail_button(
                    SharedString::from(format!("tool-{}", tool.name())),
                    tool.icon(),
                    self.tool == Some(tool),
                )
                .tooltip(tip(tool.tip()))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.pick_tool(Some(tool), window, cx)),
                ),
            );
        }

        // Thin, Medium, Thick: a dot of each size.
        let mut sizes = div().flex().flex_col().items_center().gap_0p5();

        for (index, (name, _)) in markup::SIZES.into_iter().enumerate() {
            let selected = self.size == index;
            let dot = 4.0 + 3.0 * index as f32;

            sizes = sizes.child(
                div()
                    .id(SharedString::from(format!("size-{index}")))
                    .size(px(26.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .cursor(CursorStyle::PointingHand)
                    .when(selected, |d| d.bg(rgba(0xffffff26)))
                    .when(!selected, |d| d.hover(|d| d.bg(rgba(0xffffff14))))
                    .tooltip(tip(name))
                    .child(div().size(px(dot)).rounded_full().bg(rgb(if selected {
                        0xffffff
                    } else {
                        0xa1a1aa
                    })))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.pick_size(index, window, cx)),
                    ),
            );
        }

        let mut colors = div().flex().flex_col().items_center().gap(px(6.));

        for color in COLORS {
            let selected = self.color == color;

            colors = colors.child(
                div()
                    .id(SharedString::from(format!("color-{:06x}", to_u32(color))))
                    .size(px(18.))
                    .flex_shrink_0()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(CursorStyle::PointingHand)
                    .when(selected, |d| d.border_2().border_color(rgb(0xffffff)))
                    .when(!colored, |d| d.opacity(0.35))
                    .child(
                        div()
                            .size(px(if selected { 10. } else { 14. }))
                            .rounded_full()
                            .bg(rgb(to_u32(color))),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.pick_color(color, window, cx)),
                    ),
            );
        }

        div()
            .w(px(RAIL_W))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .py_2()
            .overflow_hidden()
            .bg(rgb(BAR_BG))
            .border_r_1()
            .border_color(rgba(BORDER))
            .child(tools)
            .child(div().w(px(24.)).h(px(1.)).my_2().bg(rgba(BORDER)))
            .child(
                div()
                    .id("grip-rail")
                    .flex_1()
                    .w_full()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()),
            )
            .child(sizes)
            .child(div().w(px(24.)).h(px(1.)).my_2().bg(rgba(BORDER)))
            .child(colors)
    }

    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.redacting || self.status.0 == Tone::Busy;
        let history = |on: bool| if on { Style::Plain } else { Style::Disabled };
        let zoom = (self.zoom_share(window) * 100.0).round();
        let (tone, message) = &self.status;
        let dot = match tone {
            Tone::Ok => 0x22c55e,
            Tone::Busy => 0xf59e0b,
            Tone::Error => 0xef4444,
        };
        // Left and right take the same room, so the middle is in the middle.
        let side = || {
            div()
                .flex_1()
                .flex_basis(px(0.))
                .min_w_0()
                .h_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
        };

        div()
            .flex()
            .flex_col()
            .h(px(TITLE_H))
            .flex_shrink_0()
            .rounded_t_xl()
            .bg(rgb(BAR_BG))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .px_4()
                    .gap_3()
                    .child(
                        side()
                            .child(self.window_buttons())
                            .child(divider())
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .child(self.name.clone()),
                            )
                            .child(grip("grip-left")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap_0p5()
                            .p(px(3.))
                            .rounded_lg()
                            .bg(rgb(0x0e0e14))
                            .border_1()
                            .border_color(rgba(BORDER))
                            .child(
                                button(
                                    "undo",
                                    "icons/undo.svg",
                                    "",
                                    history(self.history.can_undo()),
                                )
                                .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))),
                            )
                            .child(
                                button(
                                    "redo",
                                    "icons/redo.svg",
                                    "",
                                    history(self.history.can_redo()),
                                )
                                .on_click(cx.listener(|this, _, window, cx| this.redo(window, cx))),
                            )
                            .child(divider())
                            .child(glyph_button("zoom-out", "\u{2212}").on_click(cx.listener(
                                |this, _, window, cx| this.zoom_step(false, None, window, cx),
                            )))
                            .child(
                                div()
                                    .id("zoom-fit")
                                    .w(px(48.))
                                    .flex()
                                    .justify_center()
                                    .text_xs()
                                    .font_family(MONO)
                                    .text_color(rgb(TEXT))
                                    .cursor(CursorStyle::PointingHand)
                                    .child(format!("{zoom}%"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.zoom_to(None, None, window, cx)
                                    })),
                            )
                            .child(glyph_button("zoom-in", "+").on_click(cx.listener(
                                |this, _, window, cx| this.zoom_step(true, None, window, cx),
                            ))),
                    )
                    .child(
                        side()
                            .child(grip("grip-right"))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w_0()
                                    .max_w(px(240.))
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .child(
                                        div()
                                            .size(px(7.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(rgb(dot)),
                                    )
                                    .child(div().min_w_0().truncate().child(message.clone())),
                            )
                            .child(
                                button(
                                    "panel-toggle",
                                    "icons/sidebar.svg",
                                    "",
                                    if self.panel.is_some() {
                                        Style::Active
                                    } else {
                                        Style::Plain
                                    },
                                )
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.toggle_panel(window, cx)
                                    }),
                                ),
                            ),
                    ),
            )
            // A thin line: blue while something works in the background.
            .child(div().h(px(if busy { 2. } else { 1. })).bg(rgba(if busy {
                0x3b82f6ff
            } else {
                BORDER
            })))
    }

    fn action_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (w, h) = self.shown.dimensions();
        let covered = self.redacted.as_ref().map(|redacted| redacted.count);
        let marks = self.edits().marks.len();

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(BAR_H))
            .flex_shrink_0()
            .px_4()
            .rounded_b_xl()
            .bg(rgb(BAR_BG))
            .border_t_1()
            .border_color(rgba(BORDER))
            .child(
                button("copy", "icons/copy.svg", "Copy", Style::Primary)
                    .child(
                        div()
                            .text_color(rgba(0xffffffa6))
                            .text_size(px(10.))
                            .child(COPY_KEYS),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child(
                button(
                    "extract-text",
                    "icons/type.svg",
                    "Extract Text",
                    Style::Green,
                )
                .on_click(cx.listener(|this, _, window, cx| this.extract_text(window, cx))),
            )
            .child(
                button(
                    "auto-redact",
                    "icons/lock.svg",
                    match (self.redacting, covered) {
                        (true, _) => "Redacting\u{2026}",
                        (false, Some(_)) => "Undo Redact",
                        (false, None) => "Auto-Redact",
                    },
                    Style::Amber,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_redact(window, cx))),
            )
            .child(
                button(
                    "backdrop",
                    "icons/frame.svg",
                    "Backdrop",
                    if self.backdrop_on {
                        Style::Purple
                    } else {
                        Style::Plain
                    },
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_backdrop(window, cx))),
            )
            .child(
                button("pin", "icons/pin.svg", "Pin", Style::Plain)
                    .on_click(cx.listener(|this, _, window, cx| this.pin(window, cx))),
            )
            .child(
                button("save", "icons/download.svg", "Save", Style::Plain)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .child(grip("grip-bottom"))
            .when_some(self.hover_color, |bar, color| {
                bar.child(
                    chip("pixel-color")
                        .font_family(MONO)
                        .cursor(CursorStyle::PointingHand)
                        .hover(|d| d.bg(rgba(0xffffff1a)))
                        .child(
                            div()
                                .size(px(10.))
                                .rounded_full()
                                .border_1()
                                .border_color(rgba(0xffffff4d))
                                .bg(rgb(to_u32(color))),
                        )
                        .child(format!("#{:06X}", to_u32(color)))
                        .on_click(cx.listener(move |this, _, _, cx| this.copy_color(color, cx))),
                )
            })
            .child(
                chip("layers-count")
                    .cursor(CursorStyle::PointingHand)
                    .hover(|d| d.bg(rgba(0xffffff1a)))
                    .child(format!("Layers ({marks})"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.toggle_tab(Tab::Layers, window, cx)),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_family(MONO)
                    .text_color(rgb(0x71717a))
                    .whitespace_nowrap()
                    .child(format!("{w} \u{d7} {h} px")),
            )
    }

    /// The picture (on its backdrop when on) on the dotted stage.
    fn stage(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fit = self.fit_in(window);
        let (w, h) = fit.size();
        let cursor = match self.tool {
            None if self.panning.is_some() => CursorStyle::ClosedHand,
            None if fit.pannable => CursorStyle::OpenHand,
            None => CursorStyle::Arrow,
            Some(Tool::Text) => CursorStyle::IBeam,
            Some(_) => CursorStyle::Crosshair,
        };
        // Positions are relative to the stage, which starts right of the rail, under the
        // top bar.
        let (x, y) = (fit.x - RAIL_W, fit.y - TITLE_H);
        let k = fit.k;

        let picture = match self.backdrop() {
            Some(backdrop) => {
                let (from, to) = backdrop.colors();
                let (blur, drop, opacity) = backdrop.shadow_shape();
                let radius = backdrop.roundness as f32 * k;

                div()
                    .absolute()
                    .left(px(x - fit.frame))
                    .top(px(y - fit.frame))
                    .w(px(w + 2.0 * fit.frame))
                    .h(px(h + 2.0 * fit.frame))
                    .rounded(px(backdrop.outer_radius() * k))
                    .overflow_hidden()
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(rgb(to_u32(from)), 0.0),
                        linear_color_stop(rgb(to_u32(to)), 1.0),
                    ))
                    .child(
                        div()
                            .absolute()
                            .left(px(fit.frame))
                            .top(px(fit.frame))
                            .w(px(w))
                            .h(px(h))
                            .rounded(px(radius))
                            .cursor(cursor)
                            .when(backdrop.shadow > 0 && backdrop.padding > 0, |d| {
                                d.shadow(vec![BoxShadow {
                                    color: hsla(0.0, 0.0, 0.0, opacity),
                                    offset: point(px(0.), px(drop * k)),
                                    blur_radius: px(blur * k),
                                    spread_radius: px(0.),
                                    inset: false,
                                }])
                            })
                            .child(img(self.render.clone()).size_full().rounded(px(radius))),
                    )
            }
            None => div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .rounded(px(4.))
                .cursor(cursor)
                .shadow(vec![BoxShadow {
                    color: hsla(0.0, 0.0, 0.0, 0.5),
                    offset: point(px(0.), px(4.)),
                    blur_radius: px(18.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .child(img(self.render.clone()).size_full().rounded(px(4.))),
        };

        div()
            .id("stage")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(rgb(STAGE_BG))
            // Drawing on the picture; the space around it moves the window (or, zoomed in,
            // the picture).
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_picture_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(
                canvas(
                    |_, _, _| {},
                    |bounds, _, window, _| {
                        const STEP: f32 = 18.0;

                        let dot = rgba(0xffffff17);
                        let (left, top) = (f32::from(bounds.left()), f32::from(bounds.top()));
                        let (right, bottom) =
                            (f32::from(bounds.right()), f32::from(bounds.bottom()));
                        let mut y = top + STEP / 2.0;

                        while y < bottom {
                            let mut x = left + STEP / 2.0;

                            while x < right {
                                window.paint_quad(fill(
                                    Bounds::new(point(px(x), px(y)), size(px(1.5), px(1.5))),
                                    dot,
                                ));
                                x += STEP;
                            }
                            y += STEP;
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(picture)
    }
}

impl Render for SnipResult {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Fit the window to the picture's real size on this display, once.
        if !self.sized {
            self.sized = true;

            let (width, height) = window_size(
                self.picture.dimensions(),
                window.scale_factor(),
                self.screen(window, cx),
                false,
            );

            window.resize(size(px(width), px(height)));
        }

        let fit = self.fit_in(window);

        div()
            .id("snip-result")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .rounded_xl()
            .bg(rgb(WINDOW_BG))
            .text_color(rgb(TEXT))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(self.title_bar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(self.rail(cx))
                    .child(self.stage(window, cx))
                    .children(self.panel_view(cx)),
            )
            .child(self.action_bar(cx))
            .child(self.overlay_layer(fit, window))
            // The window's edge, drawn over everything so it takes no room from the layout
            // (window and picture positions stay the same).
            .child(
                div()
                    .absolute()
                    .size_full()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgba(0xffffff26)),
            )
    }
}
