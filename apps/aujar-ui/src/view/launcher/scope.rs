//! The quick buttons next to the search field, the scope they set, and keywords
//! (`kind:app`, `!g`) typed into the field.

use super::chips::{APP_GROUPS, FILE_KINDS, group_icon, scoped_query};
use super::launcher_view::LauncherView;
use super::query::speaks_in_the_bar;
use crate::keyword;
use crate::model::weather_icon;
use crate::theme::rounded_px;
use aujar_ipc::SearchHit;
use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, px, rgb, rgba};

/// Round icon buttons inside the search bar.
const BAR_BUTTON: f32 = 34.0;

/// The round buttons next to the search field (macOS Spotlight's Applications, Files, Actions
/// and Clipboard). Each one types a query the launcher already understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    Applications,
    Files,
    Actions,
    Clipboard,
}

impl Quick {
    pub const ALL: [Quick; 4] = [
        Quick::Applications,
        Quick::Files,
        Quick::Actions,
        Quick::Clipboard,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Applications => "icons/app.svg",
            Self::Files => "icons/folder.svg",
            Self::Actions => "icons/layers.svg",
            Self::Clipboard => "icons/clipboard.svg",
        }
    }

    /// What the search field shows while this button's query is active.
    pub fn title(self) -> &'static str {
        match self {
            Self::Applications => "Applications",
            Self::Files => "Recent Files",
            Self::Actions => "Actions",
            Self::Clipboard => "Clipboard",
        }
    }

    /// What the tooltip says; a button that is on offers to switch itself off.
    pub fn hint(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::Applications, false) => "Applications",
            (Self::Applications, true) => "Back to all results",
            (Self::Files, false) => "Files",
            (Self::Files, true) => "Back to all results",
            (Self::Actions, false) => "Actions",
            (Self::Actions, true) => "Back to all results",
            (Self::Clipboard, false) => "Clipboard history",
            (Self::Clipboard, true) => "Back to all results",
        }
    }

    /// The query this button types.
    pub fn query(self) -> &'static str {
        match self {
            Self::Applications => "kind:app",
            Self::Files => "kind:recent",
            Self::Actions => "kind:action",
            Self::Clipboard => "clip",
        }
    }
}

impl LauncherView {
    /// The quick button whose scope is on, if any.
    fn active_quick(&self) -> Option<Quick> {
        self.scope
    }

    /// What the daemon is asked: the typed text, behind the scope's prefix (`kind:app fire`).
    pub fn search_text(&self) -> String {
        match &self.keyword {
            Some(keyword) => keyword.query(&self.query),
            None => self
                .folder_query()
                .unwrap_or_else(|| scoped_query(self.scope, self.file_kind, &self.query)),
        }
    }

    /// `weather ` typed at the start of the field becomes a token: the word leaves the field
    /// (the cursor stays on the same character) and the bar shows the keyword's icon.
    pub fn detect_keyword(&mut self) {
        if self.keyword.is_some() || self.scope.is_some() || self.settings_mode() {
            return;
        }

        let plugins = &self.settings.plugins;
        let enabled = |plugin: &str| match plugin {
            "weather" => plugins.weather,
            "stocks" => plugins.stocks,
            "nepse" => plugins.nepse,
            "dictionary" => plugins.dictionary,
            "nexdesk" => plugins.nexdesk,
            "clipboard" => plugins.clipboard,
            "windows" => plugins.windows,
            "shell" => plugins.shell,
            "notes" => plugins.notes,
            "vault" => plugins.vault,
            _ => false,
        };
        let shortcuts: Vec<(String, String)> = self
            .settings
            .web
            .shortcuts
            .iter()
            .map(|shortcut| (shortcut.keyword.clone(), shortcut.name.clone()))
            .collect();

        if let Some((keyword, prefix)) =
            keyword::Tokens::new(enabled, &shortcuts).split(&self.query)
        {
            self.query.drain(..prefix);
            self.cursor = self.cursor.saturating_sub(prefix);
            self.anchor = self.anchor.saturating_sub(prefix);
            self.keyword = Some(keyword);
        }
    }

    /// The icon of a keyword token: the weather keyword shows the sky of the weather result
    /// (sun, rain, moon...) once there is one.
    pub fn keyword_icon(&self, keyword: &keyword::Token) -> &'static str {
        // The weather previewed now (a suggestion's place), else the first weather result.
        let shown = self
            .previewed_card()
            .filter(|hit| hit.kind == "weather")
            .or_else(|| self.results.iter().find(|hit| hit.kind == "weather"));

        if keyword.id == "weather"
            && let Some(hit) = shown
        {
            return weather_icon(&hit.id);
        }

        keyword.icon
    }

    /// Backspace in the empty field: the token turns back into its word, as text.
    pub fn drop_keyword(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(keyword) = self.keyword.take() else {
            return false;
        };

        self.query = keyword.word().to_owned();
        self.cursor = self.query.len();
        self.anchor = self.cursor;
        self.edited(cx);
        true
    }

    fn set_scope(&mut self, quick: Quick, cx: &mut Context<Self>) {
        self.scope = Some(quick);
        self.chip = None;
        self.group = None;
        self.file_kind = None;
        self.folder = None;
        self.edited(cx);
    }

    pub fn clear_scope(&mut self, cx: &mut Context<Self>) {
        self.scope = None;
        self.chip = None;
        self.group = None;
        self.file_kind = None;
        self.folder = None;
        self.edited(cx);
    }

    /// A round button was pressed: type its query, or clear it when it is already showing.
    fn quick_action(&mut self, quick: Quick, cx: &mut Context<Self>) {
        if self.scope == Some(quick) {
            self.clear_scope(cx);
            return;
        }

        if quick == Quick::Clipboard && !self.settings.plugins.clipboard {
            self.notice = Some(
                "Clipboard history is off. Turn it on in Settings, under Search plugins."
                    .to_owned(),
            );
            cx.notify();
            return;
        }

        self.set_scope(quick, cx);
    }

    /// The round buttons inside the search bar: the four scopes, then Settings.
    pub fn render_quick_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.palette;
        let settings_on = self.settings_mode();
        let active = self.active_quick().filter(|_| !settings_on);

        let scopes = Quick::ALL.into_iter().map(|quick| {
            let on = active == Some(quick);

            self.bar_button(
                SharedString::from(format!("quick-{quick:?}")),
                quick.icon(),
                quick.hint(on),
                on,
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                if this.settings_mode() {
                    this.leave_settings(cx);
                }

                this.quick_action(quick, cx);
            }))
        });

        let gear = self
            .bar_button(
                SharedString::from("quick-settings"),
                "icons/settings.svg",
                if settings_on {
                    "Back to search (Ctrl+,)"
                } else {
                    "Settings (Ctrl+,)"
                },
                settings_on,
            )
            .on_click(cx.listener(|this, _event, window, cx| this.toggle_settings(window, cx)));

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .child(div().w(px(1.)).h(px(22.)).mr_1().bg(rgba(pal.divider)))
            .children(scopes)
            .child(gear)
    }

    /// One round icon button of the search bar. Presses never start a window drag.
    fn bar_button(
        &self,
        id: SharedString,
        icon: &'static str,
        hint: &'static str,
        on: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let pal = self.palette;

        div()
            .id(id)
            .tooltip(self.hover_tip(hint))
            .flex()
            .items_center()
            .justify_center()
            .size(px(BAR_BUTTON))
            .flex_shrink_0()
            .rounded_full()
            .cursor_pointer()
            .when(on, |this| this.bg(rgb(pal.accent)))
            .when(!on, |this| this.hover(|style| style.bg(rgba(pal.hover))))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation()
            })
            .child(self.glyph(icon, 18., if on { pal.on_accent } else { pal.text_dim }))
    }

    /// The chip you picked, shown inside the search field as a blue token ("PDFs", "Internet")
    /// ahead of the text, like Spotlight's.
    pub fn scope_token(&self) -> Option<AnyElement> {
        let pal = self.palette;

        let (icon, label) = match self.scope? {
            Quick::Files => {
                let kind = self.file_kind?;
                let (label, _, icon) = FILE_KINDS.iter().find(|(_, k, _)| *k == kind)?;

                (*icon, *label)
            }
            Quick::Applications => {
                let group = self.group.as_deref()?;
                let label = *APP_GROUPS.iter().find(|g| **g == group)?;

                (group_icon(label), label)
            }
            _ => return None,
        };

        Some(
            rounded_px(div(), 9.)
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .mr_2()
                .px_2()
                .h(px(30.))
                .bg(rgba(pal.accent_soft))
                .text_color(rgb(pal.accent_fg))
                .text_lg()
                .child(self.glyph(icon, 16., pal.accent_fg))
                .child(label)
                .into_any_element(),
        )
    }

    /// Backspace on an empty field removes the token first (the chip goes back to "All"), then
    /// the scope. `false` when there was no token.
    pub fn remove_token(&mut self, cx: &mut Context<Self>) -> bool {
        // Inside a folder the file-type chip goes first, then each step goes up a folder.
        if self.scope == Some(Quick::Files) && self.file_kind.is_none() && self.folder_up(cx) {
            return true;
        }

        if self.scope == Some(Quick::Files) && self.file_kind.is_some() {
            self.select_file_kind(None, cx);
            return true;
        }

        if self.scope == Some(Quick::Applications) && self.group.is_some() {
            self.select_group(None, cx);
            return true;
        }

        false
    }

    /// The result Enter would open, when the bar should speak for it (grey title after the
    /// text, its icon at the right end).
    pub fn bar_hit(&self) -> Option<&SearchHit> {
        if self.query.trim().is_empty() {
            return None;
        }

        self.results
            .get(self.selected)
            .filter(|hit| speaks_in_the_bar(hit))
    }

    /// The quick button whose scope is on (the bar shows its icon instead of the magnifier).
    pub fn scoped_quick(&self) -> Option<Quick> {
        self.scope
    }
}
