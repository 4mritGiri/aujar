//! History: recent and frequent launches, and the clipboard history.

use super::SettingsView;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

impl SettingsView {
    pub(super) fn history_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let clear_history = self.confirm_button(
            "clear-history",
            "Clear",
            "Forget recent and frequent?",
            cx,
            |this, _cx| {
                this.status = Some(match aujar_config::History::default().save() {
                    Ok(()) => "History cleared".to_owned(),
                    Err(error) => format!("Could not clear: {error:#}"),
                });
            },
        );

        vec![
            self.section(
                "Launcher",
                vec![
                    toggle_row!(
                        self,
                        cx,
                        "hist-recents",
                        "Recent & frequent",
                        "Show what you use most when the search box is empty",
                        appearance.show_recents
                    ),
                    self.row(
                        "Launch history",
                        "Recent and frequent items (stored in ~/.local/state/aujar)",
                        clear_history,
                    ),
                ],
            ),
            self.section(
                "Clipboard",
                vec![
                    toggle_row!(
                        self,
                        cx,
                        "hist-clip",
                        "Clipboard history",
                        "clip in the launcher, or the shortcut below. On GNOME it needs the Aujar Shell extension (aujar gnome-extension install)",
                        plugins.clipboard
                    ),
                    self.global_key_row(
                        super::global_keys::HotkeyId::Clipboard,
                        "Clipboard shortcut",
                        &super::shortcut_keys::hint("clipboard show"),
                        cx,
                    ),
                    {
                        let on = self.settings.clipboard.allowed();
                        let control = self.switch("hist-clip-allowed", on).on_click(cx.listener(
                            |this, _event, _window, cx| {
                                this.mutate(cx, |settings| {
                                    settings.clipboard.allowed = Some(!settings.clipboard.allowed());
                                });
                            },
                        ));

                        self.row(
                            "Record what you copy",
                            "Your answer to \"Allow Clipboard History?\". Off: nothing new is kept; what is already there stays until you clear it",
                            control,
                        )
                    },
                    toggle_row!(
                        self,
                        cx,
                        "hist-clip-remember",
                        "Remember after logout",
                        "Kept in ~/.local/state/aujar/clipboard, readable by you alone. Off: memory only, and the saved history is deleted. Takes effect when Aujar's UI restarts",
                        clipboard.remember
                    ),
                    stepper_row!(
                        self,
                        cx,
                        "hist-clip-entries",
                        "Entries kept",
                        "Pinned entries stay on top of these",
                        50,
                        "",
                        clipboard.max_entries
                    ),
                    stepper_row!(
                        self,
                        cx,
                        "hist-clip-days",
                        "Forget after",
                        "Days an entry is kept (0: until the list is full). Pinned entries stay",
                        7,
                        " days",
                        clipboard.keep_days
                    ),
                ],
            ),
        ]
    }
}
