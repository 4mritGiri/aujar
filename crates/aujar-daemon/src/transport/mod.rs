//! What carries the IPC protocol: a Unix domain socket on Linux and macOS, a named pipe on
//! Windows. Both offer the same `Listener` (bind, serve until asked to stop, close); everything
//! else in the daemon is the same on every platform.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::Listener;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::Listener;

/// Another daemon already answers on the socket or pipe. Not a crash: a supervisor must not
/// restart us.
#[derive(Debug)]
pub struct AlreadyRunning {
    pub socket: std::path::PathBuf,
}

impl std::fmt::Display for AlreadyRunning {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "an Aujar daemon is already running on {} (stop it first{})",
            self.socket.display(),
            if cfg!(target_os = "linux") {
                ": systemctl --user stop aujar"
            } else {
                ""
            }
        )
    }
}

impl std::error::Error for AlreadyRunning {}

/// Exit status for "another instance is already running" (`EX_TEMPFAIL`). The systemd units
/// list it in `SuccessExitStatus=` and `RestartPreventExitStatus=`, so it never causes a
/// restart loop.
pub const EXIT_ALREADY_RUNNING: i32 = 75;
