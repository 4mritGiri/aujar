//! Native global hotkeys.
//!
//! | Platform | How | Needs |
//! |---|---|---|
//! | Linux | `org.freedesktop.portal.GlobalShortcuts` (below) | a desktop with the portal |
//! | Windows | `RegisterHotKey` on a thread with its own message loop | nothing; a key another program owns is reported |
//! | macOS | a Quartz event tap on a thread with its own run loop | Accessibility permission |
//!
//! Triggers are written as in the settings (`CTRL+ALT+space`, [`Trigger`]).
//!
//! The portal is the only cross-compositor way to receive global shortcuts on
//! Wayland. It is available on KDE Plasma, GNOME 48+ and Hyprland (via their
//! portal backends); desktops without it report [`HotkeyEvent::Unavailable`]
//! and users can bind `aujar launcher toggle` in their desktop settings instead
//! (see docs/HOTKEYS.md).
//!
//! Everything runs on a dedicated thread with its own tokio runtime, so the
//! daemon's runtime never depends on the portal's futures being `Send`.

// region:    --- Modules

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod shortcut;
mod start;
mod trigger;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::start;
pub use shortcut::{APP_ID, HotkeyEvent, ShortcutSpec};
#[cfg(not(target_os = "linux"))]
pub use start::start;
pub use trigger::{Key, Trigger};

// endregion: --- Modules
