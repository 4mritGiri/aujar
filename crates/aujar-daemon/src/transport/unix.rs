//! Linux and macOS: a Unix domain socket only its owner may use (mode 0600, and every client's
//! uid is checked), stopped by Ctrl-C or SIGTERM.

use anyhow::{Context, Result};
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::net::{UnixListener, UnixStream};

use super::AlreadyRunning;
use crate::core::shared::Shared;

/// The bound socket, and the user allowed to connect to it.
pub(crate) struct Listener {
    listener: UnixListener,
    path: PathBuf,
    owner_uid: u32,
}

impl Listener {
    /// Bind `path`, replacing a stale socket left by a crash but never a live daemon's.
    pub(crate) async fn bind(path: &Path) -> Result<Self> {
        prepare_socket(path).await?;

        let listener = UnixListener::bind(path).context("failed to bind Aujar IPC socket")?;

        // Only the owning user may talk to the daemon.
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .context("failed to restrict Aujar socket permissions")?;

        // The socket was just created by this process, so it belongs to the daemon's user (on
        // Linux and macOS alike; macOS has no /proc to ask).
        let owner_uid = std::fs::metadata(path)
            .context("failed to determine daemon uid")?
            .uid();

        Ok(Self {
            listener,
            path: path.to_path_buf(),
            owner_uid,
        })
    }

    /// Serve clients until Ctrl-C or SIGTERM.
    pub(crate) async fn serve(&self, shared: Arc<Shared>) -> Result<()> {
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .context("failed to install SIGTERM handler")?;

        loop {
            tokio::select! {
                result = self.listener.accept() => {
                    let (stream, _) = result?;
                    let shared = Arc::clone(&shared);
                    let owner_uid = self.owner_uid;

                    tokio::spawn(async move {
                        if let Err(error) = handle_client(stream, owner_uid, &shared).await {
                            tracing::warn!(%error, "IPC client failed");
                        }
                    });
                }

                result = tokio::signal::ctrl_c() => {
                    result.context("failed to listen for shutdown signal")?;
                    tracing::info!("shutdown signal received");

                    return Ok(());
                }

                _ = sigterm.recv() => {
                    tracing::info!("SIGTERM received");

                    return Ok(());
                }
            }
        }
    }

    /// Remove the socket file once the daemon has stopped.
    pub(crate) async fn close(self) -> Result<()> {
        drop(self.listener);

        if self.path.exists() {
            tokio::fs::remove_file(&self.path)
                .await
                .context("failed to remove Aujar socket")?;
        }

        Ok(())
    }
}

async fn handle_client(stream: UnixStream, owner_uid: u32, shared: &Shared) -> Result<()> {
    let peer = stream
        .peer_cred()
        .context("failed to read IPC peer credentials")?;

    if peer.uid() != owner_uid && peer.uid() != 0 {
        anyhow::bail!("rejected IPC client with uid {}", peer.uid());
    }

    let (reader, writer) = stream.into_split();

    crate::connection::serve(reader, writer, shared).await
}

async fn prepare_socket(socket_path: &Path) -> Result<()> {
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
