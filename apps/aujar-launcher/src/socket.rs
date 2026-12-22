//! Where the daemon listens: `AUJAR_SOCKET`, else the user's runtime directory (a
//! named pipe on Windows).

use std::path::PathBuf;

/// The socket's file name in the runtime directory (`aujar doctor` looks for the installed one).
#[cfg(target_os = "linux")]
pub const DEFAULT_SOCKET_NAME: &str = "aujar.sock";

/// The daemon's socket: `AUJAR_SOCKET` when set, else this user's default (see
/// [`aujar_config::platform::daemon_socket`]).
pub fn resolve_socket() -> PathBuf {
    aujar_config::platform::daemon_socket()
}
