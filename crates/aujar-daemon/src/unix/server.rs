//! Accepting IPC connections and serving requests and event streams.

use anyhow::{Context, Result};
use aujar_ipc::{Event, Incoming, Request, Response, encode_line_as};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::Take,
    net::unix::{OwnedReadHalf, OwnedWriteHalf},
    sync::broadcast,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};

use super::{
    dispatch::dispatch,
    shared::{Shared, SubscriberGuard},
};

/// Maximum size of a single IPC request line.
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// Maximum time a client may take to send its request line.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) async fn run_server(listener: UnixListener, shared: Arc<Shared>) -> Result<()> {
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .context("failed to install SIGTERM handler")?;

    loop {
        tokio::select! {
            result = listener.accept() => {
                let (stream, _) = result?;
                let shared = Arc::clone(&shared);

                tokio::spawn(async move {
                    if let Err(error) = handle_client(stream, shared).await {
                        tracing::warn!(%error, "IPC client failed");
                    }
                });
            }

            result = tokio::signal::ctrl_c() => {
                result.context("failed to listen for shutdown signal")?;

                tracing::info!("shutdown signal received");

                break;
            }

            _ = sigterm.recv() => {
                tracing::info!("SIGTERM received");

                break;
            }
        }
    }

    tracing::debug!(
        modules = shared.registry.len(),
        "Aujar runtime shutdown requested"
    );

    Ok(())
}

async fn handle_client(stream: UnixStream, shared: Arc<Shared>) -> Result<()> {
    let peer = stream
        .peer_cred()
        .context("failed to read IPC peer credentials")?;

    if peer.uid() != shared.owner_uid && peer.uid() != 0 {
        anyhow::bail!("rejected IPC client with uid {}", peer.uid());
    }

    let (read_half, mut write_half) = stream.into_split();

    let mut reader = BufReader::new(read_half.take(MAX_REQUEST_BYTES));
    let mut line = String::new();

    tokio::time::timeout(READ_TIMEOUT, reader.read_line(&mut line))
        .await
        .context("timed out reading IPC request")??;

    let (version, request) = match Incoming::parse(&line) {
        Incoming::Request { version, request } => (version, request),
        Incoming::Refused { version, response } => {
            write_half
                .write_all(&encode_line_as(version, response)?)
                .await?;

            return Ok(());
        }
    };

    if matches!(request, Request::Subscribe) {
        return stream_events(reader, write_half, &shared, version).await;
    }

    // Only the kind of request is ever logged, never its contents.
    let traced = aujar_ipc::trace_enabled().then(|| (request.kind(), std::time::Instant::now()));

    let response = dispatch(request, &shared).await;

    if let Some((kind, started)) = traced {
        aujar_ipc::trace_handled(&kind, started, &response);
    }

    write_half
        .write_all(&encode_line_as(version, response)?)
        .await?;

    Ok(())
}

/// Serve a `Subscribe` connection: acknowledge, then push events until the
/// client disconnects, the daemon shuts down, or the client misbehaves.
async fn stream_events(
    mut reader: BufReader<Take<OwnedReadHalf>>,
    mut writer: OwnedWriteHalf,
    shared: &Shared,
    version: u16,
) -> Result<()> {
    let Some(_guard) = SubscriberGuard::acquire(&shared.subscribers) else {
        let error = Response::Error("too many event subscribers".into());
        writer.write_all(&encode_line_as(version, error)?).await?;

        return Ok(());
    };

    // Subscribe before acknowledging so no event can slip in between.
    let mut events = shared.events.subscribe();

    writer
        .write_all(&encode_line_as(version, Response::Subscribed)?)
        .await?;

    tracing::debug!(target: "aujar::ipc", "event subscriber connected");

    let mut ignored = String::new();

    loop {
        tokio::select! {
            received = events.recv() => match received {
                Ok(event) => {
                    writer.write_all(&encode_line_as(version, &event)?).await?;

                    tracing::debug!(target: "aujar::ipc", event = ?event, "event pushed");

                    if event == Event::Shutdown {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "event subscriber lagged; events were dropped");
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },

            // Clients send nothing after Subscribe: EOF (or any data) ends the stream.
            _ = reader.read_line(&mut ignored) => break,
        }
    }

    tracing::debug!(target: "aujar::ipc", "event subscriber disconnected");

    Ok(())
}
