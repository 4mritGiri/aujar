//! Quick settings in the preview pane: change a setting right on the result it affects
//! (°C / °F on a weather result) instead of going to the settings panel.
//!
//! A change is saved at once. When the daemon builds its providers from the setting, the
//! results are fetched again once it has noticed the new file, so the result updates in place.
//! "All settings" opens the settings page that has the rest. Which settings a result offers
//! is decided by `aujar_settings_model::QuickSetting`.

use crate::view::LauncherView;
use aujar_settings_model::QuickSetting;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, Rgba, SharedString, div, prelude::*, px, rgb,
    rgba,
};
use std::time::Duration;

/// How long to wait before searching again after a provider setting changed. The daemon looks
/// at the settings file at most once a second, so this leaves it time to rebuild.
const PROVIDER_RELOAD: Duration = Duration::from_millis(1300);

/// Colours of the quick settings card: the launcher's own, or white glass on the weather sky.
#[derive(Clone, Copy)]
struct QuickStyle {
    card: Rgba,
    border: Rgba,
    label: Rgba,
    faint: Rgba,
    link: Rgba,
    track: Rgba,
    pill: Rgba,
    pill_text: Rgba,
    idle_text: Rgba,
    hover_text: Rgba,
}

impl QuickStyle {
    fn from_palette(pal: &crate::theme::Palette) -> Self {
        Self {
            card: rgba(pal.subtle),
            border: rgba(pal.border),
            label: rgb(pal.text_dim),
            faint: rgb(pal.text_faint),
            link: rgb(pal.accent_fg),
            track: rgba(pal.hover),
            pill: rgb(pal.accent),
            pill_text: rgb(pal.on_accent),
            idle_text: rgb(pal.text_dim),
            hover_text: rgb(pal.text),
        }
    }

    /// Frosted white on a coloured backdrop, like the weather sky.
    fn on_scene() -> Self {
        Self {
            card: rgba(0xffffff1c),
            border: rgba(0xffffff30),
            label: rgba(0xffffffd8),
            faint: rgba(0xffffff99),
            link: rgba(0xffffffee),
            track: rgba(0x00000030),
            pill: rgba(0xffffffeb),
            pill_text: rgb(0x1d2733),
            idle_text: rgba(0xffffffcc),
            hover_text: rgba(0xffffffff),
        }
    }
}

impl LauncherView {
    /// The quick settings card for a result of `kind`, or `None` when it has none. `on_scene`
    /// draws it as frosted glass for a coloured backdrop (the weather sky).
    pub(crate) fn render_quick_settings(
        &self,
        kind: &str,
        on_scene: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let settings = QuickSetting::for_kind(kind);
        let page = settings.first()?.page();
        let style = if on_scene {
            QuickStyle::on_scene()
        } else {
            QuickStyle::from_palette(&self.palette)
        };

        // Collected now: the rows and the footer both need `cx`.
        let rows: Vec<AnyElement> = settings
            .iter()
            .map(|setting| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .text_color(style.label)
                            .child(setting.label()),
                    )
                    .child(self.quick_choices(*setting, style, cx))
                    .into_any_element()
            })
            .collect();

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .text_color(style.faint)
                    .child(if self.quick_refreshing {
                        "Updating\u{2026}"
                    } else {
                        ""
                    }),
            )
            .child(
                div()
                    .id("quick-all-settings")
                    .text_xs()
                    .text_color(style.link)
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .child("All settings \u{203a}")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event, window, cx| {
                            cx.stop_propagation();
                            this.enter_settings(Some(page), window, cx);
                        }),
                    ),
            );

        Some(
            crate::theme::rounded_px(div(), 10.)
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .bg(style.card)
                .border_1()
                .border_color(style.border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(style.faint)
                        .child("QUICK SETTINGS"),
                )
                .children(rows)
                .child(footer)
                .into_any_element(),
        )
    }

    /// A segmented control: one pill per choice, the selected one filled with the accent.
    fn quick_choices(
        &self,
        setting: QuickSetting,
        style: QuickStyle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = setting.selected(&self.settings);

        div()
            .flex()
            .flex_row()
            .p(px(2.))
            .gap(px(2.))
            .rounded_full()
            .bg(style.track)
            .children(setting.choices().iter().enumerate().map(|(index, label)| {
                let active = index == selected;
                let hint = setting.hints().get(index).copied().unwrap_or_default();

                div()
                    .id(SharedString::from(format!("quick-{setting:?}-{index}")))
                    .px_3()
                    .py(px(3.))
                    .rounded_full()
                    .text_sm()
                    .cursor_pointer()
                    .tooltip(self.hover_tip(hint))
                    .when(active, |this| {
                        this.bg(style.pill).text_color(style.pill_text)
                    })
                    .when(!active, |this| {
                        this.text_color(style.idle_text)
                            .hover(move |hover| hover.text_color(style.hover_text))
                    })
                    .child(*label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event, _window, cx| {
                            cx.stop_propagation();
                            this.apply_quick(setting, index, cx);
                        }),
                    )
            }))
            .into_any_element()
    }

    /// Save `choice` for `setting`, then refresh the results if they depend on it.
    fn apply_quick(&mut self, setting: QuickSetting, choice: usize, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();

        match setting.apply(&mut next, choice) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                tracing::warn!(%error, "quick setting refused");
                return;
            }
        }

        self.save_settings(setting.label(), cx, move |settings| {
            if let Err(error) = setting.apply(settings, choice) {
                tracing::warn!(%error, "quick setting refused");
            }
        });

        if setting.refreshes_results() {
            // Previewed suggestions were fetched with the old setting.
            self.lookahead.clear();
            self.refresh_after_reload(cx);
        }
    }

    /// Search again once the daemon has rebuilt its providers from the new settings.
    fn refresh_after_reload(&mut self, cx: &mut Context<Self>) {
        self.quick_refreshing = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PROVIDER_RELOAD).await;

            let _ = this.update(cx, |this, cx| {
                this.quick_refreshing = false;
                this.request_search();
                cx.notify();
            });
        })
        .detach();
    }
}
