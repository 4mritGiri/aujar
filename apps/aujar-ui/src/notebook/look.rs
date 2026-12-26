//! How the window looks (docs/design/notes-vault.html): its colors in both themes, and the
//! buttons and boxes every part uses.

use super::Notebook;
use crate::{
    text_area::{RichInk, TextAreaStyle},
    theme::{Palette, rounded_px, tooltip, ui_font},
};
use aujar_config::{Settings, Theme};
use aujar_vault::notes::Color;
use gpui::{
    AnimationPhase, AnyElement, App, BoxShadow, Div, FontWeight, MouseButton, SharedString,
    SpringAnimation, SpringConfig, Stateful, div, point, prelude::*, px, rgb, rgba, svg,
};

/// Plain colors are `0xRRGGBB`; those that let the surface below through are `0xRRGGBBAA`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Look {
    pub dark: bool,
    pub canvas: u32,
    pub pane: u32,
    /// The sidebar, `0xRRGGBBAA`: see-through where the desktop blurs behind the window.
    pub side: u32,
    pub raise: u32,
    pub ink: u32,
    pub ink2: u32,
    pub ink3: u32,
    /// `0xRRGGBBAA`.
    pub line: u32,
    pub line2: u32,
    pub fill: u32,
    pub fill2: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_ink: u32,
    /// `0xRRGGBBAA`.
    pub selected: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub radius: f32,
}

impl Look {
    pub fn new(settings: &Settings, theme: Theme) -> Self {
        let mut settings = settings.clone();

        settings.appearance.theme = theme;

        let pal = Palette::from_settings(&settings);
        let side_alpha = if settings.appearance.blur { 0xb0 } else { 0xff };

        match theme {
            Theme::Dark => Self {
                dark: true,
                canvas: 0x0b0d11,
                pane: 0x101319,
                side: 0x12151c00 | side_alpha,
                raise: 0x181c25,
                ink: 0xf4f6fb,
                ink2: 0x9ba3b4,
                ink3: 0x747c8f,
                line: 0xffffff11,
                line2: 0xffffff1f,
                fill: 0xffffff0b,
                fill2: 0xffffff14,
                accent: pal.accent,
                on_accent: pal.on_accent,
                accent_ink: pal.accent_fg,
                selected: (pal.accent << 8) | 0x28,
                good: 0x3fbf63,
                warn: 0xf0b755,
                bad: 0xff8a80,
                radius: pal.radius,
            },
            Theme::Light => Self {
                dark: false,
                canvas: 0xffffff,
                pane: 0xf6f7fa,
                side: 0xf0f2f700 | side_alpha,
                raise: 0xffffff,
                ink: 0x0f1115,
                ink2: 0x555963,
                ink3: 0x767b87,
                line: 0x0f111512,
                line2: 0x0f111521,
                fill: 0x0f111509,
                fill2: 0x0f111511,
                accent: pal.accent,
                on_accent: pal.on_accent,
                accent_ink: pal.accent_fg,
                selected: (pal.accent << 8) | 0x18,
                good: 0x15803d,
                warn: 0xb45309,
                bad: 0xdc2626,
                radius: pal.radius,
            },
        }
    }

    pub fn text_style(self, size: f32, weight: FontWeight, cx: &App) -> TextAreaStyle {
        TextAreaStyle {
            font_family: ui_font(cx).unwrap_or_else(|| "Cantarell".into()),
            font_weight: weight,
            font_size: px(size),
            line_height: px((size * if size > 20. { 1.25 } else { 1.65 }).round()),
            text: rgb(self.ink).into(),
            placeholder: rgb(self.ink3).into(),
            selection: rgba((self.accent << 8) | 0x55).into(),
            caret: rgb(self.accent).into(),
            highlight: rgba(0xffd60a55).into(),
            highlight_current: rgba(0xff9f0aaa).into(),
        }
    }

    pub fn rich_ink(self) -> RichInk {
        RichInk {
            link: rgb(self.accent_ink).into(),
            link_bg: rgba(self.selected).into(),
            code_bg: rgba(self.fill2).into(),
            code: if self.dark {
                [0xc792ea, 0xa5d6a7, 0x747c8f, 0xf5b56b]
            } else {
                [0x8b32b8, 0x1a7f37, 0x767b87, 0xb45309]
            }
            .map(|color| rgb(color).into()),
            tip: self.tip_colors(),
        }
    }

    /// A bubble with `text`, light in a dark window and dark in a light one.
    pub fn tip(
        self,
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut gpui::Window, &mut App) -> gpui::AnyView + 'static {
        let [back, ink, rim] = self.tip_colors();

        tooltip(text, back, ink, rim)
    }

    fn tip_colors(self) -> [u32; 3] {
        if self.dark {
            [0xdcdfe6ff, 0x1a1d24, 0xffffff30]
        } else {
            [0x23262eff, 0xf4f6fb, 0x00000024]
        }
    }

    /// A note's color laid over a surface.
    pub fn tint(self, color: Color) -> Option<gpui::Rgba> {
        color
            .rgb()
            .map(|color| rgba((color << 8) | if self.dark { 0x2b } else { 0x26 }))
    }

    /// The shadow under menus, dialogs and the stash.
    pub fn shadow(self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: rgba(if self.dark { 0x000000cc } else { 0x0f172a38 }).into(),
            offset: point(px(0.), px(18.)),
            blur_radius: px(44.),
            spread_radius: px(-12.),
            inset: false,
        }]
    }
}

/// Round only some corners: top left, top right, bottom right, bottom left. GPUI does not clip
/// a pane to the rounded window around it.
pub(super) fn corners<E: gpui::Styled>(mut element: E, radii: [f32; 4]) -> E {
    let [top_left, top_right, bottom_right, bottom_left] =
        radii.map(|radius| Some(gpui::AbsoluteLength::Pixels(px(radius))));
    let set = &mut element.style().corner_radii;

    set.top_left = top_left;
    set.top_right = top_right;
    set.bottom_right = bottom_right;
    set.bottom_left = bottom_left;
    element
}

/// How something slides or lifts to where it is, or back: quick, and hardly past the end.
pub(super) fn spring(on: bool) -> SpringAnimation<AnimationPhase> {
    SpringAnimation::new(SpringConfig::new(420., 36., 1.)).to(AnimationPhase::from(on))
}

impl Notebook {
    pub(super) fn icon(
        &self,
        path: &'static str,
        size: f32,
        color: u32,
    ) -> impl IntoElement + use<> {
        svg()
            .path(path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(rgb(color))
    }

    /// A clickable box: it does not start moving the window.
    pub(super) fn press(&self, id: impl Into<SharedString>) -> Stateful<Div> {
        rounded_px(div(), 7.)
            .id(id.into())
            .flex()
            .items_center()
            .flex_shrink_0()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    /// An icon-only button with a tooltip.
    pub(super) fn icon_button(
        &self,
        id: impl Into<SharedString>,
        icon: &'static str,
        tip: impl Into<SharedString>,
        on: bool,
    ) -> Stateful<Div> {
        let look = self.look;

        self.press(id)
            .justify_center()
            .size(px(28.))
            .hover(move |style| style.bg(rgba(look.fill2)))
            .when(on, |this| this.bg(rgba(look.selected)))
            // A tip would lie on the first row of an open menu.
            .when(self.pop.is_none(), |this| this.tooltip(look.tip(tip)))
            .child(self.icon(icon, 15., if on { look.accent_ink } else { look.ink2 }))
    }

    /// The red button of a dialog that asks before something goes.
    pub(super) fn delete_button(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
    ) -> Stateful<Div> {
        let bad = self.look.bad;

        self.press(id)
            .justify_center()
            .h(px(32.))
            .px_4()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .bg(rgba((bad << 8) | 0x2b))
            .text_color(rgb(bad))
            .hover(move |style| style.bg(rgba((bad << 8) | 0x48)))
            .child(label.into())
    }

    /// A text button; `main` is the one that does what the page is for.
    pub(super) fn button(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        main: bool,
    ) -> Stateful<Div> {
        let look = self.look;

        self.press(id)
            .h(px(28.))
            .px_3()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .child(label.into())
            .map(|this| {
                if main {
                    this.bg(rgb(look.accent))
                        .text_color(rgb(look.on_accent))
                        .hover(|style| style.opacity(0.9))
                } else {
                    this.border_1()
                        .border_color(rgba(look.line2))
                        .hover(move |style| style.bg(rgba(look.fill2)))
                }
            })
    }

    pub(super) fn danger_button(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
    ) -> Stateful<Div> {
        let bad = self.look.bad;

        self.press(id)
            .h(px(28.))
            .px_3()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .border_1()
            .border_color(rgba((bad << 8) | 0x66))
            .text_color(rgb(bad))
            .hover(move |style| style.bg(rgba((bad << 8) | 0x2e)))
            .child(label.into())
    }

    /// A small choice in a toolbar.
    pub(super) fn chip(
        &self,
        id: impl Into<SharedString>,
        on: bool,
        content: impl IntoElement,
    ) -> Stateful<Div> {
        let look = self.look;

        self.press(id)
            .justify_center()
            .min_w(px(27.))
            .h(px(26.))
            .px(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if on { look.accent_ink } else { look.ink2 }))
            .when(on, |this| this.bg(rgba(look.selected)))
            .hover(move |style| style.bg(rgba(look.fill2)))
            .child(content)
    }

    /// A bordered box around a text field.
    pub(super) fn boxed(&self, field: impl IntoElement) -> Div {
        rounded_px(div(), 7.)
            .flex_1()
            .min_w_0()
            .px(px(9.))
            .py(px(3.))
            .border_1()
            .border_color(rgba(self.look.line2))
            .bg(rgba(self.look.fill))
            .overflow_hidden()
            .child(field)
    }

    pub(super) fn dim(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(12.))
            .text_color(rgb(self.look.ink2))
            .child(text.into())
    }

    pub(super) fn separator(&self) -> Div {
        div()
            .w(px(1.))
            .h(px(16.))
            .mx(px(3.))
            .flex_shrink_0()
            .bg(rgba(self.look.line2))
    }

    /// The surface of menus, dialogs and drawers.
    pub(super) fn raised(&self, radius: f32) -> Div {
        rounded_px(div(), radius)
            .bg(rgb(self.look.raise))
            .border_1()
            .border_color(rgba(self.look.line2))
            .shadow(self.look.shadow())
    }

    /// A round button with a rim, on something with colors of its own.
    pub(super) fn ringed(
        &self,
        id: impl Into<SharedString>,
        icon: &'static str,
        tip: &'static str,
        on: bool,
    ) -> Stateful<Div> {
        self.icon_button(id, icon, tip, on)
            .rounded_full()
            .bg(rgb(self.look.raise))
            .border_1()
            .border_color(rgba(self.look.line2))
    }

    /// What an empty pane says, with an optional button.
    pub(super) fn empty(
        &self,
        icon: &'static str,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        button: Option<AnyElement>,
    ) -> AnyElement {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .child(self.icon(icon, 34., self.look.ink3))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.into()),
            )
            .child(self.dim(about).max_w(px(290.)).text_center())
            .children(button.map(|button| div().pt_2().child(button)))
            .into_any_element()
    }
}
