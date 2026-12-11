//! Where the daemon listens: `AUJAR_SOCKET`, else the user's runtime directory (a
//! named pipe on Windows).

use std::path::PathBuf;

#[cfg(not(windows))]
pub const DEFAULT_SOCKET_NAME: &str = "aujar.sock";

#[cfg(not(windows))]
const FALLBACK_SOCKET: &str = "/tmp/aujar.sock";

#[cfg(windows)]
const WINDOWS_PIPE_NAME: &str = r"\\.\pipe\aujar";

/// The daemon's socket: `AUJAR_SOCKET` when set, else this platform's default.
pub fn resolve_socket() -> PathBuf {
    match std::env::var_os("AUJAR_SOCKET") {
        Some(socket) => PathBuf::from(socket),
        None => default_socket(),
    }
}

/// The named pipe every Windows daemon listens on.
#[cfg(windows)]
fn default_socket() -> PathBuf {
    PathBuf::from(WINDOWS_PIPE_NAME)
}

/// `$XDG_RUNTIME_DIR/aujar.sock`, or `/tmp/aujar.sock` without a runtime directory.
#[cfg(not(windows))]
fn default_socket() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(runtime_dir) => PathBuf::from(runtime_dir).join(DEFAULT_SOCKET_NAME),
        None => PathBuf::from(FALLBACK_SOCKET),
    }
}
