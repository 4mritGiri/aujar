//! The side panel and its tabs: OCR Text (in [`super::text_panel`]), Backdrop (a gradient
//! behind the picture, with padding, corner roundness and shadow) and Layers (each mark, to
//! turn off or delete, and the crop).

use super::layout::PANEL_W;
use super::view::{BORDER, DIM, PANEL_BG, Style, TEXT, button, icon, tip, to_u32};
use super::window::SnipResult;
use crate::markup::{BACKDROPS, Backdrop, MAX_PADDING, MAX_ROUNDNESS};
use gpui::{
    Context, CursorStyle, FontWeight, IntoElement, MouseButton, MouseDownEvent, Pixels,
    SharedString, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative, rgb, rgba,
};

/// The side panel's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Text,
    Backdrop,
    Layers,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Text, Tab::Backdrop, Tab::Layers];

    fn name(self) -> &'static str {
        match self {
            Tab::Text => "OCR Text",
            Tab::Backdrop => "Backdrop",
            Tab::Layers => "Layers",
        }
    }
}

/// The backdrop's sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slider {
    Padding,
    Roundness,
    Shadow,
}

impl Slider {
    const ALL: [Slider; 3] = [Slider::Padding, Slider::Roundness, Slider::Shadow];

    fn index(self) -> usize {
        self as usize
    }

    fn label(self) -> &'static str {
        match self {
            Slider::Padding => "Outer Padding",
            Slider::Roundness => "Corner Roundness",
            Slider::Shadow => "Shadow",
        }
    }

    fn max(self) -> u32 {
        match self {
            Slider::Padding => MAX_PADDING,
            Slider::Roundness => MAX_ROUNDNESS,
            Slider::Shadow => 100,
        }
    }

    fn get(self, backdrop: Backdrop) -> u32 {
        match self {
            Slider::Padding => backdrop.padding,
            Slider::Roundness => backdrop.roundness,
            Slider::Shadow => backdrop.shadow,
        }
    }

    fn set(self, backdrop: &mut Backdrop, value: u32) {
        match self {
            Slider::Padding => backdrop.padding = value,
            Slider::Roundness => backdrop.roundness = value,
            Slider::Shadow => backdrop.shadow = value,
        }
    }

    fn show(self, value: u32) -> String {
        match self {
            Slider::Shadow => format!("{value}%"),
            _ => format!("{value} px"),
        }
    }
}

impl SnipResult {
    /// Open the panel on `tab` (reading the text the first time OCR Text opens).
    pub(super) fn open_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.panel.is_some();

        self.panel = Some(tab);
        self.last_tab = tab;
        self.hovered_layer = None;

        if tab == Tab::Text && self.text_panel.is_none() {
            self.read_text(window, cx);
        }
        if !was_open {
            self.resize_for_panel(window, cx);
        }

        cx.notify();
    }

    /// Open the panel on `tab`, or close it when `tab` is open.
    pub(super) fn toggle_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(tab) {
            self.close_panel(window, cx);
        } else {
            self.open_tab(tab, window, cx);
        }
    }

    /// Open the panel on the tab last used, or close it.
    pub(super) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.is_some() {
            self.close_panel(window, cx);
        } else {
            self.open_tab(self.last_tab, window, cx);
        }
    }

    pub(super) fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.take().is_some() {
            self.hovered_layer = None;
            self.resize_for_panel(window, cx);
            cx.notify();
        }
    }

    /// Extract Text: open the OCR Text tab, or read again when it is open (after edits).
    pub(super) fn extract_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(Tab::Text) {
            self.read_text(window, cx);
        } else {
            self.open_tab(Tab::Text, window, cx);
        }
    }

    /// The Backdrop button: put the picture on the backdrop and show its settings.
    pub(super) fn show_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.backdrop_on {
            self.set_backdrop(true, self.backdrop, window, cx);
        }

        self.open_tab(Tab::Backdrop, window, cx);
    }

    /// Set `slider` from the pointer at window position `x` (on screen only; the result is
    /// copied when the slider is let go).
    pub(super) fn slide(&mut self, slider: Slider, x: Pixels, cx: &mut Context<Self>) {
        let track = self.slider_tracks.get()[slider.index()];
        let width = f32::from(track.size.width);

        if width <= 0.0 {
            return;
        }

        let share = (f32::from(x - track.origin.x) / width).clamp(0.0, 1.0);
        let mut backdrop = self.backdrop;

        slider.set(&mut backdrop, (share * slider.max() as f32).round() as u32);

        if backdrop != self.backdrop || !self.backdrop_on {
            self.backdrop = backdrop;
            self.backdrop_on = true;
            cx.notify();
        }
    }

    /// The slider was let go: keep and copy the result.
    pub(super) fn end_slide(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.sliding.take().is_none() {
            return false;
        }

        self.set_backdrop(true, self.backdrop, window, cx);
        true
    }

    pub(super) fn panel_view(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let open = self.panel?;
        let mut tabs = div()
            .flex_1()
            .flex()
            .flex_row()
            .gap_0p5()
            .p(px(3.))
            .rounded_lg()
            .bg(rgb(0x0e0e14))
            .border_1()
            .border_color(rgba(BORDER));

        for tab in Tab::ALL {
            let active = tab == open;

            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("tab-{}", tab.name())))
                    .flex_1()
                    .flex()
                    .justify_center()
                    .py(px(5.))
                    .rounded_md()
                    .text_xs()
                    .cursor(CursorStyle::PointingHand)
                    .text_color(rgb(if active { 0xffffff } else { DIM }))
                    .when(active, |d| d.bg(rgba(0xffffff1f)))
                    .hover(|d| d.text_color(rgb(0xffffff)))
                    .child(tab.name())
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_tab(tab, window, cx)),
                    ),
            );
        }

        let body = match open {
            Tab::Text => self.text_tab(cx).into_any_element(),
            Tab::Backdrop => self.backdrop_tab(cx).into_any_element(),
            Tab::Layers => self.layers_tab(cx).into_any_element(),
        };

        Some(
            div()
                .w(px(PANEL_W))
                .h_full()
                .flex()
                .flex_col()
                .gap_4()
                .p_4()
                .bg(rgb(PANEL_BG))
                .border_l_1()
                .border_color(rgba(BORDER))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(tabs)
                        .child(
                            button("panel-close", "icons/x.svg", "", Style::Plain).on_click(
                                cx.listener(|this, _, window, cx| this.close_panel(window, cx)),
                            ),
                        ),
                )
                .child(body),
        )
    }

    fn backdrop_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.backdrop_on;
        let tile = |id: SharedString| {
            div()
                .id(id)
                .flex_1()
                .h(px(40.))
                .rounded_lg()
                .cursor(CursorStyle::PointingHand)
                .hover(|d| d.opacity(0.85))
        };
        let mut presets = div().flex().flex_row().gap_2().child(
            tile("backdrop-none".into())
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(rgb(TEXT))
                .bg(rgba(0xffffff0a))
                .border_1()
                .border_color(rgba(if on { BORDER } else { 0xffffffff }))
                .child("None")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.set_backdrop(false, this.backdrop, window, cx);
                })),
        );

        for (preset, (from, to)) in BACKDROPS.into_iter().enumerate() {
            let selected = on && self.backdrop.preset == preset;

            presets = presets.child(
                tile(SharedString::from(format!("backdrop-{preset}")))
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(rgb(to_u32(from)), 0.0),
                        linear_color_stop(rgb(to_u32(to)), 1.0),
                    ))
                    .border_2()
                    .border_color(rgba(if selected { 0xffffffff } else { 0x00000000 }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let backdrop = Backdrop {
                            preset,
                            ..this.backdrop
                        };

                        this.set_backdrop(true, backdrop, window, cx);
                    })),
            );
        }

        let mut sliders = div().flex().flex_col().gap_4();

        for slider in Slider::ALL {
            sliders = sliders.child(self.slider_view(slider, cx));
        }

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_4()
            .child(section("Backdrops"))
            .child(presets)
            .child(sliders)
            .child(div().flex_1())
            .child(
                button(
                    "backdrop-copy",
                    "icons/copy.svg",
                    "Copy Framed Image",
                    Style::Primary,
                )
                .justify_center()
                .py(px(9.))
                .on_click(cx.listener(|this, _, window, cx| {
                    if !this.backdrop_on {
                        this.set_backdrop(true, this.backdrop, window, cx);
                    }
                    this.copy(window, cx);
                })),
            )
    }

    fn slider_view(&self, slider: Slider, cx: &mut Context<Self>) -> impl IntoElement {
        let value = slider.get(self.backdrop);
        let share = value as f32 / slider.max() as f32;
        let tracks = self.slider_tracks.clone();
        let index = slider.index();

        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .when(!self.backdrop_on, |d| d.opacity(0.5))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .text_xs()
                    .child(div().flex_1().text_color(rgb(TEXT)).child(slider.label()))
                    .child(div().text_color(rgb(DIM)).child(slider.show(value))),
            )
            .child(
                div()
                    .id(SharedString::from(format!("slider-{index}")))
                    .relative()
                    .w_full()
                    .h(px(16.))
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.sliding = Some(slider);
                            this.slide(slider, event.position.x, cx);
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(6.))
                            .left_0()
                            .w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(rgba(0xffffff1f)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(6.))
                            .left_0()
                            .w(relative(share))
                            .h(px(4.))
                            .rounded_full()
                            .bg(rgb(0x3b82f6)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left(relative(share))
                            .ml(px(-8.))
                            .size(px(16.))
                            .rounded_full()
                            .bg(rgb(0xffffff))
                            .shadow_sm(),
                    )
                    // Where the track is, for turning the pointer's position into a value.
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                let mut all = tracks.get();

                                all[index] = bounds;
                                tracks.set(all);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
    }

    fn layers_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let edits = self.edits();
        let empty = edits.marks.is_empty() && edits.crop.is_none();
        let mut list = div()
            .id("layers")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_0p5();

        // Newest on top, as they are drawn.
        for (index, mark) in edits.marks.iter().enumerate().rev() {
            let hidden = edits.is_hidden(index);

            list = list.child(
                layer_row(
                    ("layer", index),
                    mark.tool().icon(),
                    mark.color(),
                    mark.label(),
                    hidden,
                    self.hovered_layer == Some(index),
                )
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hovered_layer = Some(index);
                    } else if this.hovered_layer == Some(index) {
                        this.hovered_layer = None;
                    }
                    cx.notify();
                }))
                .child(
                    button(
                        ("layer-eye", index),
                        if hidden {
                            "icons/eye-off.svg"
                        } else {
                            "icons/eye.svg"
                        },
                        "",
                        Style::Plain,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.edit(|edits| edits.toggle_hidden(index), window, cx);
                    })),
                )
                .child(
                    button(("layer-delete", index), "icons/x.svg", "", Style::Danger)
                        .tooltip(tip("Delete mark (Ctrl+Z brings it back)"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.hovered_layer = None;
                            this.edit(|edits| edits.remove(index), window, cx);
                        })),
                ),
            );
        }

        if let Some(crop) = edits.crop {
            list = list.child(
                layer_row(
                    "layer-crop",
                    "icons/crop.svg",
                    None,
                    format!("Crop {} \u{d7} {}", crop.width, crop.height),
                    false,
                    false,
                )
                .child(
                    button("layer-crop-delete", "icons/x.svg", "", Style::Danger)
                        .tooltip(tip("Undo the crop (Ctrl+Z brings it back)"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.edit(|edits| edits.crop = None, window, cx);
                        })),
                ),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(section(if empty {
                "Nothing drawn yet"
            } else {
                "Marks, newest first"
            }))
            .when(empty, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child("Pick a tool on the left and draw on the picture. Each mark shows up here, to turn off or delete."),
                )
            })
            .child(list)
            .child(
                button(
                    "layers-clear",
                    "icons/x.svg",
                    "Clear All",
                    if empty { Style::Disabled } else { Style::Danger },
                )
                .justify_center()
                .when(!empty, |this| {
                    this.tooltip(tip("Delete every mark and the crop (Ctrl+Z brings them back)"))
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.hovered_layer = None;
                    this.edit(
                        |edits| {
                            edits.marks.clear();
                            edits.hidden.clear();
                            edits.crop = None;
                        },
                        window,
                        cx,
                    );
                })),
            )
    }
}

/// A small heading in the panel.
fn section(text: &'static str) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(DIM))
        .child(text)
}

/// A row in the layers list: the tool's icon, the colour, the name; buttons go after.
fn layer_row(
    id: impl Into<gpui::ElementId>,
    icon_path: &'static str,
    color: Option<[u8; 3]>,
    label: String,
    hidden: bool,
    hovered: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .pl_2()
        .py_0p5()
        .rounded_md()
        .when(hovered, |d| d.bg(rgba(0xffffff14)))
        .hover(|d| d.bg(rgba(0xffffff14)))
        .child(icon(icon_path, 15.0, rgb(DIM)))
        .child(
            div()
                .size(px(8.))
                .flex_shrink_0()
                .rounded_full()
                .when_some(color, |d, color| d.bg(rgb(to_u32(color))))
                .when(color.is_none(), |d| {
                    d.border_1().border_color(rgba(0xffffff4d))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(rgb(if hidden { 0x71717a } else { TEXT }))
                .when(hidden, |d| d.line_through())
                .child(label),
        )
}
