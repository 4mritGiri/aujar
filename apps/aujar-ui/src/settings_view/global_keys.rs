//! Settings › General › Global shortcuts: every key Aujar listens for, each with Change (press
//! the new keys). Windows and macOS: the daemon binds the new keys within a couple of seconds,
//! then the row says whether it could. GNOME: the keys become its custom shortcut
//! (`aujar … shortcut-install`).

use super::{SettingsView, shortcut_keys};
use aujar_config::Settings;
use aujar_hotkeys::Trigger;
use gpui::{AnyElement, Context, KeyDownEvent, SharedString, div, prelude::*};
use std::time::Duration;

/// How long the daemon gets to bind changed keys before the row asks how it went.
const REBIND_WAIT: Duration = Duration::from_secs(4);

/// One of Aujar's global shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HotkeyId {
    Launcher,
    Snip,
    Text,
    Ruler,
    Clipboard,
    ColorPicker,
    NewNote,
}

impl HotkeyId {
    pub(super) const ALL: [HotkeyId; 7] = [
        HotkeyId::Launcher,
        HotkeyId::Snip,
        HotkeyId::Text,
        HotkeyId::Ruler,
        HotkeyId::Clipboard,
        HotkeyId::ColorPicker,
        HotkeyId::NewNote,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            HotkeyId::Launcher => "Launcher",
            HotkeyId::Snip => "Aujar Snip",
            HotkeyId::Text => "Text Extractor",
            HotkeyId::Ruler => "Screen Ruler",
            HotkeyId::Clipboard => "Clipboard history",
            HotkeyId::ColorPicker => "Color Picker",
            HotkeyId::NewNote => "New note",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            HotkeyId::Launcher => "Show or hide the launcher",
            HotkeyId::Snip => "Select part of the screen to copy, mark up or save",
            HotkeyId::Text => "Copy the text in part of the screen (English and Nepali)",
            HotkeyId::Ruler => "Measure the screen in pixels",
            HotkeyId::Clipboard => "What you copied lately (when clipboard history is on)",
            HotkeyId::ColorPicker => "Pick a color from the screen",
            HotkeyId::NewNote => "Write a note in a small window that stays on the desktop",
        }
    }

    /// The id the daemon reports it under (see the daemon's `shortcuts.rs`).
    pub(super) fn daemon_id(self) -> &'static str {
        match self {
            HotkeyId::Launcher => "toggle-launcher",
            HotkeyId::Snip => "snip",
            HotkeyId::Text => "text-extractor",
            HotkeyId::Ruler => "screen-ruler",
            HotkeyId::Clipboard => "clipboard",
            HotkeyId::ColorPicker => "color-picker",
            HotkeyId::NewNote => "new-note",
        }
    }

    pub(super) fn keys(self, settings: &Settings) -> &str {
        match self {
            HotkeyId::Launcher => &settings.appearance.launcher_shortcut,
            HotkeyId::Snip => &settings.snip.shortcut,
            HotkeyId::Text => &settings.text_extractor.shortcut,
            HotkeyId::Ruler => &settings.snip.ruler_shortcut,
            HotkeyId::Clipboard => &settings.clipboard.shortcut,
            HotkeyId::ColorPicker => &settings.color_picker.shortcut,
            HotkeyId::NewNote => &settings.notes.shortcut,
        }
    }

    fn set(self, settings: &mut Settings, keys: String) {
        match self {
            HotkeyId::Launcher => settings.appearance.launcher_shortcut = keys,
            HotkeyId::Snip => settings.snip.shortcut = keys,
            HotkeyId::Text => settings.text_extractor.shortcut = keys,
            HotkeyId::Ruler => settings.snip.ruler_shortcut = keys,
            HotkeyId::Clipboard => settings.clipboard.shortcut = keys,
            HotkeyId::ColorPicker => settings.color_picker.shortcut = keys,
            HotkeyId::NewNote => settings.notes.shortcut = keys,
        }
    }

    /// The `aujar` arguments that make `keys` a GNOME custom shortcut.
    fn gnome_install(self, keys: &str) -> Vec<String> {
        let command: &[&str] = match self {
            HotkeyId::Launcher => &["shortcut", "install"],
            HotkeyId::Snip => &["snip", "shortcut-install"],
            HotkeyId::Text => &["text", "shortcut-install"],
            HotkeyId::Ruler => &["ruler", "shortcut-install"],
            HotkeyId::Clipboard => &["clipboard", "shortcut-install"],
            HotkeyId::ColorPicker => &["color", "shortcut-install"],
            HotkeyId::NewNote => &["notes", "shortcut-install"],
        };

        command
            .iter()
            .map(|part| (*part).to_owned())
            .chain(["--keys".to_owned(), keys.to_owned()])
            .collect()
    }
}

/// `CTRL+SHIFT+SUPER+M` as people write it here: `Ctrl+Shift+Win+M`.
pub(super) fn pretty(keys: &str) -> String {
    keys.parse::<Trigger>()
        .map_or_else(|_| keys.replace('+', " + "), |trigger| trigger.to_string())
}

/// The keys a key press makes, as the settings write them. `Ok(None)` for a modifier pressed
/// on its own (keep waiting); `Err` for a combination that cannot be a global shortcut.
pub(super) fn keys_from(
    key: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
) -> Result<Option<String>, String> {
    let key = key.to_ascii_lowercase();

    if matches!(
        key.as_str(),
        "shift"
            | "control"
            | "ctrl"
            | "alt"
            | "option"
            | "platform"
            | "cmd"
            | "super"
            | "fn"
            | "capslock"
            | "meta"
            | "win"
    ) {
        return Ok(None);
    }

    let name = match key.as_str() {
        "space" => "space".to_owned(),
        "tab" => "Tab".to_owned(),
        "." => "period".to_owned(),
        "," => "comma".to_owned(),
        "/" => "slash".to_owned(),
        "-" => "minus".to_owned(),
        "=" => "equal".to_owned(),
        other => other.to_ascii_uppercase(),
    };
    let mut parts = Vec::new();

    for (on, modifier) in [
        (ctrl, "CTRL"),
        (alt, "ALT"),
        (shift, "SHIFT"),
        (logo, "SUPER"),
    ] {
        if on {
            parts.push(modifier);
        }
    }

    parts.push(&name);

    let trigger: Trigger = parts.join("+").parse().map_err(|error: String| {
        if error.contains("cannot end") {
            format!(
                "{} cannot be used in a shortcut; try a letter, digit, F key or Space",
                key
            )
        } else {
            "Hold Ctrl, Alt or Super (Cmd) with the key, or use an F key".to_owned()
        }
    })?;

    Ok(Some(trigger.settings_text()))
}

/// The other shortcut already on `keys`, if any.
fn taken_by(settings: &Settings, keys: &str, except: HotkeyId) -> Option<HotkeyId> {
    let wanted = keys.parse::<Trigger>().ok()?;

    HotkeyId::ALL
        .into_iter()
        .find(|id| *id != except && id.keys(settings).parse::<Trigger>().ok() == Some(wanted))
}

impl SettingsView {
    /// The Global shortcuts section.
    pub(super) fn global_key_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        HotkeyId::ALL
            .into_iter()
            .map(|id| self.global_key_row(id, id.name(), id.hint(), cx))
            .collect()
    }

    /// One shortcut's row: its keys, Change, and Check (Windows, macOS) or Assign (GNOME, to
    /// set the same keys up again). Also on the tool pages, under their own `label`.
    pub(super) fn global_key_row(
        &self,
        id: HotkeyId,
        label: &str,
        hint: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let recording = self.recording == Some(id);
        let keys = id.keys(&self.settings).to_owned();
        let shown = if recording {
            "Press the new keys\u{2026} (Esc: keep)".to_owned()
        } else {
            pretty(&keys)
        };
        let change = self
            .pill(
                SharedString::from(format!("hotkey-change-{}", id.daemon_id())),
                if recording { "Cancel" } else { "Change" },
                recording,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.recording = if this.recording == Some(id) {
                    None
                } else {
                    Some(id)
                };
                this.status = this
                    .recording
                    .map(|_| "Press the keys for the shortcut, e.g. Ctrl+Shift+M".to_owned());
                cx.notify();
            }));
        let again = self
            .pill(
                SharedString::from(format!("hotkey-again-{}", id.daemon_id())),
                if shortcut_keys::INSTALLS_KEYS {
                    "Assign"
                } else {
                    "Check"
                },
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if shortcut_keys::INSTALLS_KEYS {
                    this.install_gnome(id, keys.clone(), cx);
                } else {
                    this.check_shortcut(id.daemon_id(), keys.clone(), cx);
                }
            }));
        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(self.keycap(&shown))
            .child(change)
            .when(!recording, |row| row.child(again));

        self.row(label, hint, controls)
    }

    /// A key pressed while a shortcut waits for its new keys.
    pub(super) fn record_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(id) = self.recording else {
            return;
        };
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;

        if keystroke.key == "escape" && !modifiers.control && !modifiers.alt {
            self.recording = None;
            self.status = None;
            cx.notify();
            return;
        }

        let keys = match keys_from(
            &keystroke.key,
            modifiers.control,
            modifiers.alt,
            modifiers.shift,
            modifiers.platform,
        ) {
            Ok(Some(keys)) => keys,
            Ok(None) => return,
            Err(reason) => {
                self.status = Some(reason);
                cx.notify();
                return;
            }
        };

        if let Some(other) = taken_by(&self.settings, &keys, id) {
            self.status = Some(format!(
                "{} is already the {} shortcut; press other keys",
                pretty(&keys),
                other.name()
            ));
            cx.notify();
            return;
        }

        self.recording = None;
        self.apply_shortcut(id, keys, cx);
    }

    /// Save `keys` for `id`, then make them work: GNOME custom shortcut, or let the daemon
    /// bind them and say how it went.
    fn apply_shortcut(&mut self, id: HotkeyId, keys: String, cx: &mut Context<Self>) {
        let saved = keys.clone();

        self.mutate(cx, move |settings| id.set(settings, saved.clone()));

        if shortcut_keys::INSTALLS_KEYS {
            self.install_gnome(id, keys, cx);
        } else {
            self.status = Some(format!("Binding {}\u{2026}", pretty(&keys)));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(REBIND_WAIT).await;

                let _ = this.update(cx, |this, cx| {
                    this.check_shortcut(id.daemon_id(), keys, cx);
                });
            })
            .detach();
        }

        cx.notify();
    }

    /// Make `keys` the GNOME custom shortcut for `id` (`aujar … shortcut-install`), in the
    /// background, and say how it went.
    fn install_gnome(&mut self, id: HotkeyId, keys: String, cx: &mut Context<Self>) {
        let Some(cli) = crate::bridge::aujar_cli() else {
            self.status = Some(
                "The `aujar` command is missing beside the Aujar app; reinstall Aujar".to_owned(),
            );
            cx.notify();
            return;
        };
        let args = id.gnome_install(&keys);
        let shown = pretty(&keys);

        self.status = Some(format!("Setting {shown} for {}\u{2026}", id.name()));
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    std::process::Command::new(cli)
                        .args(&args)
                        .stdin(std::process::Stdio::null())
                        .output()
                })
                .await;
            let line = match result {
                Ok(output) if output.status.success() => {
                    format!("{shown} now opens {}", id.name())
                }
                Ok(output) => format!(
                    "GNOME did not take it: {}",
                    String::from_utf8_lossy(&output.stderr)
                        .lines()
                        .rfind(|line| !line.trim().is_empty())
                        .unwrap_or("no details")
                ),
                Err(error) => format!("Could not run aujar: {error}"),
            };

            let _ = this.update(cx, |this, cx| {
                this.status = Some(line);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_presses_become_settings_keys() {
        assert_eq!(
            keys_from("m", true, false, true, true),
            Ok(Some("CTRL+SHIFT+SUPER+M".to_owned()))
        );
        assert_eq!(
            keys_from("space", true, true, false, false),
            Ok(Some("CTRL+ALT+space".to_owned()))
        );
        assert_eq!(
            keys_from("f5", false, false, false, false),
            Ok(Some("F5".to_owned()))
        );
        // A modifier alone: keep waiting.
        assert_eq!(keys_from("shift", false, false, true, false), Ok(None));
        // A bare letter would fire while typing.
        assert!(keys_from("m", false, false, true, false).is_err());
        assert!(keys_from("home", true, false, false, false).is_err());
    }

    #[test]
    fn every_default_is_valid_and_distinct() {
        let settings = Settings::default();

        for id in HotkeyId::ALL {
            let keys = id.keys(&settings);

            assert!(keys.parse::<Trigger>().is_ok(), "{id:?} = {keys}");
            assert_eq!(taken_by(&settings, keys, id), None, "{id:?} = {keys}");
        }
    }

    #[test]
    fn the_same_keys_twice_are_refused() {
        let settings = Settings::default();
        let snip = HotkeyId::Snip.keys(&settings).to_owned();

        assert_eq!(
            taken_by(&settings, &snip, HotkeyId::Ruler),
            Some(HotkeyId::Snip)
        );
        assert_eq!(
            HotkeyId::Ruler.gnome_install("CTRL+SHIFT+SUPER+M"),
            ["ruler", "shortcut-install", "--keys", "CTRL+SHIFT+SUPER+M"]
        );
    }
}

// endregion: --- Tests
