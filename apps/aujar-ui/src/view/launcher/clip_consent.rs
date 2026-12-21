//! "Allow Clipboard History?": asked the first time the clipboard view opens, before anything
//! is recorded. Allow (Enter) saves the answer and shows the (empty) history; Not Now (Esc)
//! leaves the view and asks again next time.

use super::launcher_view::LauncherView;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb, rgba};

/// The card's height while it asks: the icon, title, three lines and the buttons.
pub const CONSENT_H: f32 = 292.;

/// Under the title: what is kept, the risk, and the way back out.
const EXPLANATION: &str = "Aujar keeps what you copy so you can paste it again later. This \
     can include sensitive information like passwords. You can turn it off any time in \
     Settings, under Search plugins.";

impl LauncherView {
    /// Whether the clipboard view is open but the user has not allowed the history yet.
    pub fn asking_clips(&self) -> bool {
        !self.settings.clipboard.allowed() && self.clip_filter().is_some()
    }

    /// Allow: remember the answer, then show the history (empty until something is copied).
    pub fn allow_clips(&mut self, cx: &mut Context<Self>) {
        self.save_settings("the clipboard permission", cx, |settings| {
            settings.clipboard.allowed = Some(true);
        });

        if let Some(filter) = self.clip_filter() {
            self.notice = None;
            self.show_clips(&filter);
            self.selected = 0;
            self.refresh_preview();
        }

        cx.notify();
    }

    /// Not Now: leave the clipboard view without answering (it asks again next time).
    pub fn decline_clips(&mut self, cx: &mut Context<Self>) {
        self.keyword = None;
        self.query.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.clear_scope(cx);
    }

    /// Keys while the question is up: Enter allows, Esc is Not Now. Returns whether the key
    /// was used; anything else (typing) goes on as usual.
    pub fn on_consent_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if !self.asking_clips() {
            return false;
        }

        match key {
            "enter" => self.allow_clips(cx),
            "escape" => self.decline_clips(cx),
            _ => return false,
        }

        true
    }

    /// The question, centered in the card: the clipboard icon on a soft tile, a title, what
    /// it means, then Not Now and Allow.
    pub fn render_clip_consent(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.asking_clips() {
            return None;
        }

        let pal = self.palette;

        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .min_w(px(104.))
                .px_4()
                .py(px(7.))
                .flex()
                .justify_center()
                .rounded_lg()
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label)
        };

        let not_now = button("clip-consent-later", "Not Now")
            .bg(rgba(pal.subtle))
            .text_color(rgb(pal.text))
            .border_1()
            .border_color(rgba(pal.keycap_border))
            .hover(|style| style.bg(rgba(pal.hover)))
            .tooltip(self.hover_tip("Ask me next time (Esc)"))
            .on_click(cx.listener(|this, _event, _window, cx| this.decline_clips(cx)));

        let allow = button("clip-consent-allow", "Allow")
            .bg(rgb(pal.accent))
            .text_color(rgb(pal.on_accent))
            .hover(|style| style.opacity(0.88))
            .tooltip(self.hover_tip("Start keeping what you copy (Enter)"))
            .on_click(cx.listener(|this, _event, _window, cx| this.allow_clips(cx)));

        Some(
            div()
                .w_full()
                .px_8()
                .pt(px(26.))
                .pb(px(22.))
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .size(px(56.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(16.))
                        .bg(rgba(pal.accent_soft))
                        .child(self.glyph("icons/clipboard.svg", 28., pal.accent_fg)),
                )
                .child(
                    div()
                        .mt_1()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(pal.text))
                        .child("Allow Clipboard History?"),
                )
                .child(
                    div()
                        .max_w(px(460.))
                        .text_sm()
                        .text_center()
                        .line_height(px(20.))
                        .text_color(rgb(pal.text_dim))
                        .child(EXPLANATION),
                )
                .child(
                    div()
                        .mt_2()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(not_now)
                        .child(allow),
                )
                .into_any_element(),
        )
    }
}
