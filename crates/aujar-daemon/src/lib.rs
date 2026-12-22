//! Aujar daemon: the IPC host, the same on Linux, macOS and Windows.
//!
//! `core` answers requests and runs the modules; `transport` carries the versioned JSON-line
//! protocol (a Unix domain socket on Linux and macOS, a named pipe on Windows); `connection`
//! serves one client over either.

mod connection;
mod core;
mod screen;
mod shortcuts;
mod transport;

pub use core::{Options, run, run_with, run_with_awake};
pub use transport::{AlreadyRunning, EXIT_ALREADY_RUNNING};
