//! The daemon itself, the same on every platform: its state, the modules, and the answer to
//! each request. `crate::transport` carries the requests in and the answers out.

// region:    --- Modules

mod adb;
mod awake;
mod daemon;
pub(crate) mod dispatch;
mod hotkeys;
mod launcher_state;
mod modules;
mod mouse_borders;
mod nexdesk;
mod policy;
pub(crate) mod shared;
mod spawn;

pub use daemon::{Options, run, run_with, run_with_awake};

// endregion: --- Modules
