//! Settings mode of the launcher: Ctrl+, (or `aujar settings`, the gear button, "..." →
//! Settings) swaps the results for the settings panel without opening another window.
//!
//! While settings are shown:
//! - the search field filters settings pages (the best match opens as you type);
//! - the chips under the field are the settings groups (All, Workspace, Utilities, ...);
//! - Up/Down move between pages, Alt+Left/Right between groups;
//! - Esc unwinds one layer (detail view, filter, group) and then returns to search;
//! - Backspace in an empty field closes a detail view, then returns to search;
//! - changes restyle the launcher live (theme, accent, opacity, corners, width, blur).
//!
//! The rules live in `aujar-settings-model`; the panel is [`SettingsView`]. This module only
//! connects them to the launcher: key routing, the chips, the footer and the window size.

use crate::settings_view::{SettingsChanged, SettingsView};
use crate::{
    app::background_for,
    view::{LauncherView, MAX_QUERY_CHARS},
};
use aujar_settings_model::{
    BackAction, EscapeAction, Group, ModelError, NavigatorConfig, PageId, PanelLayout,
};
use gpui::{
    AnyElement, App, Context, Entity, KeyDownEvent, MouseButton, SharedString, Window, div,
    prelude::*, px, rgb, rgba,
};

/// Geometry of the settings panel. The launcher is the composition root, so the numbers live
/// here and are validated once by [`PanelLayout::new`]. The panel follows the launcher's size
/// (drag an edge, or the Width and Height sliders) but never gets smaller than this. The
/// minimum width is the default launcher width, so the usual setup never needs a resize (a
/// compositor may not honour one).
pub(crate) const PANEL_MIN_W: f32 = 720.0;
pub(crate) const PANEL_MIN_H: f32 = 440.0;
const PANEL_SIDEBAR_W: f32 = 230.0;

/// Chords that keep editing the search text in settings mode. Every other Ctrl chord acts on
/// search results, which settings mode does not show, so it is swallowed.
const TEXT_CHORDS: [&str; 9] = ["a", "c", "x", "v", "z", "y", "u", "w", "e"];

fn panel_config() -> Result<(PanelLayout, NavigatorConfig), ModelError> {
    Ok((
        PanelLayout::new(PANEL_MIN_W, PANEL_MIN_H, PANEL_SIDEBAR_W)?,
        NavigatorConfig::new(MAX_QUERY_CHARS)?,
    ))
}

impl LauncherView {
    /// Settings are shown in place of the results.
    pub(crate) fn settings_mode(&self) -> bool {
        self.settings_panel.is_some()
    }

    /// Show settings, on `page` when given. Already showing: just go to that page.
    pub(crate) fn enter_settings(
        &mut self,
        page: Option<PageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = &self.settings_panel {
            if let Some(page) = page {
                panel.update(cx, |panel, cx| panel.open_page(page, cx));
            }

            return;
        }

        let (layout, nav) = match panel_config() {
            Ok(config) => config,
            Err(error) => {
                tracing::error!(%error, "settings panel misconfigured");
                self.status = Some(format!("Settings are unavailable: {error}"));
                cx.notify();
                return;
            }
        };

        let start = page.unwrap_or(PageId::Appearance);
        let panel = cx.new(|cx| SettingsView::new(start, layout, nav, cx));

        self.settings_events = Some(cx.subscribe_in(&panel, window, Self::on_settings_changed));
        self.settings_panel = Some(panel);

        // Leave the search state behind: no scope, menus, tips or messages.
        self.scope = None;
        self.chip = None;
        self.group = None;
        self.file_kind = None;
        self.menu = None;
        self.notice = None;
        self.status = None;
        self.confirming = None;
        // Hidden results must not answer keys (grid arrows) while settings are shown.
        self.results.clear();
        self.sections.clear();
        self.all_hits.clear();
        self.all_sections.clear();
        self.preview = None;
        self.selected = 0;
        self.set_query("", cx);
    }

    /// Back to search results, with an empty field.
    pub(crate) fn leave_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_events = None;
        self.settings_panel = None;
        self.set_query("", cx);
    }

    /// Ctrl+, and the gear button.
    pub(crate) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_mode() {
            self.leave_settings(cx);
        } else {
            self.enter_settings(None, window, cx);
        }
    }

    /// The search text changed while settings are shown. Returns `false` in search mode, so
    /// the caller searches as usual.
    pub(crate) fn filter_settings(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.settings_panel.clone() else {
            return false;
        };
        let query = self.query.clone();

        if let Err(error) = panel.update(cx, |panel, cx| panel.set_filter(&query, cx)) {
            tracing::debug!(%error, "settings filter refused");
        }

        true
    }

    /// The width the launcher window should have right now.
    pub(crate) fn content_width(&self, cx: &App) -> f32 {
        let configured = self.settings.appearance.width;

        match &self.settings_panel {
            Some(panel) => panel.read(cx).layout().panel_width(configured),
            None => configured as f32,
        }
    }

    /// The card height in settings mode, `None` in search mode.
    pub(crate) fn settings_card_height(&self, cx: &App) -> Option<f32> {
        let configured = self.settings.appearance.height;

        self.settings_panel
            .as_ref()
            .map(|panel| panel.read(cx).layout().panel_height(configured))
    }

    /// Route a key in settings mode. Returns `true` when the key was used here; otherwise it
    /// goes on to the search field's text editing (which then filters the pages).
    pub(crate) fn settings_key_down(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self.settings_panel.clone() else {
            return false;
        };

        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        let key = keystroke.key.as_str();

        // An inline editor (a shortcut, a backup field...) takes every key.
        if panel.read(cx).capturing_keys() {
            panel.update(cx, |panel, cx| panel.key_down(event, cx));
            return true;
        }

        if modifiers.control {
            if key == "," {
                self.leave_settings(cx);
                return true;
            }

            return !TEXT_CHORDS.contains(&key);
        }

        if modifiers.alt {
            match key {
                "left" => panel.update(cx, |panel, cx| panel.cycle_group(false, cx)),
                "right" => panel.update(cx, |panel, cx| panel.cycle_group(true, cx)),
                _ => {}
            }

            return true;
        }

        match key {
            "escape" => {
                match panel.update(cx, |panel, cx| panel.escape(cx)) {
                    EscapeAction::Leave => self.leave_settings(cx),
                    EscapeAction::ClearQuery => self.set_query("", cx),
                    EscapeAction::CloseDetail | EscapeAction::ResetGroup => {}
                }

                true
            }
            "backspace" if self.query.is_empty() => {
                if panel.update(cx, |panel, cx| panel.back(cx)) == BackAction::Leave {
                    self.leave_settings(cx);
                }

                true
            }
            "up" => {
                panel.update(cx, |panel, cx| panel.step(-1, cx));
                true
            }
            "down" => {
                panel.update(cx, |panel, cx| panel.step(1, cx));
                true
            }
            "tab" => {
                let delta = if modifiers.shift { -1 } else { 1 };

                panel.update(cx, |panel, cx| panel.step(delta, cx));
                true
            }
            // Results-only keys: nothing to open, scroll or show here.
            "enter" | "pageup" | "pagedown" | "f1" | "menu" => true,
            _ => false,
        }
    }

    /// The panel changed a setting: restyle the launcher at once.
    fn on_settings_changed(
        &mut self,
        _panel: &Entity<SettingsView>,
        event: &SettingsChanged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SettingsChanged(settings) = event;

        if settings.appearance.blur != self.settings.appearance.blur {
            window.set_background_appearance(background_for(settings));
        }

        // Where the launcher was dragged to is the launcher's own business (saved on close).
        let origin = self.settings.appearance.launcher_origin;

        self.settings = settings.clone();
        self.settings.appearance.launcher_origin = origin;
        self.palette = crate::theme::Palette::from_settings(&self.settings);
        cx.notify();
    }

    /// The settings card: group chips, the panel and the footer.
    pub(crate) fn render_settings_card(
        &self,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.settings_panel.clone()?;
        let pal = self.palette;

        Some(
            crate::theme::rounded_px(div(), pal.radius)
                .flex()
                .flex_col()
                .w_full()
                .h(px(height))
                .bg(rgba(pal.card))
                .border_1()
                .border_color(rgba(pal.border))
                .overflow_hidden()
                .text_color(rgb(pal.text))
                // A click in the panel (a switch, a slider) keeps typing in the search field.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event, window, cx| {
                        let focus = this.focus_handle.clone();

                        window.focus(&focus, cx);
                    }),
                )
                .child(self.render_settings_chips(&panel, cx))
                .child(div().flex_1().min_h(px(0.)).child(panel.clone()))
                .when(self.settings.appearance.show_footer, |this| {
                    this.child(self.render_settings_footer(&panel, cx))
                })
                .into_any_element(),
        )
    }

    /// All / Workspace / Utilities / Network / Data, and a hint on the right.
    fn render_settings_chips(
        &self,
        panel: &Entity<SettingsView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = self.palette;
        let active = panel.read(cx).group();
        let entries = std::iter::once((None, "All")).chain(
            Group::ALL
                .into_iter()
                .map(|group| (Some(group), group.label())),
        );

        let chips: Vec<AnyElement> = entries
            .map(|(group, label)| {
                let on = active == group;
                let panel = panel.clone();

                div()
                    .id(SharedString::from(format!("settings-chip-{label}")))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_sm()
                    .cursor_pointer()
                    .when(on, |this| {
                        this.bg(rgb(pal.accent)).text_color(rgb(pal.on_accent))
                    })
                    .when(!on, |this| {
                        this.bg(rgba(pal.pill))
                            .text_color(rgb(pal.text_dim))
                            .hover(|style| style.bg(rgba(pal.hover)))
                    })
                    .child(label)
                    .on_click(move |_event, _window, cx| {
                        panel.update(cx, |panel, cx| panel.set_group(group, cx));
                    })
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .px_4()
            .pt_3()
            .pb_2()
            .border_b_1()
            .border_color(rgba(pal.divider))
            .children(chips)
            .child(div().flex_1())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(pal.text_faint))
                    .child("Type to find a setting"),
            )
            .into_any_element()
    }

    /// Settings keys on the left, the save state on the right.
    fn render_settings_footer(
        &self,
        panel: &Entity<SettingsView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = self.palette;
        let status = panel.read(cx).status().map(str::to_owned);
        let failed = status
            .as_deref()
            .is_some_and(|status| status.starts_with("Could not"));
        let hints: [(&str, &str); 5] = [
            ("\u{2191}\u{2193}", "Pages"),
            ("Alt+\u{2190}\u{2192}", "Group"),
            ("Backspace", "Back"),
            ("Esc", "Reset"),
            ("Ctrl+,", "Search"),
        ];

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_x_4()
            .flex_shrink_0()
            .px_5()
            .py_2()
            .border_t_1()
            .border_color(rgba(pal.divider))
            .when(self.settings.appearance.launcher_movable, |this| {
                this.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_this, _event, window, _cx| {
                        crate::view::begin_window_move(window)
                    }),
                )
            })
            .children(hints.into_iter().map(|(keys, label)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(self.keycap(keys))
                    .child(div().text_xs().text_color(rgb(pal.text_faint)).child(label))
            }))
            .child(div().flex_1())
            .child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_xs()
                    .text_color(rgb(if failed { pal.danger } else { pal.accent_fg }))
                    .child(status.unwrap_or_else(|| "Ready".to_owned())),
            )
            .into_any_element()
    }
}
