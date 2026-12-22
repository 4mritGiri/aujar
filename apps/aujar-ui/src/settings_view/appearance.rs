//! Appearance: color scheme and accent, the surface (opacity, corners, width as live sliders,
//! blur), and what the launcher shows and where it opens.

use super::SettingsView;
use super::slider::SliderId;
use aujar_config::{Accent, IconStyle, LauncherPosition, PreviewSide, Theme};
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

impl SettingsView {
    pub(super) fn appearance_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pal = self.palette;

        let theme_control = self.choices(vec![
            self.pill(
                "theme-dark".into(),
                "Dark",
                self.settings.appearance.theme == Theme::Dark,
            )
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.mutate(cx, |settings| {
                    settings.appearance.theme = aujar_config::Theme::Dark
                })
            })),
            self.pill(
                "theme-light".into(),
                "Light",
                self.settings.appearance.theme == Theme::Light,
            )
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.mutate(cx, |settings| {
                    settings.appearance.theme = aujar_config::Theme::Light
                })
            })),
        ]);

        let accent_control = div()
            .flex()
            .flex_row()
            .gap_2()
            .children(Accent::ALL.map(|accent| {
                let selected = self.settings.appearance.accent == accent;

                div()
                    .id(SharedString::from(format!("accent-{accent:?}")))
                    .size(px(24.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgb(accent.rgb()))
                    .border_2()
                    .border_color(if selected {
                        rgb(pal.text)
                    } else {
                        rgb(accent.rgb())
                    })
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.mutate(cx, |settings| settings.appearance.accent = accent)
                    }))
            }));

        let positions = self.choices(
            LauncherPosition::ALL
                .into_iter()
                .map(|position| {
                    self.pill(
                        SharedString::from(format!("launcher-pos-{}", position.name())),
                        position.name(),
                        self.settings.appearance.launcher_position == position,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.mutate(cx, |settings| {
                            settings.appearance.launcher_position = position
                        })
                    }))
                })
                .collect(),
        );

        let icon_styles = self.choices(
            IconStyle::ALL
                .into_iter()
                .map(|style| {
                    self.pill(
                        SharedString::from(format!("icon-style-{}", style.name())),
                        style.name(),
                        self.settings.appearance.icons == style,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.mutate(cx, |settings| settings.appearance.icons = style)
                    }))
                })
                .collect(),
        );

        let preview_sides = self.choices(
            PreviewSide::ALL
                .into_iter()
                .map(|side| {
                    self.pill(
                        SharedString::from(format!("preview-side-{}", side.name())),
                        side.name(),
                        self.settings.appearance.preview_side == side,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.mutate(cx, |settings| settings.appearance.preview_side = side)
                    }))
                })
                .collect(),
        );

        // Scheme and accent side by side as equal-height tiles (they wrap when narrow).
        let tiles = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_3()
            .flex_shrink_0()
            .child(self.tile(self.row("Color Scheme", "", theme_control)))
            .child(self.tile(self.row("Accent", "", accent_control)))
            .into_any_element();

        vec![
            tiles,
            self.slider_card(
                &[
                    SliderId::Opacity,
                    SliderId::CornerRadius,
                    SliderId::Width,
                    SliderId::Height,
                    SliderId::PreviewWidth,
                ],
                cx,
            ),
            self.card(vec![toggle_row!(
                self,
                cx,
                "win-blur",
                "Glass Blur",
                "Blur the desktop behind the launcher. Needs a compositor that supports it (KDE, Hyprland); GNOME ignores it",
                appearance.blur
            )]),
            self.section(
                "Launcher",
                vec![
                    toggle_row!(
                        self,
                        cx,
                        "movable",
                        "Move by dragging",
                        "Drag the search bar or the shortcut bar to move the launcher",
                        appearance.launcher_movable
                    ),
                    self.row(
                        "Opens at",
                        "Where the launcher appears. Wayland lets the compositor place new windows, so this works on X11; dragging works everywhere",
                        positions,
                    ),
                    stepper_row!(
                        self,
                        cx,
                        "max",
                        "Results per section",
                        "Applications shown (other sections show fewer)",
                        1,
                        "",
                        appearance.max_results
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "icons",
                        "Icons",
                        "Show icons and file pictures next to results",
                        appearance.show_icons
                    ),
                    self.row(
                        "Icon style",
                        if cfg!(target_os = "linux") {
                            "System: your desktop's icon theme for folders, file types, servers and tools, Aujar's where it has none. Aujar: Aujar's own icons"
                        } else {
                            "System: the desktop's icons where Aujar can read them, Aujar's own otherwise. Aujar: Aujar's own icons"
                        },
                        icon_styles,
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "animations",
                        "Animations",
                        "Fade the launcher in when it opens and out when it closes",
                        appearance.animations
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "weather-fx",
                        "Weather effects",
                        "Rain splashes, snow and lightning across the launcher while a weather result is shown (with animations on)",
                        appearance.weather_effects
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "footer",
                        "Keyboard hints",
                        "Show the shortcut bar at the bottom",
                        appearance.show_footer
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "preview",
                        "Preview pane",
                        "Spotlight-style preview of the selected file, folder or result. Drag the line beside it to resize it",
                        appearance.show_preview
                    ),
                    self.row(
                        "Preview side",
                        "Which side of the results the preview pane is on (also the \u{21c4} button on the pane)",
                        preview_sides,
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "recents",
                        "Recent & frequent",
                        "Show what you use most when the search box is empty",
                        appearance.show_recents
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "traffic",
                        "Window buttons",
                        "Red / yellow / green close, minimize and zoom in the color editor",
                        appearance.traffic_lights
                    ),
                    toggle_row!(
                        self,
                        cx,
                        "blur",
                        "Close when clicking away",
                        "Hide the launcher when it loses focus",
                        appearance.close_on_blur
                    ),
                ],
            ),
        ]
    }
}
