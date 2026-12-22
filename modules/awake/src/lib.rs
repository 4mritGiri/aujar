//! Awake: keep the computer from sleeping, until you say otherwise or for a set time.
//!
//! The mode is remembered across restarts (see `aujar_config::State`), a timed mode ends by
//! itself, and the "keep the screen on too" setting is picked up without a restart. While one
//! of the chosen apps (`[awake] apps`) is open, it is kept awake too.

// region:    --- Modules

pub mod api;
pub mod apps;
#[cfg(target_os = "macos")]
mod caffeinate;
mod core;
mod module;
#[cfg(target_os = "linux")]
mod portal;
mod settings_watch;
mod system;
#[cfg(windows)]
mod windows_power;

pub use self::core::{Awake, AwakeStatus, Inhibitor};
pub use aujar_config::AwakeMode;
pub use module::AwakeModule;

// endregion: --- Modules
