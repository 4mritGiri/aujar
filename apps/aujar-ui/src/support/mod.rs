//! Helpers shared across the UI that hold no GPUI state: web addresses, clock times in words,
//! files as the launcher shows them (and "Open With"), and text.

// region:    --- Modules

pub mod ask;
pub mod emoji;
mod emoji_data;
pub mod file_ops;
pub mod files;
pub mod keep;
pub mod leaks;
pub mod links;
pub mod network;
pub mod network_native;
pub mod notes_sync;
pub(crate) mod on_top;
pub mod open_with;
pub mod phones;
pub mod snippets;
pub mod terminal;
pub mod text;
pub mod time;
pub mod vault_session;
pub mod web;

// endregion: --- Modules

/// Windows: run a console helper (cmd, powershell)
/// without flashing a console window over the desktop. Nothing elsewhere.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn no_console(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
}
