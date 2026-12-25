//! `aujar`: the command-line client (and `aujar daemon`). The commands are in `cli`; running
//! them is in `app`.

// region:    --- Modules

mod adb;
mod app;
mod autostart;
mod awake;
mod backup;
mod browser;
mod cli;
mod clipboard;
mod doctor;
mod gnome_extension;
mod mouse_borders;
mod nepali_date;
mod nexdesk;
mod notes;
mod output;
mod setup;
mod shortcut;
mod socket;
mod text;
mod timer;

// endregion: --- Modules

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    app::run().await
}
