//! The global shortcuts the daemon binds, shared by the Unix and Windows daemons: the launcher,
//! Aujar Snip, Text Extractor and Screen Ruler (plus clipboard, color picker and new note on Windows
//! and macOS). Each press becomes a launcher event for the UI.

use aujar_config::Settings;
use aujar_hotkeys::{HotkeyEvent, ShortcutSpec};
use aujar_ipc::LauncherCommand;

pub(crate) const LAUNCHER: &str = "toggle-launcher";
pub(crate) const SNIP: &str = "snip";
pub(crate) const TEXT: &str = "text-extractor";
pub(crate) const RULER: &str = "screen-ruler";

pub(crate) const CLIPBOARD: &str = "clipboard";
pub(crate) const COLOR_PICKER: &str = "color-picker";
pub(crate) const NEW_NOTE: &str = "new-note";

/// Whether the daemon binds the clipboard, color picker and new note keys itself. GNOME gets
/// them as custom shortcuts (`aujar clipboard shortcut-install`, `aujar color ...`);
/// Windows and macOS have nothing like that, so the daemon does it.
const BINDS_TOOL_KEYS: bool = cfg!(any(windows, target_os = "macos"));

pub(crate) fn specs(settings: &Settings) -> Vec<ShortcutSpec> {
    let mut specs = vec![
        ShortcutSpec {
            id: LAUNCHER.to_owned(),
            description: "Show or hide the Aujar launcher".to_owned(),
            // The portal treats it as a suggestion on Linux.
            trigger: settings.appearance.launcher_shortcut.clone(),
        },
        ShortcutSpec {
            id: SNIP.to_owned(),
            description: "Aujar Snip: select part of the screen".to_owned(),
            trigger: settings.snip.shortcut.clone(),
        },
        ShortcutSpec {
            id: TEXT.to_owned(),
            description: "Text Extractor: copy the text in part of the screen".to_owned(),
            trigger: settings.text_extractor.shortcut.clone(),
        },
        ShortcutSpec {
            id: RULER.to_owned(),
            description: "Screen Ruler: measure the screen in pixels".to_owned(),
            trigger: settings.snip.ruler_shortcut.clone(),
        },
    ];

    if BINDS_TOOL_KEYS {
        if settings.plugins.clipboard {
            specs.push(ShortcutSpec {
                id: CLIPBOARD.to_owned(),
                description: "Show the clipboard history".to_owned(),
                trigger: settings.clipboard.shortcut.clone(),
            });
        }

        specs.push(ShortcutSpec {
            id: COLOR_PICKER.to_owned(),
            description: "Pick a color from the screen".to_owned(),
            trigger: settings.color_picker.shortcut.clone(),
        });
        specs.push(ShortcutSpec {
            id: NEW_NOTE.to_owned(),
            description: "Write a new note".to_owned(),
            trigger: settings.notes.shortcut.clone(),
        });
    }

    specs
}

/// The launcher event a shortcut sends.
pub(crate) fn command(id: &str) -> Option<LauncherCommand> {
    match id {
        LAUNCHER => Some(LauncherCommand::Toggle),
        SNIP => Some(LauncherCommand::Snip),
        TEXT => Some(LauncherCommand::SnipText),
        RULER => Some(LauncherCommand::Ruler),
        CLIPBOARD => Some(LauncherCommand::Clipboard),
        COLOR_PICKER => Some(LauncherCommand::ColorPicker),
        NEW_NOTE => Some(LauncherCommand::NewNote),
        _ => None,
    }
}

/// What `aujar doctor` shows about the shortcuts: `bound: ...` first (it looks for that prefix),
/// then the ones that failed.
#[derive(Debug, Default)]
pub(crate) struct Status {
    bound: Vec<String>,
    failed: Vec<String>,
    unavailable: Option<String>,
}

impl Status {
    /// Record an event; `true` when the status text changed.
    pub fn record(&mut self, event: &HotkeyEvent) -> bool {
        match event {
            HotkeyEvent::Bound { id, trigger } => {
                // Bound after all (macOS: once Accessibility is allowed).
                self.unavailable = None;
                self.bound.push(format!("{id} = {trigger}"));
            }
            HotkeyEvent::Failed { id, reason } => self.failed.push(format!("{id}: {reason}")),
            HotkeyEvent::Unavailable(reason) => self.unavailable = Some(reason.clone()),
            HotkeyEvent::Activated(_) => return false,
        }

        true
    }

    pub fn text(&self) -> String {
        let mut parts = Vec::new();

        if !self.bound.is_empty() {
            parts.push(format!("bound: {}", self.bound.join(", ")));
        }

        if !self.failed.is_empty() {
            parts.push(format!("failed: {}", self.failed.join("; ")));
        }

        if let Some(reason) = &self.unavailable {
            parts.push(format!("unavailable: {reason}"));
        }

        if parts.is_empty() {
            "waiting for the desktop".to_owned()
        } else {
            parts.join(" | ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_sends_an_event() {
        for spec in specs(&Settings::default()) {
            assert!(command(&spec.id).is_some(), "{}", spec.id);
            assert!(
                spec.trigger.parse::<aujar_hotkeys::Trigger>().is_ok(),
                "default {} = {} does not parse",
                spec.id,
                spec.trigger
            );
        }

        assert_eq!(command("unknown"), None);

        // With clipboard history on, Windows and macOS also bind its key and the color picker's.
        let mut settings = Settings::default();

        settings.plugins.clipboard = true;

        let ids: Vec<String> = specs(&settings).into_iter().map(|spec| spec.id).collect();

        assert_eq!(ids.contains(&CLIPBOARD.to_owned()), BINDS_TOOL_KEYS);
        assert_eq!(ids.contains(&COLOR_PICKER.to_owned()), BINDS_TOOL_KEYS);
        assert_eq!(ids.contains(&NEW_NOTE.to_owned()), BINDS_TOOL_KEYS);

        for spec in specs(&settings) {
            assert!(command(&spec.id).is_some(), "{}", spec.id);
            assert!(
                spec.trigger.parse::<aujar_hotkeys::Trigger>().is_ok(),
                "{}",
                spec.trigger
            );
        }
    }

    #[test]
    fn status_puts_bound_shortcuts_first() {
        let mut status = Status::default();

        assert_eq!(status.text(), "waiting for the desktop");

        status.record(&HotkeyEvent::Bound {
            id: SNIP.into(),
            trigger: "Win+Shift+X".into(),
        });
        status.record(&HotkeyEvent::Failed {
            id: TEXT.into(),
            reason: "taken".into(),
        });
        assert!(!status.record(&HotkeyEvent::Activated(SNIP.into())));

        assert_eq!(
            status.text(),
            "bound: snip = Win+Shift+X | failed: text-extractor: taken"
        );
    }
}
