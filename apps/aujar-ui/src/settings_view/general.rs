//! General: the global shortcuts, the config file and history.

use super::SettingsView;
use aujar_config::Settings;
use gpui::{AnyElement, Context, div, prelude::*};

impl SettingsView {
    pub(super) fn general_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let open_config = self
            .pill("open-config".into(), "Open config file", false)
            .on_click(cx.listener(|this, _event, _window, cx| {
                // Make sure the file exists so the editor has something to open.
                this.mutate(cx, |_| {});

                crate::support::files::open_path(&Settings::path());
            }));

        vec![
            self.section("Global shortcuts", self.global_key_rows(cx)),
            self.section(
                "Launcher keys",
                vec![
                    self.row(
                        "Open a result",
                        "Launch the selected row",
                        self.keycap("Enter").into_any_element(),
                    ),
                    self.row(
                        "Show in folder",
                        "Reveal the selected file in your file manager",
                        self.keycap("Ctrl+Enter").into_any_element(),
                    ),
                    self.row(
                        "Actions menu",
                        "Also: right-click a row",
                        self.keycap("Ctrl+K").into_any_element(),
                    ),
                    self.row(
                        "Look up a word",
                        "Define the selected text or the query",
                        self.keycap("Ctrl+L").into_any_element(),
                    ),
                    self.row(
                        "Copy",
                        "Copy the path, URL or answer of the selected row",
                        self.keycap("Ctrl+C").into_any_element(),
                    ),
                    self.row(
                        "Find in the preview",
                        "Search the text of a clipboard entry, text file, PDF or picture",
                        self.keycap("Ctrl+F").into_any_element(),
                    ),
                    self.row(
                        "Select clipboard entries",
                        "To remove several at once; Delete removes them",
                        self.keycap("Ctrl/Shift+click").into_any_element(),
                    ),
                    self.row(
                        "Open with the mouse",
                        "One click selects and previews; a double-click opens",
                        self.keycap("Double-click").into_any_element(),
                    ),
                    self.row(
                        "Go into a folder",
                        "Browse it here; Backspace or Alt+\u{2191} goes up a level",
                        self.keycap("Enter").into_any_element(),
                    ),
                    self.row(
                        "Folder in the file manager",
                        "Or right-click \u{203a} Open in File Manager",
                        self.keycap("Shift+Enter").into_any_element(),
                    ),
                    self.row(
                        "Move to Trash",
                        "The selected file or folder, after asking",
                        self.keycap("Delete").into_any_element(),
                    ),
                    self.row(
                        "Launch row 1 to 9",
                        "Skip the arrow keys",
                        self.keycap("Alt+1\u{2026}9").into_any_element(),
                    ),
                    self.row(
                        "Settings",
                        "Show settings in the launcher; press again to go back",
                        self.keycap("Ctrl+,").into_any_element(),
                    ),
                    self.row(
                        "Close",
                        "First press clears the search, the second closes",
                        self.keycap("Esc").into_any_element(),
                    ),
                ],
            ),
            self.section(
                "Settings keys",
                vec![
                    self.row(
                        "Find a setting",
                        "Type in the search field: the best page opens as you type",
                        div(),
                    ),
                    self.row(
                        "Previous / next page",
                        "Move through the listed pages",
                        self.keycap("\u{2191} / \u{2193}").into_any_element(),
                    ),
                    self.row(
                        "Group",
                        "Workspace, Utilities, Network, Data",
                        self.keycap("Alt+\u{2190} / \u{2192}").into_any_element(),
                    ),
                    self.row(
                        "Back",
                        "Close a detail view, then return to search",
                        self.keycap("Backspace").into_any_element(),
                    ),
                    self.row(
                        "Reset",
                        "Clears the filter, then the group, then leaves settings",
                        self.keycap("Esc").into_any_element(),
                    ),
                ],
            ),
            self.section(
                "Files",
                vec![self.row(
                    "Config file",
                    &Settings::path().display().to_string(),
                    open_config,
                )],
            ),
            self.section(
                "About",
                vec![self.row(
                    "Aujar",
                    &format!("Version {}", env!("CARGO_PKG_VERSION")),
                    div(),
                )],
            ),
        ]
    }
}
