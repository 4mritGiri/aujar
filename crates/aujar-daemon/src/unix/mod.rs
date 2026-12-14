//! The daemon on Unix: an IPC server on a Unix domain socket.

// region:    --- Modules

mod adb;
mod awake;
mod daemon;
mod dispatch;
mod hotkeys;
mod launcher_state;
mod modules;
mod mouse_borders;
mod nexdesk;
mod policy;
mod server;
mod shared;
mod socket;
mod spawn;

pub use daemon::{Options, run, run_with, run_with_awake};
pub use socket::{AlreadyRunning, EXIT_ALREADY_RUNNING};

// endregion: --- Modules
