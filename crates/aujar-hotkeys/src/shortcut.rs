//! What a caller asks for ([`ShortcutSpec`]) and what it hears back ([`HotkeyEvent`]).

/// Application id announced to the portal. Must match the installed desktop file
/// (`packaging/desktop/dev.aujar.Aujar.desktop`). Change together with it.
pub const APP_ID: &str = "dev.aujar.Aujar";

/// A shortcut Aujar asks the desktop to bind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutSpec {
    /// Stable identifier reported back when the shortcut fires.
    pub id: String,
    /// Human-readable description shown in the desktop's shortcut settings.
    pub description: String,
    /// The trigger as written in the settings (`CTRL+ALT+space`, `SUPER+SHIFT+S`). On Linux the
    /// portal only takes it as a suggestion; the user can change it in the desktop's UI.
    pub trigger: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyEvent {
    /// The desktop bound a shortcut; `trigger` is its human-readable key combination.
    Bound { id: String, trigger: String },
    /// The shortcut with this id was pressed.
    Activated(String),
    /// This one shortcut could not be bound (taken by another program, or not a valid key).
    Failed { id: String, reason: String },
    /// Global shortcuts cannot be used; the reason is meant for logs.
    Unavailable(String),
}
