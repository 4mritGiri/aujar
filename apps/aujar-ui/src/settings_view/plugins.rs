//! Search plugins, grouped by what they touch. Plugins that contact an outside service say so.

use super::{EditTarget, SettingsView, nepse_key_status, save_nepse_key};
use crate::support::snippets;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

impl SettingsView {
    pub(super) fn plugins_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut online: Vec<AnyElement> = vec![
            toggle_row_badged!(
                self,
                cx,
                "p-currency",
                "Currency converter",
                "Online",
                "100 usd to eur. Downloads exchange rates (curl) about twice a day",
                plugins.currency
            ),
            toggle_row_badged!(
                self,
                cx,
                "p-dict",
                "Dictionary",
                "Online",
                "define word, meaning of word, Ctrl+L. Sends only that word to dictionaryapi.dev",
                plugins.dictionary
            ),
            toggle_row_badged!(
                self,
                cx,
                "p-weather",
                "Weather",
                "Online",
                "weather paris. Sends only the place to Open-Meteo",
                plugins.weather
            ),
            toggle_row!(
                self,
                cx,
                "p-imperial",
                "Fahrenheit and mph",
                "Show weather in imperial units",
                weather.imperial
            ),
            toggle_row_badged!(
                self,
                cx,
                "p-stocks",
                "Stocks",
                "Online",
                "stock aapl, $tsla. Sends only the ticker to Yahoo Finance (delayed quotes)",
                plugins.stocks
            ),
            toggle_row_badged!(
                self,
                cx,
                "p-nepse",
                "NEPSE stocks",
                "Online",
                "nepse nabil, nepse nic asia, nepse depth nabil, nepse news nabil, nepse sectors, nepse holidays, nepse gainers, nepse alert nabil above 600. Sends the symbol and your API key to warehouse.fintechnepal.com.np",
                plugins.nepse
            ),
        ];

        // The key lives in its own owner-only file, not in settings.toml.
        let (has_key, key_hint) = self.nepse_key.clone();

        let mut key_controls = div().flex().flex_row().gap_2().child(
            self.pill(
                SharedString::from("nepse-key-set"),
                if has_key { "Change" } else { "Set key" },
                !has_key,
            )
            .on_click(cx.listener(|this, _event, _window, cx| {
                this.start_edit(EditTarget::NepseKey, String::new(), cx);
            })),
        );

        if has_key && std::env::var_os("AUJAR_NEPSE_KEY").is_none() {
            key_controls = key_controls.child(self.confirm_button(
                "nepse-key-remove",
                "Remove",
                "Remove the key?",
                cx,
                |this, _cx| {
                    if let Err(error) = save_nepse_key("") {
                        this.status = Some(error);
                    } else {
                        this.status = Some("NEPSE key removed".to_owned());
                    }

                    this.nepse_key = nepse_key_status();
                },
            ));
        }

        online.push(self.row("NEPSE API key", &key_hint, key_controls));

        if self
            .editing
            .as_ref()
            .is_some_and(|edit| edit.target == EditTarget::NepseKey)
        {
            online.extend(self.editor_row(
                "Paste your Fintech Nepal API key. It is saved only on this computer and sent only to warehouse.fintechnepal.com.np.",
                true,
                cx,
            ));
        }

        online.push(toggle_row_badged!(
            self,
            cx,
            "p-sports",
            "Sports scores",
            "Online",
            "nba, premier league, nfl lakers. Sends only the league to ESPN",
            plugins.sports
        ));

        vec![
            self.section(
                "On this computer",
                vec![
                    toggle_row!(self, cx, "p-apps", "Applications", "Installed desktop applications", plugins.applications),
                    toggle_row!(self, cx, "p-files", "Files & folders", "Search file names under your home folder", plugins.files),
                    toggle_row!(self, cx, "p-nexdesk", "NexDesk connections", "rdp office starts a saved NexDesk connection. NexDesk asks for the password; Aujar never sees it", plugins.nexdesk),
                    toggle_row!(self, cx, "p-nepali-date", "Nepali dates", "nepali date, bs 2082-08-27, ad 2026-12-13: Bikram Sambat dates and conversions, worked out on this computer", plugins.nepali_date),
                    toggle_row!(self, cx, "p-panels", "Settings pages", "wifi, bluetooth, display, sound... open that page of GNOME Settings (needs gnome-control-center)", plugins.settings_panels),
                    toggle_row!(self, cx, "p-windows", "Window switching", "< name lists open windows. GNOME needs the extension: aujar gnome-extension install", plugins.windows),
                    toggle_row!(self, cx, "p-commands", "Terminal programs", "htop, btop, python3: run a program found on PATH in a terminal (no arguments)", plugins.commands),
                    toggle_row!(self, cx, "p-system", "System commands", "Lock, sleep, restart, shut down, log out, settings", plugins.system),
                    toggle_row!(self, cx, "p-clip", "Clipboard history", "Type clip or cb. Records what you copy; see History for how long it is kept", plugins.clipboard),
                ],
            ),
            self.section(
                "Instant answers",
                vec![
                    toggle_row!(self, cx, "p-calc", "Calculator", "Math: 2*(3+4), 2^10, 10 % 3", plugins.calculator),
                    toggle_row!(self, cx, "p-units", "Unit converter", "10 km to mi, 100 f to c, 2 gb to mb", plugins.units),
                    toggle_row!(self, cx, "p-emoji", "Emoji & symbols", ":fire, emoji heart, symbol arrow: Enter copies it. The list is built in", plugins.emoji),
                ],
            ),
            self.section(
                "Notes and passwords",
                vec![
                    toggle_row!(self, cx, "p-notes", "Notes", "note buy milk adds a note, notes milk finds it. Looked up on this computer only", plugins.notes),
                    toggle_row!(self, cx, "p-vault", "Vault", "pw mail shows a login from the encrypted vault and copies its password", plugins.vault),
                    toggle_row!(self, cx, "vault-ask", "Ask before showing passwords", "The launcher asks for the master password before it shows or copies a secret, once each time you open it", vault.ask_in_launcher),
                    stepper_row!(self, cx, "vault-lock", "Lock the vault after", "Minutes without use", 1, " min", vault.lock_minutes),
                    stepper_row!(self, cx, "vault-clear", "Clear copied passwords after", "Unless something else was copied meanwhile", 10, " s", vault.clear_seconds),
                ],
            ),
            self.section("Snippets", self.snippet_rows(cx)),
            self.section("Online lookups", online),
            self.section(
                "Advanced",
                vec![toggle_row_badged!(
                    self, cx, "p-shell", "Shell commands", "Runs commands",
                    "> command runs it in a shell. Runs arbitrary commands: off by default",
                    plugins.shell
                )],
            ),
        ]
    }
}

impl SettingsView {
    /// The Snippets section: the switch, each saved snippet (Edit, Remove) and New snippet.
    fn snippet_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let editing = self.editing.as_ref().map(|edit| edit.target.clone());
        let hint = "Format: keyword | text. Type \\n for a new line; {date}, {time}, {datetime}, \
                    {year}, {bs} (Nepali date) and {clipboard} are filled in when copied.";
        let mut rows: Vec<AnyElement> = vec![toggle_row!(
            self,
            cx,
            "p-snippets",
            "Snippets",
            ";keyword in the launcher copies the text you saved under it",
            plugins.snippets
        )];

        for (index, snippet) in self.settings.snippets.iter().enumerate() {
            let line = snippets::line(snippet);
            let keyword = snippet.keyword.clone();
            let preview: String = snippet
                .text
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(60)
                .collect();

            let controls = div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    self.pill(
                        SharedString::from(format!("snip-edit-{index}")),
                        "Edit",
                        false,
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.start_edit(EditTarget::Snippet(Some(index)), line.clone(), cx);
                    })),
                )
                .child(self.confirm_button(
                    format!("snip-del-{keyword}"),
                    "Remove",
                    "Remove?",
                    cx,
                    move |this, cx| {
                        let keyword = keyword.clone();

                        this.editing = None;
                        this.mutate(cx, move |settings| {
                            settings.snippets.retain(|item| item.keyword != keyword);
                        });
                    },
                ));

            rows.push(self.row(&format!(";{}", snippet.keyword), &preview, controls));

            if editing == Some(EditTarget::Snippet(Some(index))) {
                rows.extend(self.editor_row(hint, false, cx));
            }
        }

        rows.push(
            self.row(
                "New snippet",
                "For example: sig | Regards,\\nSita",
                div().child(
                    self.pill(SharedString::from("snip-add"), "Add snippet", true)
                        .on_click(cx.listener(|this, _event, _window, cx| {
                            this.start_edit(EditTarget::Snippet(None), String::new(), cx);
                        })),
                ),
            ),
        );

        if editing == Some(EditTarget::Snippet(None)) {
            rows.extend(self.editor_row(hint, false, cx));
        }

        rows
    }
}
