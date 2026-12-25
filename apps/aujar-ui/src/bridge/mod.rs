//! Everything that runs off the UI thread and talks to it through channels: the daemon
//! connection and the clipboard watcher, and the messages they exchange with the UI.

// region:    --- Modules

mod browser;
mod clipboard;
mod daemon;
mod message;
pub(crate) mod shell_clipboard;
mod start;

pub use browser::Asked;
pub use clipboard::spawn_clipboard_watcher;
pub use daemon::{socket_path, spawn_bridge};
pub use message::{UI_SENDER, UiMessage, UiRequest};
pub use start::{
    cli as aujar_cli, detach, run_setup, show_running_launcher, start_daemon_if_missing,
};

// endregion: --- Modules
