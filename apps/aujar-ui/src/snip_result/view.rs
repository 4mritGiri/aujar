//! Drawing the snip window: the top bar (window buttons, tools, colours, Frame, undo and
//! redo), the picture on its stage, the text panel and the action bar.

use super::layout::{BAR_H, TITLE_H, window_size};
use super::{SnipResult, Tone};
use crate::markup::{self, COLORS, Rgb, Tool};
use gpui::{
    Context, CursorStyle, ElementId, Hsla, IntoElement, MouseButton, SharedString, Stateful,
    Window, div, img, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba, size, svg,
};

pub(super) const WINDOW_BG: u32 = 0x16161e;
pub(super) const BAR_BG: u32 = 0x1c1c27;
pub(super) const STAGE_BG: u32 = 0x101016;
pub(super) const BORDER: u32 = 0xffffff1a;
const TEXT: u32 = 0xe4e4e7;
const DIM: u32 = 0xa1a1aa;

/// How a button looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// The main action (blue).
    Primary,
    /// Extract Text (green tint).
    Green,
    /// Auto-Redact (amber tint).
    Amber,
    /// Frame while on (purple tint).
    Purple,
    /// A grey pill.
    Muted,
    /// No background until hovered.
    Plain,
    /// The tool in hand.
    Active,
    /// Nothing to do now.
    Disabled,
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
        .items_center()
        .gap_1p5()
        .when(label.is_empty(), |b| b.p(px(6.)))
        .when(!label.is_empty(), |b| b.px_3().py(px(6.)))
        .rounded_md()
        .when(style != Style::Disabled, |b| {
            b.cursor(CursorStyle::PointingHand)
        })
        .text_xs()
        .text_color(rgba(fg))
        .bg(rgba(bg))
        .when(border & 0xff != 0, |b| {
            b.border_1().border_color(rgba(border))
        })
        .hover(move |b| b.bg(rgba(hover)))
        .child(icon(icon_path, 15.0, rgba(fg)))
        .when(!label.is_empty(), |b| b.child(label))
}

pub(super) fn to_u32(color: Rgb) -> u32 {
    u32::from(color[0]) << 16 | u32::from(color[1]) << 8 | u32::from(color[2])
}

fn divider() -> impl IntoElement {
    div().w(px(1.)).h(px(20.)).mx_1().bg(rgba(BORDER))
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
            .gap_2()
            .child(dot("window-close", 0xff5f57).on_click(|_, window, _| window.remove_window()))
            .child(
                dot("window-minimize", 0xfebc2e).on_click(|_, window, _| window.minimize_window()),
            )
            .child(dot("window-zoom", 0x28c840).on_click(|_, window, _| window.zoom_window()))
    }

    fn tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut group = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_0p5()
            .p(px(3.))
            .rounded_lg()
            .bg(rgb(0x0e0e14))
            .border_1()
            .border_color(rgba(BORDER));

        for tool in Tool::ALL {
            group = group.child(
                button(
                    SharedString::from(format!("tool-{}", tool.name())),
                    tool.icon(),
                    "",
                    if self.tool == Some(tool) {
                        Style::Active
                    } else {
                        Style::Plain
                    },
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.pick_tool(Some(tool), window, cx)),
                ),
            );
        }

        group
    }

    fn colors(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colored = self.tool.is_none_or(Tool::uses_color);
        let mut row = div().flex().flex_row().items_center().gap_2();

        for color in COLORS {
            let selected = self.color == color;

            row = row.child(
                div()
                    .id(SharedString::from(format!("color-{:06x}", to_u32(color))))
                    .size(px(20.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(CursorStyle::PointingHand)
                    .when(selected, |d| d.border_2().border_color(rgb(0xffffff)))
                    .when(!colored, |d| d.opacity(0.35))
                    .child(
                        div()
                            .size(px(if selected { 12. } else { 16. }))
                            .rounded_full()
                            .bg(rgb(to_u32(color))),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.pick_color(color, window, cx)),
                    ),
            );
        }

        row
    }

    fn title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.redacting || self.status.0 == Tone::Busy;
        let frame_style = if self.framed {
            Style::Purple
        } else {
            Style::Muted
        };
        let history = |on: bool| if on { Style::Plain } else { Style::Disabled };

        div()
            .flex()
            .flex_col()
            .h(px(TITLE_H))
            .rounded_t_xl()
            .bg(rgb(BAR_BG))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .child(self.window_buttons())
                    .child(divider())
                    .child(self.tools(cx))
                    .child(grip("grip-left"))
                    .child(self.colors(cx))
                    .child(grip("grip-right"))
                    .child(
                        button("frame", "icons/frame.svg", "Frame", frame_style).on_click(
                            cx.listener(|this, _, window, cx| this.toggle_frame(window, cx)),
                        ),
                    )
                    .child(divider())
                    .child(
                        div()
                            .flex()
                            .flex_row()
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
                            ),
                    ),
            )
            // A thin progress line: blue while something works in the background.
            .child(
                div()
                    .mx_3()
                    .mb_1()
                    .h(px(3.))
                    .rounded_full()
                    .bg(rgba(if busy { 0x3b82f6ff } else { 0xffffff1f })),
            )
    }

    fn action_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (w, h) = self.shown.dimensions();
        let covered = self.redacted.as_ref().map(|redacted| redacted.count);
        let (tone, message) = &self.status;
        let dot = match tone {
            Tone::Ok => 0x22c55e,
            Tone::Busy => 0xf59e0b,
            Tone::Error => 0xef4444,
        };
        let hex = self
            .hover_color
            .map(|color| format!("#{:06X}", to_u32(color)));

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(BAR_H))
            .px_3()
            .rounded_b_xl()
            .bg(rgb(BAR_BG))
            .border_t_1()
            .border_color(rgba(BORDER))
            .child(
                button("copy", "icons/copy.svg", "Copy", Style::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child(
                button(
                    "extract-text",
                    "icons/type.svg",
                    "Extract Text",
                    Style::Green,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_text_panel(window, cx))),
            )
            .child(
                button(
                    "auto-redact",
                    "icons/lock.svg",
                    if covered.is_some() {
                        "Undo Redact"
                    } else {
                        "Auto-Redact"
                    },
                    Style::Amber,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_redact(window, cx))),
            )
            .child(divider())
            .child(
                button("pin", "icons/pin.svg", "Pin", Style::Plain)
                    .on_click(cx.listener(|this, _, window, cx| this.pin(window, cx))),
            )
            .child(
                button("save", "icons/download.svg", "Save", Style::Plain)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .child(grip("grip-bottom"))
            .when_some(hex.zip(self.hover_color), |bar, (hex, color)| {
                bar.child(
                    div()
                        .id("pixel-color")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .cursor(CursorStyle::PointingHand)
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(
                            div()
                                .size(px(10.))
                                .rounded_full()
                                .border_1()
                                .border_color(rgba(0xffffff4d))
                                .bg(rgb(to_u32(color))),
                        )
                        .child(hex)
                        .on_click(cx.listener(move |this, _, _, cx| this.copy_color(color, cx))),
                )
            })
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .whitespace_nowrap()
                    .child(format!(
                        "{w} \u{d7} {h} px{}",
                        covered.map_or(String::new(), |n| format!(" \u{b7} {n} covered"))
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .max_w(px(260.))
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(
                        div()
                            .size(px(7.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(dot)),
                    )
                    .child(div().min_w_0().truncate().child(message.clone())),
            )
    }

    /// The picture (in its frame when framed) on the stage, with the marks being drawn.
    fn stage(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fit = self.fit_in(window);
        let (w, h) = fit.size();
        let cursor = match self.tool {
            None => CursorStyle::Arrow,
            Some(Tool::Text) => CursorStyle::IBeam,
            Some(_) => CursorStyle::Crosshair,
        };
        // Positions are relative to the stage, which starts under the top bar.
        let (x, y) = (fit.x, fit.y - TITLE_H);
        let picture = img(self.render.clone())
            .size_full()
            .rounded(px(if self.framed { fit.frame * 0.3 } else { 6.0 }));

        div()
            .id("stage")
            .relative()
            .flex_1()
            .h_full()
            .bg(rgb(STAGE_BG))
            // Drawing on the picture; the space around it moves the window.
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_picture_down))
            .when(self.framed, |stage| {
                let from = markup::FRAME_FROM;
                let to = markup::FRAME_TO;

                stage.child(
                    div()
                        .absolute()
                        .left(px(x - fit.frame))
                        .top(px(y - fit.frame))
                        .w(px(w + 2.0 * fit.frame))
                        .h(px(h + 2.0 * fit.frame))
                        .rounded(px(fit.frame * 0.5))
                        .bg(linear_gradient(
                            135.0,
                            linear_color_stop(rgb(to_u32(from)), 0.0),
                            linear_color_stop(rgb(to_u32(to)), 1.0),
                        )),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(w))
                    .h(px(h))
                    .cursor(cursor)
                    .when(!self.framed, |d| {
                        d.rounded(px(6.)).border_1().border_color(rgba(BORDER))
                    })
                    .child(picture),
            )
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
            .child(self.title_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(self.stage(window, cx))
                    .children(self.text_panel_view(cx)),
            )
            .child(self.action_bar(cx))
            .child(self.overlay_layer(fit))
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
