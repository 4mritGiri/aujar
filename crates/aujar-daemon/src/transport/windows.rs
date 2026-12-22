//! Windows: a named pipe (`\\.\pipe\aujar`) that refuses remote clients, stopped by Ctrl-C,
//! closing its console, logging off or shutting down.

use anyhow::{Context, Result};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::{
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
    sync::Mutex,
};

use super::AlreadyRunning;
use crate::core::shared::Shared;

/// The pipe instance waiting for the next client.
pub(crate) struct Listener {
    next: Mutex<NamedPipeServer>,
    path: PathBuf,
}

fn create(pipe: &Path, first: bool) -> std::io::Result<NamedPipeServer> {
    let mut options = ServerOptions::new();

    options.reject_remote_clients(true);
    options.first_pipe_instance(first);
    options.create(pipe)
}

impl Listener {
    /// Create the pipe; the first instance proves nobody else owns the name.
    pub(crate) async fn bind(path: &Path) -> Result<Self> {
        let first = match create(path, true) {
            Ok(server) => server,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(AlreadyRunning {
                    socket: path.to_path_buf(),
                }
                .into());
            }
            Err(error) => {
                return Err(error).with_context(|| {
                    format!("failed to create the Aujar pipe {}", path.display())
                });
            }
        };

        Ok(Self {
            next: Mutex::new(first),
            path: path.to_path_buf(),
        })
    }

    /// Serve clients until the daemon is asked to stop.
    pub(crate) async fn serve(&self, shared: Arc<Shared>) -> Result<()> {
        let mut ctrl_close =
            tokio::signal::windows::ctrl_close().context("failed to watch console close")?;
        let mut ctrl_logoff =
            tokio::signal::windows::ctrl_logoff().context("failed to watch logoff")?;
        let mut ctrl_shutdown =
            tokio::signal::windows::ctrl_shutdown().context("failed to watch shutdown")?;
        let mut next = self.next.lock().await;

        loop {
            tokio::select! {
                connected = next.connect() => {
                    connected.context("failed to accept a pipe client")?;

                    // Make the next instance before handing this one off, so a client never
                    // finds the pipe missing.
                    let client = std::mem::replace(
                        &mut *next,
                        create(&self.path, false).context("failed to create the next pipe instance")?,
                    );
                    let shared = Arc::clone(&shared);

                    tokio::spawn(async move {
                        let (reader, writer) = tokio::io::split(client);

                        if let Err(error) = crate::connection::serve(reader, writer, &shared).await {
                            tracing::debug!(error = %format!("{error:#}"), "pipe client ended");
                        }
                    });
                }

                result = tokio::signal::ctrl_c() => {
                    result.context("failed to listen for shutdown signal")?;
                    tracing::info!("shutdown signal received");

                    return Ok(());
                }

                _ = ctrl_close.recv() => return Ok(()),
                _ = ctrl_logoff.recv() => return Ok(()),
                _ = ctrl_shutdown.recv() => return Ok(()),
            }
        }
    }

    /// Nothing to clean up: the pipe goes with its last handle.
    pub(crate) async fn close(self) -> Result<()> {
        Ok(())
    }
}
