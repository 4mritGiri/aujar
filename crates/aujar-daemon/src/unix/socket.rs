//! The IPC socket file, and the daemon that already owns it.

use anyhow::{Context, Result};
use std::path::Path;
use tokio::net::UnixStream;

/// Another daemon already answers on the socket. Not a crash: a supervisor must not restart us.
#[derive(Debug)]
pub struct AlreadyRunning {
    pub socket: std::path::PathBuf,
}

impl std::fmt::Display for AlreadyRunning {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "an Aujar daemon is already running on {} \
             (stop it first: systemctl --user stop aujar)",
            self.socket.display()
        )
    }
}

impl std::error::Error for AlreadyRunning {}

/// Exit status for "another instance is already running" (`EX_TEMPFAIL`). The systemd units
/// list it in `SuccessExitStatus=` and `RestartPreventExitStatus=`, so it never causes a
/// restart loop.
pub const EXIT_ALREADY_RUNNING: i32 = 75;

pub(crate) async fn prepare_socket(socket_path: &Path) -> Result<()> {
    if socket_path.exists() {
        // Only a stale file left by a crash may be replaced. Removing the socket of a live
        // daemon would leave it running but unreachable, and two daemons would then both
        // bind the global shortcut.
        if UnixStream::connect(socket_path).await.is_ok() {
            return Err(AlreadyRunning {
                socket: socket_path.to_path_buf(),
            }
            .into());
        }

        tokio::fs::remove_file(socket_path)
            .await
            .context("failed to remove stale Aujar socket")?;
    }

    if let Some(parent) = socket_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .context("failed to create Aujar socket directory")?;
    }

    Ok(())
}

pub(crate) async fn remove_socket(socket_path: &Path) -> Result<()> {
    if socket_path.exists() {
        tokio::fs::remove_file(socket_path)
            .await
            .context("failed to remove Aujar socket")?;
    }

    Ok(())
}
