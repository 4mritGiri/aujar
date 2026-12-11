//! The `mwb` command line: control sharing of keyboard, mouse, clipboard and files between
//! machines.
//!
//! Shared by `aujar mwb ...` (talking to the Aujar daemon) and the standalone `aujar-mwb`
//! agent (talking to its own control channel), through the [`Transport`] trait.

// region:    --- Modules

mod command;
mod pairing;
mod report;
mod run;
mod setup;
mod status;
mod transport;

#[cfg(test)]
mod test_support;

pub use command::{KeyAction, MwbCommand, Toggle};
pub use run::{Cli, run};
pub use status::format_status;
pub use transport::{ControlTransport, Transport};

// endregion: --- Modules
