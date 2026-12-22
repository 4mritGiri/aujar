//! Logging for every Aujar binary (daemon, CLI, UI, Mouse Borders agent), set up the same way.
//!
//! What is logged is controlled by the environment, so it works for programs started by systemd
//! or from the desktop as well as from a terminal:
//!
//! | Variable | Effect |
//! |---|---|
//! | `RUST_LOG` | standard `tracing` filter syntax, e.g. `debug` or `info,aujar_mouse_borders=trace`; wins over everything below |
//! | `AUJAR_DEBUG=1` | debug messages from Aujar's own crates (same as `-v` on the CLI) |
//! | `AUJAR_IPC_TRACE=1` | one line per request between a client (CLI, UI) and the daemon: its kind, how long it took, the outcome. Never its contents |
//! | `AUJAR_LOG_FILE=1` | also write the log to `<state dir>/logs/<program>.log` (0600; at most 5 MiB, then one `.1` backup). Give a path instead of `1` to choose the file |
//!
//! The file is what makes the UI debuggable: it is normally started from the desktop and has no
//! terminal. Panics are logged too, so they reach the file.
//!
//! `log` records (GPUI, and most other libraries) are forwarded into `tracing`, so they show up
//! in the same place.

// region:    --- Modules

mod file;
mod filter;
mod init;

pub use file::{desktop_log_file_path, log_file_path};
pub use filter::IPC_TARGET;
pub use init::{init, init_cli, init_desktop, init_with};

// endregion: --- Modules
